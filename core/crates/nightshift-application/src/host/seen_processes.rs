//! The processes of the computer with their command lines, and whom each belongs to: an agent, what
//! an agent started, Nightshift or nobody of these.

use std::collections::HashMap;
use std::path::PathBuf;

use nightshift_domain::control_room::{Group, Owner};

use crate::host::asked_agent::{self, is_agents, one_of, RUNNERS};
use crate::host::hosts;
use crate::host::running_programs::Kind;
use crate::system::process::{self, Row};

/// Nightshift's own program, which watches over a shift.
const NIGHTSHIFT: &str = "ns";
/// The verb by which it serves its app, as any other server.
const SERVES: &str = "ui";
const SHELLS: [&str; 7] = ["sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh"];
/// The part of an application's path on macOS that its own processes share.
const APPLICATION: &str = ".app/Contents/";

/// What only a program of an application's helpers is given, whatever the application: its kind.
const HELPER: &str = "--type=";
/// The start of a shell command by which Nightshift runs an agent in the background.
const RUNS_AGENT: &str = "$NIGHTSHIFT";

/// The process list, with the command line of each process.
pub(crate) struct Seen {
    pub rows: Vec<Row>,
    commands: HashMap<u32, String>,
    /// Where each process is among `rows`.
    at: HashMap<u32, usize>,
}

/// A running agent: a command that holds one conversation, or an application that holds its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentSeen {
    /// The process the others of it are below.
    pub pid: u32,
    pub host: &'static str,
    pub is_application: bool,
}

/// The name of a program without its folder and the `-` of a login shell.
pub(crate) fn base(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.trim_start_matches('-').trim_end_matches(".exe")
}

impl Seen {
    /// The processes as they are now. A path below one of `folders` is read from there on: a folder's
    /// name may hold blanks, which a command line does not mark.
    pub fn now(folders: &[PathBuf]) -> Option<Self> {
        let shorter = |command: String| {
            folders.iter().fold(command, |command, folder| {
                command.replace(&format!("{}/", folder.display()), "")
            })
        };
        let commands = process::commands()?.into_iter();
        let commands = commands.map(|(pid, c)| (pid, shorter(c))).collect();
        Some(Self::of(process::table()?, commands))
    }

    pub fn of(rows: Vec<Row>, commands: HashMap<u32, String>) -> Self {
        let at = rows.iter().enumerate().map(|(n, r)| (r.pid, n)).collect();
        Self { rows, commands, at }
    }

    pub fn row(&self, pid: u32) -> Option<&Row> {
        self.at.get(&pid).map(|n| &self.rows[*n])
    }

    /// The process that started `pid`, while it runs.
    fn parent(&self, pid: u32) -> Option<u32> {
        let child = self.row(pid)?;
        let parent = self.row(child.parent)?;
        process::started_by(child, parent).then_some(parent.pid)
    }

    pub fn command(&self, pid: u32) -> &str {
        self.commands.get(&pid).map_or("", String::as_str)
    }

    /// The program a process runs, and the words given to it. It is read from the command line, which
    /// a runtime may have changed to say more; the process list settles where a path with blanks ends.
    pub fn words(&self, pid: u32) -> (&str, impl Iterator<Item = &str>) {
        let command = self.command(pid);
        let name = self.row(pid).map(|r| &r.name);
        let end = name
            .filter(|n| !n.is_empty() && command.starts_with('/'))
            .and_then(|name| {
                // A folder above the program may begin as the program is called.
                command
                    .match_indices(&format!("/{name}"))
                    .map(|(at, found)| at + found.len())
                    .find(|end| command[*end..].is_empty() || command[*end..].starts_with(' '))
            });
        let end = end.unwrap_or_else(|| command.find(' ').unwrap_or(command.len()));
        (base(&command[..end]), command[end..].split_whitespace())
    }

    fn program(&self, pid: u32) -> &str {
        self.words(pid).0
    }

    fn is_agent(&self, pid: u32) -> bool {
        let (first, mut rest) = self.words(pid);
        let second = rest.next().unwrap_or("");
        // An agent's own program may be a script: its runtime is named before it.
        is_agents(first)
            || one_of(first, &RUNNERS) && is_agents(base(second))
            || first == NIGHTSHIFT && second != SERVES
    }

