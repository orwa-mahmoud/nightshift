//! The owner's emergency controls: Stop writes a stop-work order and stands the watchman down,
//! Reset also drops the runtime markers, deadline and tonight's policy, and Purge deletes the
//! project's Nightshift state after Reset.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::{workspace_root, WorkspaceError};
use crate::system::clock::{local_now, Precision};
use crate::system::process::{recorded, Alive};
use nightshift_domain::agent_line;

fn drop_key(site: &Site, key: &str) {
    if let Some(p) = site.path(key) {
        if let Err(e) = crate::system::write::drop_path(&p) {
            eprintln!("ns: could not remove {}: {e}", p.display());
        }
    }
}

/// TERM to the recorded process `pid`; `false` when it is not a number or the signal failed.
fn term(pid: &str) -> bool {
    pid.parse()
        .is_ok_and(|n| crate::system::process::signal(n, crate::system::process::Signal::Term))
}

/// TERM to `pid`'s process group, or to `pid` alone when it leads none.
fn term_group(pid: &str) -> bool {
    pid.parse()
        .is_ok_and(|n| crate::system::process::end_group(n, crate::system::process::Signal::Term))
}

/// The watchman's pid file: pid, start time, script and version.
#[must_use]
pub fn pidfile(path: &Path) -> Option<[String; 4]> {
    if !is_plain_file(path) {
        return None;
    }
    let (mut pid, mut start, mut script, mut version) =
        (String::new(), String::new(), String::new(), String::new());
    for (n, line) in fs::read_to_string(path).ok()?.lines().enumerate() {
        if let Some(v) = line.strip_prefix("start:") {
            v.clone_into(&mut start);
        } else if let Some(v) = line.strip_prefix("script:") {
            v.clone_into(&mut script);
        } else if let Some(v) = line.strip_prefix("version:") {
            v.clone_into(&mut version);
        } else if n == 0 {
            pid = line.chars().filter(|c| !c.is_whitespace()).collect();
        } else if start.is_empty() && script.is_empty() {
            line.clone_into(&mut start);
        }
    }
    Some([pid, start, script, version])
}

/// Whether the process `pid` runs a watchman: its command names one, or the recorded script.
#[must_use]
pub fn watchman_command_ok(pid: &str, script: &str) -> bool {
    let out = crate::system::process::command_line(pid).unwrap_or_default();
    if out.is_empty() {
        return false;
    }
    crate::shift::watchman_start::is_watchman_command(&out)
        || out.contains("start-watchman")
        || (!script.is_empty() && out.contains(script))
}

/// Why a recorded watchman was left running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Left {
    /// The recorded process could not be shown to be the watchman, or would not stop.
    Unverified,
    /// The sandbox this command runs in hides it, as the sentence says.
    Unseen(String),
}

/// Whether `pid` names a process a signal may go to: a number, and neither 0 nor the first process.
fn names_a_process(pid: &str) -> bool {
    !pid.is_empty()
        && pid.bytes().all(|b| b.is_ascii_digit())
        && !pid.parse::<u64>().is_ok_and(|p| p <= 1)
}

/// Stand the watchman down: `stopped`, or empty when there was none.
///
/// # Errors
/// The recorded watchman was left running, and why.
pub fn stop_watchman(site: &Site) -> Result<String, Left> {
    let (Some(file), tick) = (site.path("watchman"), site.path("watchman-tick")) else {
        return Ok(String::new());
    };
    let clear = || {
        for p in [Some(file.clone()), tick.clone()].into_iter().flatten() {
            if let Err(e) = crate::system::write::drop_path(&p) {
                eprintln!("ns: could not remove {}: {e}", p.display());
            }
        }
    };
    if file.is_link() {
        clear();
        return Ok("stopped".into());
    }
    let Some([pid, start, script, _]) = pidfile(&file) else {
        clear();
        return Ok(String::new());
    };
    if !names_a_process(&pid) {
        clear();
        return Ok(String::new());
    }
    if let Some(sentence) = crate::shift::watchman_start::unseen(site) {
        if crate::shift::watchman_start::penned(&file).is_none() {
            return Err(Left::Unseen(sentence.text));
        }
        // One inside a sandbox starts no agent, and stands down once its record is gone.
        clear();
        return Ok("stopped".into());
    }
    match recorded(&pid, &start) {
        Alive::No => {
            clear();
            return Ok(String::new());
        }
        Alive::Yes => {}
        _ => return Err(Left::Unverified),
    }
    if start.is_empty() && !watchman_command_ok(&pid, &script) {
        return Err(Left::Unverified);
    }
    if !term(&pid) && crate::system::process::pid_alive(&pid) == Alive::Yes {
        return Err(Left::Unverified);
    }
    clear();
    Ok("stopped".into())
}

