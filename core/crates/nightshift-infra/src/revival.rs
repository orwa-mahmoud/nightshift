//! Starting a revival: take the lease for the next generation, carry the worker's recorded model
//! and effort, run the host's command in the work target with the revival marks, attach its
//! process to the lease, and hand the lease back once it returns cleanly.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Command, Stdio};

use nightshift_domain::worker_choice::{extra_value, launch_choice, Kind};

use crate::lease::{self, Refused};
use crate::prompt::{self, Prompt};
use crate::shift_records::session_line;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// Whether `program` is a registered host's CLI, whose command line takes the worker's model and
/// effort flags: the name its descriptor gives, or another name the descriptor lists for it.
fn worker_program(program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or("");
    crate::hosts::names().into_iter().any(|host| {
        let field = |key| crate::hosts::field(host, key).unwrap_or_default();
        field("BIN") == name || field("BIN_ALIASES").split_whitespace().any(|a| a == name)
    })
}

/// The model and effort a revival carries from the shift's worker-result record, with the flags
/// that pass them; nothing when the command already names a model, or for another program.
fn revival_choice(site: &Site, host: &str, argv: &[String]) -> (Vec<String>, String, String) {
    let Some(program) = argv.first() else {
        return (Vec::new(), String::new(), String::new());
    };
    if !worker_program(program) {
        return (Vec::new(), String::new(), String::new());
    }
    let Some(record) = site.path("worker-result").filter(|f| is_plain_file(f)) else {
        return (Vec::new(), String::new(), String::new());
    };
    let text = fs::read_to_string(record).unwrap_or_default();
    let field = |name: &str| {
        text.lines()
            .filter_map(|l| l.strip_prefix(&format!("{name}=")))
            .next_back()
            .unwrap_or("")
            .to_owned()
    };
    let (model, effort) = (field("model"), field("effort"));
    let spelling = crate::hosts::spelling(host);
    if (model.is_empty() && effort.is_empty())
        || extra_value(Kind::Model, &spelling, argv).is_some()
    {
        return (Vec::new(), model, effort);
    }
    if spelling.effort_in_model() && cursor_model_recorded(site) {
        return (Vec::new(), model, effort);
    }
    match launch_choice(&spelling, &model, &effort, &[]) {
        Ok(choice) => (choice.flags, choice.model, choice.effort),
        Err(_) => (Vec::new(), model, effort),
    }
}

fn cursor_model_recorded(site: &Site) -> bool {
    site.path("cursor-launch")
        .filter(|f| is_plain_file(f))
        .and_then(|f| fs::read_to_string(f).ok())
        .is_some_and(|t| t.lines().any(|l| l.starts_with("model=")))
}

/// How a revival child ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child {
    /// It ran and exited with this status.
    Exited(i32),
    /// The lease could not be taken, so nothing was started beside an unfenced session.
    LeaseRefused,
    /// A person wrote in the conversation meanwhile, and the shift is theirs.
    HandedOver,
    /// The program could not be started; the shift log says why.
    NotStarted,
}

/// What to run for a revival.
pub struct Revival<'a> {
    pub host: &'a str,
    /// The conversation the lease keeps, empty for a fresh one.
    pub session: &'a str,
    pub work_target: &'a Path,
    /// The host's project variable, and the workspace it names.
    pub project_env: &'a str,
    pub project: &'a Path,
    /// The command, without the prompt; the worker's flags go after it.
    pub argv: Vec<String>,
    /// Whether the command is one the owner wrote, which takes its prompt as its last argument. A
    /// host's own CLI reads it from its standard input.
    pub is_owners: bool,
    pub prompt: &'a Prompt,
}

/// The file that keeps what a worker says, for its output and for its errors, or why there is none.
fn worker_output(site: &Site) -> Result<(Stdio, Stdio), String> {
    let Some(log) = site.path("worker-output") else {
        return Err("this layout keeps no worker output".to_owned());
    };
    if let Some(dir) = log.parent() {
        if let Err(e) = fs::create_dir_all(dir) {
            eprintln!("nightshift: {} was not created: {e}", dir.display());
        }
    }
    let opened = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .and_then(|file| Ok((file.try_clone()?, file)));
    match opened {
        Ok((copy, file)) => Ok((Stdio::from(file), Stdio::from(copy))),
        Err(e) => Err(format!("{} could not be opened: {e}", log.display())),
    }
}