    pub fn is_shell(&self, pid: u32) -> bool {
        SHELLS.contains(&self.program(pid))
    }

    /// A shell with no script and no command to run waits for a person to type.
    pub fn is_terminal(&self, pid: u32) -> bool {
        self.is_shell(pid)
            && self
                .words(pid)
                .1
                .all(|word| word.starts_with('-') && !word.starts_with("--") && !word.contains('c'))
    }

    pub fn application(&self, pid: u32) -> Option<&str> {
        let (before, _) = self.command(pid).split_once(APPLICATION)?;
        before.rsplit('/').next()
    }

    /// The agent or the application that runs the process `pid` for itself: the nearest one above
    /// it with no shell between them. What a shell runs was started on its own.
    pub fn works_for(&self, pid: u32) -> Option<(Kind, u32, String)> {
        let above = process::parents(&self.rows, pid).into_iter().map(|r| r.pid);
        for one in std::iter::once(pid).chain(above) {
            if self.is_agent(one) {
                return Some((Kind::Agent, one, self.agent_name(one)));
            }
            if let Some(name) = self.application(one) {
                let agent = is_agents(name);
                let kind = if agent { Kind::Agent } else { Kind::Other };
                return Some((kind, one, name.to_owned()));
            }
            if self.is_shell(one) {
                return None;
            }
        }
        None
    }

    fn agent_name(&self, pid: u32) -> String {
        let (first, mut rest) = self.words(pid);
        if first == NIGHTSHIFT {
            return "Nightshift".to_owned();
        }
        if is_agents(first) {
            return first.to_owned();
        }
        base(rest.next().unwrap_or(first)).to_owned()
    }

    /// What a person calls the process `pid`: the script or module a runtime runs, else the program.
    pub fn called(&self, pid: u32) -> String {
        let (first, mut words) = self.words(pid);
        if !one_of(first, &RUNNERS) && !SHELLS.contains(&first) {
            return first.to_owned();
        }
        while let Some(word) = words.next() {
            match word {
                "-m" => return words.next().unwrap_or(first).to_owned(),
                "-c" | "-e" => break,
                _ if word.starts_with('-') => {}
                _ => return base(word).to_owned(),
            }
        }
        first.to_owned()
    }

    /// The topmost process above `pid`, or itself, that runs from the same folder and is a program of
    /// its own.
    pub fn top(&self, pid: u32, there: &[u32]) -> u32 {
        process::parents(&self.rows, pid)
            .into_iter()
            .map(|r| r.pid)
            .take_while(|up| !self.is_agent(*up) && !self.is_terminal(*up))
            .filter(|up| there.contains(up))
            .last()
            .unwrap_or(pid)
    }

    /// `top` and every process below it, without the agents it started and theirs.
    pub fn below(&self, top: u32) -> Vec<u32> {
        let all = self.tree(top);
        let agents: Vec<u32> = all.iter().copied().filter(|p| self.is_agent(*p)).collect();
        let theirs: Vec<u32> = process::tree(&self.rows, &agents)
            .iter()
            .map(|r| r.pid)
            .collect();
        all.into_iter().filter(|p| !theirs.contains(p)).collect()
    }

    /// `top` and every process below it.
    pub fn tree(&self, top: u32) -> Vec<u32> {
        let all = process::tree(&self.rows, &[top]);
        all.iter().map(|r| r.pid).collect()
    }

    /// The agents that run, and the processes that are an agent's own or Nightshift's.
    pub fn own(&self) -> Own {
        let helped: Vec<u32> = self
            .rows
            .iter()
            .filter(|row| self.words(row.pid).1.any(|word| word.starts_with(HELPER)))
            .filter_map(|row| self.parent(row.pid))
            .collect();
        let mut agents: Vec<AgentSeen> = Vec::new();
        let own: HashMap<u32, Owner> = self
            .rows
            .iter()
            .filter_map(|row| {
                let pid = row.pid;
                if self.is_nightshift(pid) {
                    return Some((pid, Owner::NIGHTSHIFT));
                }
                let agent = self.agent_of(pid, &helped)?;
                let root = agent.pid;
                if agents.iter().all(|known| known.pid != root) {
                    agents.push(agent);
                }
                let owner = Owner {
                    group: Group::Agent,
                    agent: Some(root),
                    ..Owner::NOBODY
                };
                Some((pid, owner))
            })
            .collect();
        Own { agents, own }
    }