/// What a stop-work order says when its owner gave no reason.
pub const STOPPED_BY_OWNER: &str = "stopped by owner";

/// Write the stop-work order with its reason and time. An order already there with the same reason
/// stands as it is. Returns whether this one was written: of several given at once, only the first is.
///
/// # Errors
/// The order could not be written.
pub fn write_stop(site: &Site, reason: &str) -> std::io::Result<bool> {
    let stop = site
        .path("stop")
        .ok_or_else(|| std::io::Error::other("no stop path"))?;
    let reason = if reason.is_empty() {
        STOPPED_BY_OWNER
    } else {
        reason
    };
    // The order takes its name whole, so whoever finds it reads its reason.
    let written = stop.with_extension(format!("{}.new", crate::system::env::process_id()));
    let text = format!("{reason} · {}\n", local_now(Precision::Second));
    let placed = fs::write(&written, text)
        .or_else(|e| {
            // On a full disk the file is made and holds nothing. The shift stops all the same.
            fs::File::create(&written)?;
            eprintln!("ns: the reason of the stop-work order was not written: {e}");
            Ok(())
        })
        .and_then(|()| place_stop(&written, &stop, reason));
    crate::system::write::drop_path(&written)?;
    placed
}

/// Give the order at `written` the name `stop`, in place of one with another reason.
fn place_stop(written: &Path, stop: &Path, reason: &str) -> std::io::Result<bool> {
    loop {
        match fs::hard_link(written, stop) {
            Ok(()) => return Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            // A file system without links takes the order by its name alone.
            Err(_) => {
                crate::system::write::drop_path(stop)?;
                return fs::rename(written, stop).map(|()| true);
            }
        }
        let same = crate::project::state_dir::is_plain_file(stop)
            && fs::read_to_string(stop)?
                .trim_end()
                .rsplit_once(" · ")
                .is_some_and(|(said, _)| said == reason);
        if same {
            return Ok(false);
        }
        crate::system::write::drop_path(stop)?;
    }
}

/// Write the stop-work order `stop` with its `reason`, unless one stands there already.
fn order_stop(stop: &Path, reason: &str) {
    if stop.is_there() && !stop.is_link() {
        return;
    }
    if let Err(e) = crate::system::write::drop_path(stop) {
        eprintln!("ns: could not remove {}: {e}", stop.display());
    }
    if let Err(e) = fs::write(
        stop,
        format!("{reason} · {}\n", local_now(Precision::Second)),
    ) {
        eprintln!("ns: the agent's stop-work order was not written: {e}");
    }
}

/// Write the stop-work order of the agent `agent`, unless it has one.
///
/// # Errors
/// This layout keeps no such order.
pub fn order_agent(site: &Site, agent: &str, reason: &str) -> Result<(), String> {
    let stop = site.for_shift(agent).path("stop").ok_or("no stop path")?;
    order_stop(&stop, reason);
    Ok(())
}

fn exited(pid: &str) -> bool {
    match crate::system::process::pid_alive(pid) {
        Alive::No | Alive::Invalid => true,
        Alive::Yes => crate::system::process::finished(pid),
        Alive::Unknown => false,
    }
}

/// Wait until a worker told to end has exited, killing one that ignores it after a short grace.
fn exits(pid: &str) -> bool {
    let settle = || {
        // Long enough for an agent to finish renewing its sign-in.
        (0..50).any(|_| {
            exited(pid) || {
                crate::system::clock::sleep(std::time::Duration::from_millis(100));
                false
            }
        })
    };
    if settle() {
        return true;
    }
    let ended = pid
        .parse()
        .is_ok_and(|n| crate::system::process::end_group(n, crate::system::process::Signal::Kill));
    if !ended {
        eprintln!("ns: worker {pid} could not be signalled");
    }
    settle()
}

/// `end`, which ends the agent's process `pid`, and then every command of that agent that goes on
/// without it: a host may give a command a process group of its own.
fn with_its_commands<T>(pid: &str, end: impl FnOnce() -> T) -> T {
    let commands = crate::shift::leaving::commands_of(pid);
    let out = end();
    for (command, start) in commands {
        if recorded(&command, &start) == Alive::Yes && term_group(&command) && !exits(&command) {
            eprintln!("ns: the command {command} of a stopped agent did not end");
        }
    }
    out
}