/// How much of the end of a revival's error output is read for its last words, in bytes.
const LAST_WORDS: u64 = 4_096;
/// The most characters of them the shift log quotes.
const QUOTED: usize = 300;

/// A file for what a revival says on its error output, on no disk once it is open.
fn errors_kept(site: &Site) -> io::Result<File> {
    let file = prompt::keep(site, "")?;
    let open = fs::OpenOptions::new().read(true).append(true).open(&file);
    prompt::drop_file(&file)?;
    open
}

/// The last line a revival wrote to `errors`; empty when it wrote none.
fn last_words(mut errors: File) -> io::Result<String> {
    let whole = errors.metadata()?.len();
    errors.seek(SeekFrom::Start(whole.saturating_sub(LAST_WORDS)))?;
    let mut end = Vec::new();
    errors.read_to_end(&mut end)?;
    let end = String::from_utf8_lossy(&end);
    let line = end.lines().map(str::trim).rfind(|line| !line.is_empty());
    Ok(line.unwrap_or_default().chars().take(QUOTED).collect())
}

/// Says in the shift log why the revival on `host` that ended with `code` failed, in its own words.
fn say_failure(site: &Site, host: &str, code: i32, errors: File) {
    let why = last_words(errors)
        .unwrap_or_else(|e| format!("what it said about it could not be read: {e}"));
    if !why.is_empty() {
        crate::shift_log::note(
            site,
            &format!("the {host} CLI ended with status {code}: {why}"),
        );
    }
}

/// Run a revival child to its end and report how it ended.
#[must_use]
pub fn run_child(site: &Site, r: &Revival<'_>) -> Child {
    let not_started = |why: &str| {
        crate::shift_log::note(
            site,
            &format!("the {} CLI could not be started: {why}", r.host),
        );
        Child::NotStarted
    };
    let (flags, model, effort) = revival_choice(site, r.host, &r.argv);
    let mut argv = r.argv.clone();
    argv.extend(flags);
    let whole = r.prompt.whole();
    if let Some(why) = prompt::refused(r.host, &whole) {
        return not_started(&format!("it cannot be given this prompt, which {why}"));
    }
    let input = if r.is_owners {
        argv.push(r.prompt.shown());
        Stdio::null()
    } else {
        match prompt::input(site, &whole) {
            Ok(file) => Stdio::from(file),
            Err(e) => return not_started(&format!("its prompt could not be written: {e}")),
        }
    };
    let Ok((generation, nonce)) = lease::takeover(site, r.session, r.host) else {
        return Child::LeaseRefused;
    };
    crate::progress::mark_launch(site, &nonce);
    // What a stream says is kept: no other record of the host has all of it.
    let cli_worker = crate::hosts::field(r.host, "CLI_WORKER").as_deref() == Some("1");
    let streams = cli_worker || argv.iter().any(|a| a == "stream-json");
    let (out, err, errors) = if streams {
        match worker_output(site) {
            Ok((out, err)) => (out, err, None),
            Err(why) => return not_started(&why),
        }
    } else {
        match errors_kept(site).and_then(|kept| Ok((kept.try_clone()?, kept))) {
            Ok((its, ours)) => (Stdio::null(), Stdio::from(its), Some(ours)),
            Err(e) => {
                return not_started(&format!("nothing could keep what it says goes wrong: {e}"))
            }
        }
    };
    let Some((program, rest)) = argv.split_first() else {
        return not_started("no command names it");
    };
    let spawned = Command::new(crate::hosts::invocable(program))
        .args(rest)
        .current_dir(r.work_target)
        .env(r.project_env, r.project)
        .env("NIGHTSHIFT_REVIVAL", "1")
        .env("NIGHTSHIFT_LEASE_GENERATION", generation.to_string())
        .env("NIGHTSHIFT_LEASE_NONCE", &nonce)
        .env("NIGHTSHIFT_WORKER_MODEL", &model)
        .env("NIGHTSHIFT_WORKER_EFFORT", &effort)
        .stdin(input)
        .stdout(out)
        .stderr(err)
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => return not_started(&format!("{program}: {e}")),
    };
    let pid = child.id().to_string();
    let start = crate::process::start_time(&pid);
    // A revival that already ended its shift has removed the lease: nothing is left to attach.
    lease::report(
        "attached to the revival's process",
        lease::attach_process(site, r.host, &nonce, generation, &pid, &start),
    );
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
    if let Some(errors) = errors.filter(|_| code != 0) {
        say_failure(site, r.host, code, errors);
    }
    if lease::load(site).is_some_and(|l| l.nonce != nonce) {
        return Child::HandedOver;
    }
    if cli_worker {
        crate::host_adapter::worker_usage_record(site);
    } else if code == 0 {
        lease::report(
            "handed back after the revival",
            hand_back(site, r.host, &nonce, generation),
        );
    }
    Child::Exited(code)
}