    /// The owner of every process. `marked` says what is known of the agent that started a process
    /// nothing that runs started, from what the process was given.
    pub fn owners(&self, Own { agents, own }: Own, marked: impl Fn(u32) -> Option<Mark>) -> Owners {
        let mut all: HashMap<u32, Owner> = HashMap::new();
        let mut alone: Vec<u32> = Vec::new();
        for row in &self.rows {
            match self.above(row.pid, &own) {
                Ok((at, owner)) if at == row.pid || owner.group != Group::Agent => {
                    all.insert(row.pid, owner);
                }
                Ok((_, owner)) => {
                    let group = Group::Started;
                    all.insert(row.pid, Owner { group, ..owner });
                }
                Err(top) if top == row.pid => alone.push(top),
                Err(_) => {}
            }
        }
        let of_top: HashMap<u32, Owner> = alone
            .iter()
            .map(|top| (*top, self.marked(*top, marked(*top), &agents)))
            .collect();
        for row in &self.rows {
            if let Err(top) = self.above(row.pid, &own) {
                let owner = of_top.get(&top).copied().unwrap_or(Owner::UNKNOWN);
                all.insert(row.pid, owner);
            }
        }
        Owners { agents, all }
    }

    /// The process `pid` and those above it, up to and with the first one `is_last` holds for.
    pub fn above_until(&self, pid: u32, is_last: impl Fn(u32) -> bool) -> Vec<u32> {
        let mut all = vec![pid];
        while let Some(up) = self.parent(all[all.len() - 1]) {
            if up <= FIRST || all.contains(&up) {
                break;
            }
            all.push(up);
            if is_last(up) {
                break;
            }
        }
        all
    }

    /// The nearest process from `pid` upwards whose owner is known, or the highest one below the
    /// system's first process.
    fn above(&self, pid: u32, own: &HashMap<u32, Owner>) -> Result<(u32, Owner), u32> {
        let mut at = pid;
        // No chain is longer than the list: two may name each other.
        for _ in 0..self.rows.len() {
            if let Some(owner) = own.get(&at) {
                return Ok((at, *owner));
            }
            match self.parent(at) {
                Some(up) if up > FIRST => at = up,
                _ => break,
            }
        }
        Err(at)
    }

    /// The owner of the process `top`, which nothing that runs started.
    fn marked(&self, top: u32, mark: Option<Mark>, agents: &[AgentSeen]) -> Owner {
        let started = Owner {
            group: Group::Started,
            ..Owner::NOBODY
        };
        match mark {
            Some(Mark::Of(agent)) => Owner {
                agent: Some(agent),
                ..started
            },
            Some(Mark::Ended) => Owner {
                is_left: true,
                ..started
            },
            // Which of them it was is not told.
            Some(Mark::Host(host)) => Owner {
                is_left: agents.iter().all(|agent| agent.host != host),
                ..started
            },
            None if self.is_orphan(top) || self.command(top).is_empty() => Owner::UNKNOWN,
            None => Owner::NOBODY,
        }
    }

    /// Whether the program that started `pid` is gone: it is in a group whose leader ended, or names
    /// a parent that is not there. What the system starts by itself leads its own group.
    fn is_orphan(&self, pid: u32) -> bool {
        self.row(pid).is_some_and(|row| match row.group {
            Some(leader) => leader != pid && leader > FIRST && self.row(leader).is_none(),
            None => row.parent > FIRST && self.parent(pid).is_none(),
        })
    }

    fn is_nightshift(&self, pid: u32) -> bool {
        self.program(pid) == NIGHTSHIFT
            || self.is_shell(pid) && self.command(pid).contains(RUNS_AGENT)
    }