/// End the worker process `pid` with the commands it runs, by force when it does not go. Whether it
/// is gone.
#[must_use]
pub fn end_process(pid: &str) -> bool {
    if !names_a_process(pid) || exited(pid) {
        return true;
    }
    with_its_commands(pid, || {
        end_agent(pid);
        exits(pid)
    })
}

/// End the agent `agent` at once, whatever it runs, and wait until its process is gone. Answers as
/// [`agent_stop`].
///
/// # Errors
/// Its worker could not be shown to be the agent's, or would not go.
pub fn end_agent_now(site: &Site, agent: &str, reason: &str) -> Result<String, String> {
    let pid = crate::shift::lease::load(&site.for_shift(agent))
        .map(|lease| lease.pid)
        .or_else(|| crate::crew::agents::worker_result(site, agent, "pid"))
        .unwrap_or_default();
    with_its_commands(&pid, || {
        let state = agent_stop(site, agent, reason)?;
        if state == "stopped" && names_a_process(&pid) && !exits(&pid) {
            return Err("unverified".into());
        }
        Ok(state)
    })
}

/// Add to the shift log of the agent's shift that `agent` came to `state`, for `reason`.
pub fn log_agent(site: &Site, agent: &str, state: &str, reason: &str) {
    let said = if reason.is_empty() {
        state.to_owned()
    } else if reason.starts_with(state) {
        reason.to_owned()
    } else {
        format!("{state}: {reason}")
    };
    let shift = site
        .layout()
        .agent_field(agent, "parent")
        .unwrap_or_default();
    let line = agent_line::line(agent, &said);
    if let Err(e) = crate::shift::shift_log::append(&site.for_shift(&shift), &line) {
        eprintln!("ns: the shift log was not written: {e}");
    }
}

/// How the agents of a shift are stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// Each finishes the command it runs and starts nothing new.
    Gently,
    /// Whatever it runs is cut off.
    Now,
}

/// Stop the agent `agent` as `how` says: `stopped`, `absent`, or that it leaves later.
///
/// # Errors
/// As [`end_agent_now`].
pub fn stop_agent(site: &Site, agent: &str, reason: &str, how: Stop) -> Result<String, String> {
    match how {
        Stop::Gently => crate::shift::leaving::tell(site, agent, reason),
        Stop::Now => end_agent_now(site, agent, reason),
    }
}

/// TERM to the agent's process, said when it cannot be sent.
fn end_agent(pid: &str) {
    if !term_group(pid) {
        eprintln!("ns: the agent's process {pid} could not be signalled");
    }
}

/// Stop the worker of an agent without a lease, whose host is none Nightshift knows: its process is
/// the one its worker recorded.
fn stop_unleased(site: &Site, agent: &str) -> Result<String, String> {
    let recorded = |key| crate::crew::agents::worker_result(site, agent, key).unwrap_or_default();
    let pid = recorded("pid");
    if pid.is_empty() || crate::host::hosts::known(&recorded("host")) {
        return Ok("absent".into());
    }
    if crate::host::hosts::hidden(&pid, "") {
        return Err("unverified".into());
    }
    if crate::system::process::pid_alive(&pid) != Alive::Yes {
        return Ok("absent".into());
    }
    end_agent(&pid);
    Ok("stopped".into())
}

/// Stop an agent's worker: `stopped`, `absent`, or `Err` when it cannot be verified.
///
/// # Errors
/// The recorded worker could not be shown to be the agent's.
pub fn agent_stop(site: &Site, agent: &str, reason: &str) -> Result<String, String> {
    let one = site.for_shift(agent);
    order_agent(site, agent, reason)?;
    let lease = crate::shift::lease::load(&one).filter(|l| !l.pid.is_empty());
    let Some(lease) = lease else {
        return stop_unleased(site, agent);
    };
    if crate::host::hosts::hidden(&lease.pid, &lease.start) {
        return Err("unverified".into());
    }
    match recorded(&lease.pid, &lease.start) {
        Alive::No => return Ok("absent".into()),
        Alive::Yes => {}
        _ => return Err("unverified".into()),
    }
    end_agent(&lease.pid);
    Ok("stopped".into())
}

/// Close an agent's records: its ending written and its armed marker gone.
///
/// # Errors
/// The ending could not be written.
pub fn agent_close(site: &Site, agent: &str) -> std::io::Result<()> {
    let one = site.for_shift(agent);
    let (Some(ended), Some(armed)) = (one.path("ended"), one.path("armed")) else {
        return Err(std::io::Error::other("the agent has no records"));
    };
    if ended.is_link() {
        fs::remove_file(&ended)?;
    }
    if !ended.holds_file() {
        fs::write(&ended, "")?;
    }
    crate::crew::review_steps::over(&one, true);
    // No process of its own closes the span of a subagent's work.
    if let Err(e) = crate::crew::subagent_work::close(&one) {
        eprintln!(
            "ns: what {} spent was not recorded: {e}",
            agent_line::words(agent)
        );
    }
    crate::system::write::drop_path(&armed)
}

