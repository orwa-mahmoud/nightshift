//! The programs that run from a worktree: a dev server, a database, a background worker. Each is
//! told with the addresses it answers at, and can be shut down with everything it started. What an
//! agent, a terminal or an editor runs for itself is named and left alone.

use crate::system::fs::OnDisk as _;
use crate::system::network;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::host::seen_processes::Seen;
use crate::system::process::{self, Alive, Inside, Listener, Signal};

/// What holds a worktree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A program somebody started there, which can be shut down.
    Program,
    /// An agent at work.
    Agent,
    /// A shell that waits for a person.
    Terminal,
    /// Another application, or a program elsewhere that only has a file there open.
    Other,
}

/// One address a program answers at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub ip: IpAddr,
    pub port: u16,
    /// A browser shows what it answers.
    pub page: Option<&'static str>,
}

/// One thing that runs from a worktree or holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    /// Names this very process, not a later one with the same number.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub addresses: Vec<Address>,
    /// The process and every one below it that ends with it.
    pids: Vec<u32>,
}

/// How shutting a program down went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    Yes,
    /// It was asked to close, and these processes of it still run.
    Refused(Vec<u32>),
}

impl Running {
    /// Whether one of the processes `pids` belongs to it.
    #[must_use]
    pub fn holds(&self, pids: &[u32]) -> bool {
        self.pids.iter().any(|pid| pids.contains(pid))
    }
}

/// How long a program is given to close once it was asked.
const CLOSES: Duration = Duration::from_secs(6);
const LOOKS_AGAIN: Duration = Duration::from_millis(100);
/// How long an address is given to answer.
const ANSWERS: Duration = Duration::from_millis(700);
/// The most of an answer that is read to know what it is.
const HEAD_MAX: usize = 16 * 1024;
/// Where a server keeps the page a person opens, in the order they are tried: its front address, then
/// where one that answers programs there usually serves its screens or its reference.
const PAGES: [&str; 4] = ["/", "/ui/", "/app/", "/docs"];

/// How long an address that showed no page is believed to show none.
const NO_PAGE_FOR: Duration = Duration::from_secs(60);

/// Names the process `pid` for as long as it runs.
fn id_of(pid: u32) -> String {
    format!("{pid}@{}", process::start_time(&pid.to_string()))
}

/// Adds the holder `pid` to `out`, once.
fn hold(out: &mut Vec<Running>, kind: Kind, pid: u32, name: String) {
    let id = id_of(pid);
    if out.iter().all(|known| known.id != id) {
        out.push(Running {
            id,
            kind,
            name,
            addresses: Vec::new(),
            pids: vec![pid],
        });
    }
}

/// What the processes `inside` one folder are, each program once with everything below it.
fn sorted(seen: &Seen, inside: &[Inside]) -> Vec<Running> {
    let there: Vec<u32> = inside.iter().filter(|i| i.runs).map(|i| i.pid).collect();
    let mut tops: Vec<u32> = Vec::new();
    let mut out = Vec::new();
    for one in inside {
        // It ended since the folder was looked at, or it watches files for Git.
        if seen.command(one.pid).is_empty()
            || seen
                .command(one.pid)
                .contains(crate::checkout::worktree_contents::WATCHER)
        {
            continue;
        }
        if let Some((kind, pid, name)) = seen.works_for(one.pid) {
            hold(&mut out, kind, pid, name);
        } else if seen.is_terminal(one.pid) {
            hold(&mut out, Kind::Terminal, one.pid, seen.called(one.pid));
        } else if one.runs {
            let top = seen.top(one.pid, &there);
            if !tops.contains(&top) {
                tops.push(top);
            }
        } else {
            hold(&mut out, Kind::Other, one.pid, seen.called(one.pid));
        }
    }
    // A child of a program may be found first, and only has a file open.
    let programs: Vec<(u32, Vec<u32>)> = tops.iter().map(|top| (*top, seen.below(*top))).collect();
    out.retain(|one| {
        one.kind != Kind::Other || !programs.iter().any(|(_, all)| all.contains(&one.pids[0]))
    });
    let listening: Vec<u32> = programs.iter().flat_map(|(_, all)| all.clone()).collect();
    let listening = process::listeners(&listening);
    out.extend(
        programs
            .into_iter()
            .map(|(top, pids)| program(seen, top, pids, &listening)),
    );
    out
}

fn program(seen: &Seen, top: u32, pids: Vec<u32>, all: &[Listener]) -> Running {
    let own: Vec<&Listener> = all.iter().filter(|l| pids.contains(&l.pid)).collect();
    let mut addresses: Vec<Address> = Vec::new();
    for one in &own {
        // A server on every address answers at the computer's own.
        let ip = if one.ip.is_unspecified() {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        } else {
            one.ip
        };
        if addresses.iter().all(|known| known.port != one.port) {
            addresses.push(Address {
                ip,
                port: one.port,
                page: None,
            });
        }
    }
    // Named by the process that answers, else by the first one that is no shell.
    let named = own
        .first()
        .map(|l| l.pid)
        .or_else(|| pids.iter().copied().find(|p| !seen.is_shell(*p)))
        .unwrap_or(top);
    Running {
        id: id_of(top),
        kind: Kind::Program,
        name: seen.called(named),
        addresses,
        pids,
    }
}