    /// The host whose command the process `pid` runs; a script's runtime is named before it.
    fn command_host(&self, pid: u32) -> Option<&'static str> {
        let (first, mut rest) = self.words(pid);
        asked_agent::host_of(first).or_else(|| {
            one_of(first, &RUNNERS)
                .then(|| asked_agent::host_of(base(rest.next()?)))
                .flatten()
        })
    }

    /// Whether the command answers other programs instead of holding a conversation of its own.
    fn serves(&self, host: &str, pid: u32) -> bool {
        let verbs = hosts::field(host, "SERVES").unwrap_or_default();
        self.words(pid)
            .1
            .any(|word| verbs.split_whitespace().any(|verb| verb == word))
    }

    /// The agent's application the process `pid` is a part of, by its host and its name.
    fn application_host(&self, pid: u32) -> Option<(&'static str, &str)> {
        let name = self.application(pid)?;
        Some((asked_agent::host_of_application(name)?, name))
    }

    /// The agent whose own program the process `pid` is. `helped` are the processes that have
    /// helpers as applications do.
    fn agent_of(&self, pid: u32, helped: &[u32]) -> Option<AgentSeen> {
        let host = self.command_host(pid);
        let is_helper = || self.words(pid).1.any(|word| word.starts_with(HELPER));
        if let Some(host) = host {
            if !self.serves(host, pid) && !helped.contains(&pid) && !is_helper() {
                return Some(AgentSeen {
                    pid: self.first_of(pid, |up| {
                        self.command_host(up) == Some(host) && !helped.contains(&up)
                    }),
                    host,
                    is_application: false,
                });
            }
        }
        // What no agent's command runs is a part of an application only by its own path.
        let climb = if host.is_some() { CLIMB } else { 1 };
        let chain = std::iter::successors(Some(pid), |at| self.parent(*at)).take(climb);
        for at in chain {
            let found = self.application_host(at);
            if let Some((of, name)) = found.filter(|(of, _)| at == pid || host == Some(*of)) {
                return Some(AgentSeen {
                    pid: self.main_of(name, at),
                    host: of,
                    is_application: true,
                });
            }
        }
        if let Some(host) = host.filter(|host| self.serves(host, pid)) {
            return Some(AgentSeen {
                pid: self.first_of(pid, |up| self.command_host(up) == Some(host)),
                host,
                is_application: false,
            });
        }
        // An application on a system whose applications are no folders is known by its helpers.
        let program = self.program(pid);
        let host = asked_agent::host_of_application(program)
            .filter(|_| is_helper() || helped.contains(&pid))?;
        Some(AgentSeen {
            pid: self.first_of(pid, |up| self.program(up) == program),
            host,
            is_application: true,
        })
    }

    /// The highest process above `pid` that `is_same` holds for without a gap, or `pid` itself.
    fn first_of(&self, pid: u32, is_same: impl Fn(u32) -> bool) -> u32 {
        std::iter::successors(Some(pid), |at| self.parent(*at).filter(|up| is_same(*up)))
            .take(CLIMB)
            .last()
            .unwrap_or(pid)
    }

    /// The process an application began with: the oldest that runs its own program.
    fn main_of(&self, application: &str, otherwise: u32) -> u32 {
        let of_it = |row: &&Row| self.application(row.pid) == Some(application);
        let all: Vec<&Row> = self.rows.iter().filter(of_it).collect();
        all.iter()
            .filter(|row| self.program(row.pid) == application)
            .chain(&all)
            .map(|row| row.pid)
            .next()
            .unwrap_or(otherwise)
    }
}

/// The system's first process, which takes in what others left.
const FIRST: u32 = 1;
/// How many processes above one are looked at.
const CLIMB: usize = 12;

/// What a process was given that says which agent started it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The conversation of this agent, which runs.
    Of(u32),
    /// A conversation no running agent holds.
    Ended,
    /// An agent of this host, and nothing says which.
    Host(&'static str),
}

/// The agents that run with their own processes, and Nightshift's.
pub(crate) struct Own {
    pub agents: Vec<AgentSeen>,
    pub own: HashMap<u32, Owner>,
}

/// Whom everything that runs belongs to.
pub(crate) struct Owners {
    pub agents: Vec<AgentSeen>,
    pub all: HashMap<u32, Owner>,
}