/// Stop every live agent of `run`, one `agent <name> <item> <state>` line each.
///
/// # Errors
/// An agent could not be stopped or closed; the lines are still given.
pub fn stop_agents(site: &Site, run: &str, reason: &str, how: Stop) -> Result<String, String> {
    let (mut out, mut ok) = (String::new(), true);
    for h in crate::crew::agents::of(site, run) {
        if site
            .for_shift(&h)
            .path("ended")
            .is_some_and(|e| e.holds_file())
        {
            continue;
        }
        let state = stop_agent(site, &h, reason, how).unwrap_or_else(|s| {
            ok = false;
            s
        });
        if (state == "stopped" || state == "absent") && agent_close(site, &h).is_err() {
            ok = false;
        }
        // One that still leaves is told of once it is gone.
        if state != crate::shift::leaving::STOPPING {
            log_agent(site, &h, &state, reason);
        }
        let item = site.layout().agent_field(&h, "item").unwrap_or_default();
        put!(out, "agent {h} {item} {state}\n");
    }
    if ok {
        Ok(out)
    } else {
        Err(out)
    }
}

/// Clear a lease no process or watchman owns any more.
///
/// # Errors
/// The lease lock could not be taken or the lease removed.
pub fn lease_reset_stale(site: &Site) -> std::io::Result<()> {
    let (Some(lease), Some(lock)) = (site.path("lease"), site.path("lease-lock")) else {
        return Ok(());
    };
    if !crate::system::lock::held(&lock) {
        crate::system::write::drop_path(&lock)?;
    }
    let _held = crate::system::lock::PidLock::acquire(&lock, 20)
        .ok_or_else(|| std::io::Error::other("the lease lock is busy"))?;
    crate::system::write::drop_path(&lease)?;
    let prefix = format!(
        "{}.tmp.",
        lease
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned())
    );
    if let Some(dir) = lease.parent() {
        for e in fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            if e.file_name().to_string_lossy().starts_with(&prefix) {
                crate::system::write::drop_path(&e.path())?;
            }
        }
    }
    Ok(())
}

const RUNTIME_MARKERS: [&str; 18] = [
    "armed",
    "ended",
    "session-end",
    "pulse",
    "open-calls",
    "turn-end",
    "mint-failed",
    "idle-watch",
    "list-seen",
    "session",
    "worker",
    "stall",
    "worker-blocked",
    "worker-mark",
    "notified",
    "watchman-tick",
    "mutex-scope",
    "lock",
];

/// Drop every runtime marker, the session and scope's temporary files, and the stale lease. The
/// site lock is the project's: one another process holds stays.
pub fn drop_runtime_markers(site: &Site) {
    let locked = site
        .path("lock")
        .is_some_and(|l| crate::system::lock::held(&l));
    for key in RUNTIME_MARKERS {
        if key == "lock" && locked {
            continue;
        }
        drop_key(site, key);
    }
    for key in ["session", "mutex-scope"] {
        let Some(p) = site.path(key) else { continue };
        let prefix = format!(
            "{}.tmp.",
            p.file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned())
        );
        for e in p
            .parent()
            .map(fs::read_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(Result::ok)
        {
            if e.file_name().to_string_lossy().starts_with(&prefix) {
                if let Err(err) = crate::system::write::drop_path(&e.path()) {
                    eprintln!("ns: could not remove {}: {err}", e.path().display());
                }
            }
        }
    }
    if let Err(e) = lease_reset_stale(site) {
        eprintln!("ns: the stale lease was not cleared: {e}");
    }
}

/// The host folder, its workspace, and the state folder `--project` names.
pub struct Resolved {
    pub host: PathBuf,
    pub workspace: PathBuf,
}

/// Resolve `--project`: the host folder, and the workspace it links to or itself.
///
/// # Errors
/// The folder is not there, or its choice of a records folder cannot be followed.
pub fn resolve(project: &Path) -> Result<Resolved, WorkspaceError> {
    let host = crate::system::fs::resolved(project)
        .map_err(|_| WorkspaceError::Project(project.into()))?;
    let workspace = workspace_root(&host)?;
    Ok(Resolved { host, workspace })
}