/// After a revival that returned cleanly: the lease goes back to the recorded conversation at
/// the next generation, with no nonce and no process, or is removed when no conversation is
/// recorded.
///
/// # Errors
/// The lease no longer names this revival, or its lock is busy.
pub fn hand_back(site: &Site, host: &str, nonce: &str, generation: u64) -> Result<(), Refused> {
    lease::restore_to(site, &session_line(site, 1), None, |current| {
        current.host == host && current.nonce == nonce && current.generation == generation
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A single-shift site whose lease a revival of `host` holds, for `session`.
    fn leased(name: &str, session: &str) -> (std::path::PathBuf, Site) {
        let dir = std::env::temp_dir().join(format!("ns-revival-{name}-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("the old fixture is removed");
        }
        fs::create_dir_all(dir.join(nightshift_domain::layout::STATE_FOLDER))
            .expect("the fixture is made");
        let site = Site::open(&dir, None).expect("the site opens");
        let file = site.path("lease").expect("the layout keeps a lease");
        fs::write(&file, format!("{session}\nclaude\n2\nclaude.2.nonce\n\n\n"))
            .expect("the lease is written");
        (dir, site)
    }

    #[test]
    fn a_revival_with_no_conversation_to_name_removes_its_lease() {
        let (dir, site) = leased("unowned", "");
        assert_eq!(hand_back(&site, "claude", "claude.2.nonce", 2), Ok(()));
        assert!(
            lease::load(&site).is_none(),
            "an unowned lease fences nobody and is removed"
        );
        fs::remove_dir_all(dir).expect("the fixture is removed");
    }

    #[cfg(unix)]
    #[test]
    fn a_revival_that_fails_says_why_in_the_shift_log() {
        let (dir, site) = leased("failed", "s1");
        let prompt = Prompt::from("go on".to_owned());
        let revival = |script: &str| Revival {
            host: "codex",
            session: "s1",
            work_target: &dir,
            project_env: "CODEX_PROJECT_DIR",
            project: &dir,
            argv: ["sh", "-c", script].map(str::to_owned).to_vec(),
            is_owners: false,
            prompt: &prompt,
        };
        let log = || {
            let file = site.path("shift-log").expect("the layout keeps a log");
            fs::read_to_string(file).unwrap_or_default()
        };
        assert_eq!(
            run_child(&site, &revival("echo fine >&2")),
            Child::Exited(0)
        );
        assert!(!log().contains("fine"), "{}", log());
        let failing = revival("echo starting >&2; echo 'no network' >&2; exit 7");
        assert_eq!(run_child(&site, &failing), Child::Exited(7));
        assert!(
            log().contains("the codex CLI ended with status 7: no network"),
            "{}",
            log()
        );
        fs::remove_dir_all(dir).expect("the fixture is removed");
    }

    #[test]
    fn a_revival_hands_its_lease_back_to_the_conversation() {
        let (dir, site) = leased("owned", "s1");
        assert_eq!(hand_back(&site, "claude", "claude.2.nonce", 2), Ok(()));
        let back = lease::load(&site).expect("the lease is kept");
        assert_eq!(
            (back.session.as_str(), back.generation, back.nonce.as_str()),
            ("s1", 3, "")
        );
        assert_eq!(
            hand_back(&site, "claude", "another", 3),
            Ok(()),
            "an interactive lease has nothing to give back"
        );
        fs::remove_dir_all(dir).expect("the fixture is removed");
    }
}
