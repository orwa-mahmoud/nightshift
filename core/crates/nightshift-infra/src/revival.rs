//! Starting a revival: take the lease for the next generation, carry the worker's recorded model
//! and effort, run the host's command in the work target with the revival marks, attach its
//! process to the lease, and hand the lease back once it returns cleanly.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use nightshift_domain::worker_choice::{extra_value, launch_choice, Kind};

use crate::lease::{self, Refused};
use crate::shift_records::session_line;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// Programs whose command line takes the worker's model and effort flags.
const WORKER_PROGRAMS: &[&str] = &[
    "claude",
    "codex",
    "agent",
    "cursor-agent",
    "agy",
    "antigravity",
];

/// The model and effort a revival carries from the run's worker-result record, with the flags
/// that pass them; nothing when the command already names a model, or for another program.
fn revival_choice(site: &Site, host: &str, argv: &[String]) -> (Vec<String>, String, String) {
    let Some(program) = argv.first() else {
        return (Vec::new(), String::new(), String::new());
    };
    if !WORKER_PROGRAMS.contains(&program.rsplit('/').next().unwrap_or("")) {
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
    if (model.is_empty() && effort.is_empty()) || extra_value(Kind::Model, host, argv).is_some() {
        return (Vec::new(), model, effort);
    }
    if host == "cursor" && cursor_model_recorded(site) {
        return (Vec::new(), model, effort);
    }
    match launch_choice(host, &model, &effort, &[]) {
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
    /// The program could not be started.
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
    /// The command, its last word the prompt; the worker's flags go before the prompt.
    pub argv: Vec<String>,
}

/// Run a revival child to its end and report how it ended.
#[must_use]
pub fn run_child(site: &Site, r: &Revival<'_>) -> Child {
    let (flags, model, effort) = revival_choice(site, r.host, &r.argv);
    let mut argv = r.argv.clone();
    if !flags.is_empty() {
        // The flags go before the last word, the prompt.
        let at = argv.len().saturating_sub(1);
        argv.splice(at..at, flags);
    }
    let Ok((generation, nonce)) = lease::takeover(site, r.session, r.host) else {
        return Child::LeaseRefused;
    };
    let mark = crate::worker::progress_mark(site);
    let cli_worker = crate::hosts::field(r.host, "CLI_WORKER").as_deref() == Some("1");
    let (out, err) = if cli_worker {
        let Some(log) = site.path("worker-output") else {
            return Child::NotStarted;
        };
        if let Some(dir) = log.parent() {
            if let Err(e) = fs::create_dir_all(dir) {
                eprintln!("nightshift: {} was not created: {e}", dir.display());
            }
        }
        let Ok(file) = fs::OpenOptions::new().create(true).append(true).open(&log) else {
            return Child::NotStarted;
        };
        let Ok(copy) = file.try_clone() else {
            return Child::NotStarted;
        };
        (Stdio::from(file), Stdio::from(copy))
    } else {
        (Stdio::null(), Stdio::null())
    };
    let Some((program, rest)) = argv.split_first() else {
        return Child::NotStarted;
    };
    let spawned = Command::new(program)
        .args(rest)
        .current_dir(r.work_target)
        .env(r.project_env, r.project)
        .env("NIGHTSHIFT_REVIVAL", "1")
        .env("NIGHTSHIFT_LEASE_GENERATION", generation.to_string())
        .env("NIGHTSHIFT_LEASE_NONCE", &nonce)
        .env("NIGHTSHIFT_WORKER_MARK", &mark)
        .env("NIGHTSHIFT_WORKER_MODEL", &model)
        .env("NIGHTSHIFT_WORKER_EFFORT", &effort)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn();
    let Ok(mut child) = spawned else {
        return Child::NotStarted;
    };
    let pid = child.id().to_string();
    let start = crate::process::start_time(&pid);
    if let Err(e) = lease::attach_process(site, r.host, &nonce, generation, &pid, &start) {
        eprintln!("nightshift: the revival's process was not attached to its lease: {e:?}");
    }
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
    if cli_worker {
        crate::host_adapter::worker_usage_record(site);
    } else if code == 0 {
        if let Err(e) = hand_back(site, r.host, &nonce, generation) {
            eprintln!("nightshift: the lease was not handed back after the revival: {e:?}");
        }
    }
    Child::Exited(code)
}

/// After a revival that returned cleanly: the lease goes back to the recorded conversation at
/// the next generation, with no nonce and no process.
///
/// # Errors
/// The lease no longer names this revival, or its lock is busy.
pub fn hand_back(site: &Site, host: &str, nonce: &str, generation: u64) -> Result<(), Refused> {
    let session = session_line(site, 1);
    lease::rewrite(site, |current| {
        if current.host != host || current.nonce != nonce || current.generation != generation {
            return None;
        }
        Some(lease::Lease {
            session: if session.is_empty() {
                current.session.clone()
            } else {
                session.clone()
            },
            host: host.to_owned(),
            generation: generation + 1,
            nonce: String::new(),
            pid: String::new(),
            start: String::new(),
        })
    })
}