/// What an answer's head says of the address that was asked.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// A page: HTML, or the way to another address.
    Page,
    /// A web answer that is no page.
    Other,
    /// Nothing a browser understands.
    NotWeb,
}

fn answer(head: &str) -> Answer {
    let head = head.to_lowercase();
    let mut lines = head.lines();
    let status = lines
        .next()
        .filter(|first| first.starts_with("http/1."))
        .and_then(|first| first.split_whitespace().nth(1));
    let Some(code) = status else {
        return Answer::NotWeb;
    };
    let is_html = lines
        .take_while(|line| !line.is_empty())
        .any(|line| line.starts_with("content-type:") && line.contains("text/html"));
    if code.starts_with('3') || is_html {
        Answer::Page
    } else {
        Answer::Other
    }
}

/// Where what listens at `at` shows a browser a page.
fn page_of(at: SocketAddr) -> Option<&'static str> {
    let ask = |path: &str| -> std::io::Result<String> {
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: localhost:{}\r\nAccept: text/html\r\nConnection: close\r\n\r\n",
            at.port()
        );
        let head = network::ask(at, request.as_bytes(), (ANSWERS, HEAD_MAX), |said| {
            said.windows(4).any(|w| w == b"\r\n\r\n")
        })?;
        Ok(String::from_utf8_lossy(&head).into_owned())
    };
    for path in PAGES {
        match answer(&ask(path).ok()?) {
            Answer::Page => return Some(path),
            Answer::Other => {}
            // It is not sent another request it does not understand.
            Answer::NotWeb => return None,
        }
    }
    None
}