/// A process table from process, parent, group leader and command of each, all a minute old.
#[cfg(test)]
pub(crate) fn seen(all: &[(u32, u32, u32, &str)]) -> Seen {
    let rows = all.iter().map(|&(pid, parent, group, command)| Row {
        pid,
        parent,
        group: Some(group),
        cpu: Some(0),
        memory: Some(0),
        age: Some(60),
        name: base(command.split(' ').next().unwrap_or("")).to_owned(),
    });
    let commands = all.iter().map(|(pid, .., c)| (*pid, (*c).to_owned()));
    Seen::of(rows.collect(), commands.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owners(seen: &Seen, marked: impl Fn(u32) -> Option<Mark>) -> Owners {
        seen.owners(seen.own(), marked)
    }

    #[test]
    fn everything_below_an_agent_is_what_it_started() {
        let seen = seen(&[
            (1, 0, 1, "/sbin/launchd"),
            (10, 1, 10, "-zsh"),
            (20, 10, 20, "/usr/local/bin/claude --resume"),
            (21, 20, 20, "/bin/zsh -c npm run dev"),
            (22, 21, 20, "node /w/vite.js"),
            (30, 20, 20, "/opt/codex/bin/codex exec go"),
            (31, 30, 20, "python3 serve.py"),
            (40, 1, 40, "/usr/bin/postgres"),
            (50, 20, 20, "/opt/nightshift/ns start-watchman"),
        ]);
        let found = owners(&seen, |_| None);
        let of = |pid: u32| (found.all[&pid].group, found.all[&pid].agent);
        assert_eq!(of(20), (Group::Agent, Some(20)));
        assert_eq!(of(22), (Group::Started, Some(20)));
        assert_eq!(of(30), (Group::Agent, Some(30)));
        assert_eq!(of(31), (Group::Started, Some(30)), "the nearest agent's");
        assert_eq!(of(40), (Group::Other, None));
        assert_eq!(of(50), (Group::Nightshift, None));
        assert_eq!(of(10), (Group::Other, None), "what runs the agent");
        assert_eq!(found.all.len(), seen.rows.len());
    }

    #[test]
    fn what_outlived_its_agent_is_left_behind() {
        let seen = seen(&[
            (1, 0, 1, "/sbin/launchd"),
            (20, 1, 20, "claude"),
            (60, 1, 55, "node /w/vite.js"),
            (61, 60, 55, "esbuild --service"),
            (70, 1, 70, "redis-server"),
            (80, 1, 79, "python3 worker.py"),
        ]);
        let found = owners(&seen, |pid| match pid {
            60 => Some(Mark::Ended),
            70 => Some(Mark::Of(20)),
            _ => None,
        });
        assert!(found.all[&60].is_left && found.all[&61].is_left);
        assert_eq!(found.all[&61].group, Group::Started);
        let of_running = found.all[&70];
        assert_eq!((of_running.agent, of_running.is_left), (Some(20), false));
        let nobody_knows = found.all[&80];
        assert_eq!(
            (nobody_knows.group, nobody_knows.is_known),
            (Group::Other, false)
        );
    }

    #[test]
    fn an_application_is_one_agent_with_its_helpers_and_servers() {
        let app = "/Applications/ChatGPT.app/Contents";
        let (main, helper, server) = (
            format!("{app}/MacOS/ChatGPT"),
            format!("{app}/Frameworks/Codex (Renderer).app/Contents/MacOS/Codex --type=renderer"),
            format!("{app}/Resources/codex app-server"),
        );
        let seen = seen(&[
            (1, 0, 1, "/sbin/launchd"),
            (10, 1, 10, &main),
            (11, 10, 10, &helper),
            (12, 10, 12, &server),
            (13, 12, 13, "/bin/zsh -c make"),
            (14, 1, 14, "codex app-server"),
        ]);
        let found = owners(&seen, |_| None);
        let pids: Vec<_> = found
            .agents
            .iter()
            .map(|a| (a.pid, a.is_application))
            .collect();
        assert_eq!(pids, [(10, true), (14, false)]);
        for pid in [10, 11, 12] {
            assert_eq!(found.all[&pid].group, Group::Agent, "{pid}");
            assert_eq!(found.all[&pid].agent, Some(10), "{pid}");
        }
        assert_eq!(found.all[&13].group, Group::Started);
    }
}
