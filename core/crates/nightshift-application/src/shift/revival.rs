//! Starting a revival: take the lease for the next generation, carry the worker's recorded model
//! and effort and the tools its rules choose, run the host's command in the work target with the
//! revival marks, attach its process to the lease, and hand the lease back once it returns cleanly.

use crate::system::fs;
use crate::system::process::{Command, Run as _, Stdio};
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use nightshift_domain::worker_choice::{extra_value, launch_choice, Kind};

use crate::crew::tool_selection;
use crate::host::cli;
use crate::host::prompt::{self, Prompt};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::lease::{self, Refused};
use crate::shift::shift_records::session_line;

/// Whether `program` is a registered host's CLI, whose command line takes the worker's model and
/// effort flags: the name its descriptor gives, or another name the descriptor lists for it.
fn worker_program(program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or("");
    crate::host::hosts::names().into_iter().any(|host| {
        let field = |key| crate::host::hosts::field(host, key).unwrap_or_default();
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
    let spelling = crate::host::hosts::spelling(host);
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

/// The arguments that give a revived worker on `host` the tools its rules choose, those it cannot
/// run without added, read again at every revival: those of a resumed launch when the command
/// resumes a recorded conversation, and none when the command does not start the host's own CLI,
/// when its selection is off, or when the command already sets what they would.
fn tool_flags(site: &Site, host: &str, argv: &[String]) -> Vec<String> {
    let Some((program, arguments)) = argv.split_first() else {
        return Vec::new();
    };
    tool_selection::launch_flags(site, host, program, arguments)
}

fn cursor_model_recorded(site: &Site) -> bool {
    site.path("cursor-launch")
        .filter(|f| is_plain_file(f))
        .and_then(|f| fs::read_to_string(f).ok())
        .is_some_and(|t| t.lines().any(|l| l.starts_with("model=")))
}

/// How a revival child ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Child {
    /// It ran and exited with this status.
    Exited(i32),
    /// The lease could not be taken, so nothing was started beside an unfenced session.
    LeaseRefused,
    /// A person wrote in the conversation meanwhile, and the shift is theirs.
    HandedOver,
    /// The program could not be started, and why.
    NotStarted(String),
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

/// How often a revival's process is looked at while it runs.
pub const LOOK: Duration = Duration::from_secs(60);

/// The command of a revival with the flags its worker takes. A host's own CLI is the program that
/// was found and checked for it.
fn command(site: &Site, r: &Revival<'_>, flags: Vec<String>) -> Result<Vec<String>, String> {
    let mut argv = r.argv.clone();
    argv.extend(flags);
    argv.extend(tool_flags(site, r.host, &r.argv));
    if r.is_owners {
        argv.push(r.prompt.shown());
        return Ok(argv);
    }
    let own = cli::found(r.host);
    match (own.path, argv.first_mut()) {
        (Some(path), Some(program)) => *program = path.display().to_string(),
        _ => return Err(own.warning.unwrap_or_default()),
    }
    Ok(argv)
}

/// Run a revival child to its end and report how it ended. Every [`LOOK`] until then `attend` is
/// given its process.
#[must_use]
pub fn run_child(site: &Site, r: &Revival<'_>, attend: &mut dyn FnMut(u32)) -> Child {
    let not_started =
        |why: &str| Child::NotStarted(format!("the {} CLI could not be started: {why}", r.host));
    let (flags, model, effort) = revival_choice(site, r.host, &r.argv);
    let argv = match command(site, r, flags) {
        Ok(argv) => argv,
        Err(why) => return not_started(&why),
    };
    let whole = r.prompt.whole();
    if let Some(why) = prompt::refused(r.host, &whole) {
        return not_started(&format!("it cannot be given this prompt, which {why}"));
    }
    let input = if r.is_owners {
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
    crate::shift::progress::mark_launch(site, &nonce);
    // What it says is kept: it tells why a revival failed, and no other record of a host that
    // streams has all of it.
    let (out, err) = match worker_output(site) {
        Ok(both) => both,
        Err(why) => return not_started(&why),
    };
    let Some((program, rest)) = argv.split_first() else {
        return not_started("no command names it");
    };
    let spawned = Command::new(crate::system::process::invocable(program))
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
    let child = match spawned {
        Ok(child) => child,
        Err(e) => return not_started(&format!("{program}: {e}")),
    };
    let process = child.id();
    let pid = process.to_string();
    let start = crate::system::process::start_time(&pid);
    // A revival that already ended its shift has removed the lease: nothing is left to attach.
    lease::report(
        "attached to the revival's process",
        lease::attach_process(site, r.host, &nonce, generation, &pid, &start),
    );
    let ended = crate::system::process::awaited(child);
    let status = loop {
        match ended.recv_timeout(LOOK) {
            Err(RecvTimeoutError::Timeout) => attend(process),
            Ok(status) => break status.ok(),
            Err(RecvTimeoutError::Disconnected) => break None,
        }
    };
    let code = status.and_then(|s| s.code()).unwrap_or(-1);
    if lease::load(site).is_some_and(|l| l.nonce != nonce) {
        return Child::HandedOver;
    }
    if crate::host::hosts::field(r.host, "CLI_WORKER").as_deref() == Some("1") {
        crate::host::host_adapter::worker_usage_record(site);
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