/// What each address showed when it was last asked, by the program and the address: a database is
/// not to be sent a web request every few seconds.
type Asked = HashMap<(String, SocketAddr), (Option<&'static str>, Instant)>;
static ASKED: LazyLock<Mutex<Asked>> = LazyLock::new(Mutex::default);

fn asked() -> std::sync::MutexGuard<'static, Asked> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Fill in which addresses of `all` show a page, asking at the same time those not known yet.
fn find_pages(all: &mut [Vec<Running>]) {
    let known = {
        let mut known = asked();
        known.retain(|_, (page, at)| {
            page.is_some() || crate::system::clock::since(*at) < NO_PAGE_FOR
        });
        known.clone()
    };
    std::thread::scope(|scope| {
        for one in all.iter_mut().flatten() {
            for address in &mut one.addresses {
                let at = SocketAddr::new(address.ip, address.port);
                let key = (one.id.clone(), at);
                if let Some((page, _)) = known.get(&key) {
                    address.page = *page;
                    continue;
                }
                scope.spawn(move || {
                    address.page = page_of(at);
                    asked().insert(key, (address.page, crate::system::clock::instant()));
                });
            }
        }
    });
}

/// What runs from each of `folders`, or holds it. A folder that is not there holds nothing.
///
/// # Errors
/// The system cannot list its processes.
pub fn of(folders: &[PathBuf]) -> Result<Vec<Vec<Running>>, String> {
    // A folder that is gone keeps its place, and no process is in it.
    let real: Vec<PathBuf> = folders
        .iter()
        .map(|folder| crate::system::fs::resolved(folder).unwrap_or_else(|_| folder.clone()))
        .collect();
    if real.iter().all(|folder| !folder.holds_folder()) {
        return Ok(vec![Vec::new(); folders.len()]);
    }
    let inside = process::inside_each(&real)?;
    if inside.iter().all(Vec::is_empty) {
        return Ok(vec![Vec::new(); folders.len()]);
    }
    let seen = Seen::now(&real).ok_or("the system did not list its processes")?;
    let mut all: Vec<Vec<Running>> = inside.iter().map(|one| sorted(&seen, one)).collect();
    find_pages(&mut all);
    Ok(all)
}

/// Shut `program` down with everything below it: each process is asked to close, or, with `force`,
/// ended at once.
///
/// # Errors
/// It is nothing that can be shut down here.
pub fn shut_down(program: &Running, force: bool) -> Result<Ended, String> {
    if program.kind != Kind::Program {
        return Err(format!("{} is not shut down from here", program.name));
    }
    Ok(end(&program.pids, force))
}

/// Ask each of `pids` to close, or, with `force`, end it at once, and wait until they are gone.
#[must_use]
pub fn end(pids: &[u32], force: bool) -> Ended {
    let how = if force { Signal::Kill } else { Signal::Term };
    let runs = |pid: &u32| matches!(process::pid_alive(&pid.to_string()), Alive::Yes);
    for pid in pids {
        // One that ended with the process above it needs no signal; what still runs is seen below.
        let _ = process::signal(*pid, how);
    }
    let until = crate::system::clock::instant() + CLOSES;
    loop {
        let left: Vec<u32> = pids.iter().copied().filter(runs).collect();
        if left.is_empty() {
            return Ended::Yes;
        }
        if crate::system::clock::instant() >= until {
            return Ended::Refused(left);
        }
        crate::system::clock::sleep(LOOKS_AGAIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::process::Row;

    /// A process list from rows of pid, parent and command line.
    fn seen(all: &[(u32, u32, &str)]) -> Seen {
        let row = |&(pid, parent, _): &(u32, u32, &str)| Row {
            pid,
            parent,
            group: None,
            cpu: None,
            memory: None,
            age: None,
            name: String::new(),
        };
        Seen::of(
            all.iter().map(row).collect(),
            all.iter().map(|(p, _, c)| (*p, (*c).to_owned())).collect(),
        )
    }

    fn inside(pids: &[u32]) -> Vec<Inside> {
        let one = |pid: &u32| Inside {
            pid: *pid,
            name: String::new(),
            runs: true,
        };
        pids.iter().map(one).collect()
    }

    fn told(seen: &Seen, pids: &[u32]) -> Vec<(Kind, String, Vec<u32>)> {
        let mut all: Vec<_> = sorted(seen, &inside(pids))
            .into_iter()
            .map(|one| (one.kind, one.name, one.pids))
            .collect();
        all.sort_by_key(|(_, _, pids)| pids[0]);
        all
    }

    // Numbers no process has, so that the system is asked about none.
    const N: u32 = 900_000_000;

    #[test]
    fn a_server_an_agent_started_is_a_program_and_what_the_agent_runs_for_itself_is_not() {
        let seen = seen(&[
            (N, 1, "/Users/mina/.local/bin/claude --resume"),
            (N + 1, N, "/bin/zsh -c eval 'npm run dev'"),
            (N + 2, N + 1, "npm run dev"),
            (N + 3, N + 2, "node /w/node_modules/.bin/vite --port 3000"),
            (N + 4, N, "node /opt/tools/mcp-server.js"),
        ]);
        assert_eq!(
            told(&seen, &[N, N + 1, N + 2, N + 3, N + 4]),
            [
                (Kind::Agent, "claude".to_owned(), vec![N]),
                (Kind::Program, "npm".to_owned(), vec![N + 1, N + 2, N + 3]),
            ]
        );
    }

    #[test]
    fn a_terminal_stays_and_only_what_runs_in_it_is_a_program() {
        let seen = seen(&[
            (N, 1, "/Applications/iTerm.app/Contents/MacOS/iTerm2"),
            (N + 1, N, "-zsh"),
            (N + 2, N + 1, "python3.12 -m http.server 8000"),
            (
                N + 3,
                1,
                "/Applications/Editor.app/Contents/MacOS/Editor /w",
            ),
        ]);
        assert_eq!(
            told(&seen, &[N + 1, N + 2, N + 3]),
            [
                (Kind::Terminal, "zsh".to_owned(), vec![N + 1]),
                (Kind::Program, "http.server".to_owned(), vec![N + 2]),
                (Kind::Other, "Editor".to_owned(), vec![N + 3]),
            ]
        );
    }

    #[test]
    fn an_agent_below_a_program_never_ends_with_it() {
        let seen = seen(&[
            (N, 1, "/w/target/debug/ns ui --port 4300"),
            (N + 1, N, "codex exec"),
            (N + 2, N + 1, "bash -lc make"),
        ]);
        assert_eq!(
            told(&seen, &[N]),
            [(Kind::Program, "ns".to_owned(), vec![N])]
        );
    }

    #[test]
    fn a_program_elsewhere_with_a_file_open_there_is_not_one_to_shut_down() {
        let seen = seen(&[(N, 1, "tail -f /w/server.log")]);
        let mut held = inside(&[N]);
        held[0].runs = false;
        let all = sorted(&seen, &held);
        assert_eq!(all[0].kind, Kind::Other);
        assert!(shut_down(&all[0], true).is_err());
    }

    #[test]
    fn a_program_in_a_folder_with_blanks_keeps_its_name() {
        let mut seen = seen(&[(N, 1, "/Users/mina/My Tools/billing server --port 9")]);
        seen.rows[0].name = "billing".to_owned();
        assert_eq!(seen.called(N), "billing");
    }

    #[test]
    fn only_html_and_a_redirect_are_a_page() {
        for (head, says) in [
            (
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n",
                Answer::Page,
            ),
            (
                "HTTP/1.1 302 Found\r\nLocation: /sign-in\r\n\r\n",
                Answer::Page,
            ),
            (
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\ntext/html",
                Answer::Other,
            ),
            ("-ERR unknown command 'GET'\r\n", Answer::NotWeb),
            ("", Answer::NotWeb),
        ] {
            assert_eq!(answer(head), says, "{head}");
        }
    }
}
