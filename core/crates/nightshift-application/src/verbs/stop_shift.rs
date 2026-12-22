//! `ns stop-shift`, `ns reset-shift` and `ns purge-workspace`: the owner's stop-work order, the
//! reset that drops a shift's runtime, and the purge that deletes a project's Nightshift state.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::is_link;
use crate::watchman::WAIT_LOOK;
use nightshift_domain::agent_line;
use nightshift_domain::layout::STATE_FOLDER;
use nightshift_domain::leaving::Why;
use nightshift_domain::punch;
use nightshift_domain::shift_history::PauseWhy;
use nightshift_infra::control::{self, Left, Resolved};
use nightshift_infra::process::{self, pid_alive, recorded, Alive};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::{
    folders, link_target, no_records, records_folder, records_name, Folders, WorkspaceError,
    LINK_FILE,
};
use nightshift_infra::{
    gate_usage, git, lock, projects, resources, shift_history, shift_log, shift_records, shifts,
    usage,
};

fn fail(verb: &str, message: &str, code: u8) -> u8 {
    eprintln!("{verb}: {message}");
    code
}

/// `--flag value` arguments; the help text and unknown arguments end the call.
fn args(
    verb: &str,
    args: &[String],
    flags: &[&str],
    usage_text: &str,
) -> Result<Vec<(String, String)>, u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if flags.contains(&a) {
            let Some(v) = args.get(i + 1) else {
                return Err(fail(verb, &format!("{a} needs a value"), 1));
            };
            out.push((a.to_owned(), v.clone()));
            i += 2;
        } else if a == "-h" || a == "--help" {
            print!("{usage_text}");
            return Err(1);
        } else {
            return Err(fail(verb, &format!("unknown argument: {a}"), 1));
        }
    }
    Ok(out)
}

fn value(pairs: &[(String, String)], flag: &str) -> Option<String> {
    pairs
        .iter()
        .rev()
        .find(|(f, _)| f == flag)
        .map(|(_, v)| v.clone())
}

/// The shift log's line that the agent `name` was stopped for `reason`.
fn stopped_line(name: &str, reason: &str) -> String {
    if reason.starts_with("stopped") {
        agent_line::line(name, reason)
    } else {
        agent_line::line(name, &format!("stopped: {reason}"))
    }
}

/// Put the shift's pause on record, settle its accounting, and let go of its session.
fn leave_work(site: &Site, reason: &str, at: i64) {
    // A shift that has ended or is paused already left its work earlier, not now.
    let over = site
        .path("ended")
        .is_some_and(|e| nightshift_infra::state_dir::is_plain_file(&e));
    if !over {
        if let Err(e) = shift_history::pause(site, PauseWhy::Owner, reason, at) {
            eprintln!("ns: the pause was not recorded: {e}");
        }
    }
    settle_accounting(site, at);
    if let Some(session) = site.path("session") {
        if let Err(e) = nightshift_infra::write::drop_path(&session) {
            eprintln!("ns: could not remove {}: {e}", session.display());
        }
    }
}

/// The stop-work order. Returns the exit status: 0 stopped, 1 refused, 2 a watchman or agent could
/// not be verified (the order is still written).
fn stop(project: &Path, reason: &str, run: Option<String>) -> (u8, Option<(Resolved, Site)>) {
    let r = match control::resolve(project) {
        Ok(r) => r,
        Err(e) => return (fail("stop-shift", &e.to_string(), 1), None),
    };
    let ns = records_folder(&r.workspace);
    if !ns.is_dir() {
        return (fail("stop-shift", &no_records(&r.workspace), 1), None);
    }
    if fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink()) {
        return (
            fail(
                "stop-shift",
                &format!(
                    "{} path is not a usable directory",
                    records_name(&r.workspace)
                ),
                1,
            ),
            None,
        );
    }
    let site = match Site::choose(&r.workspace, run) {
        Ok(s) => s,
        Err(why) => return (fail("stop-shift", &why, 1), None),
    };
    // An order written here would not reach the clone that works it.
    if let Some(shift) = site.selected_shift().filter(|s| shifts::from_another_clone(&site, s)) {
        let why = format!("{}; stop it there", shifts::started_elsewhere(&shift));
        return (fail("stop-shift", &why, 1), None);
    }
    let mut rc = 0;
    let at = nightshift_infra::clock::epoch_now();
    let Ok(first) = control::write_stop(&site, reason) else {
        return (1, None);
    };
    leave_work(&site, reason, at);
    let watch = match control::stop_watchman(&site) {
        Ok(w) if w.is_empty() => "absent".to_owned(),
        Ok(w) => w,
        // It looks for the order itself while it waits for its next wake.
        Err(Left::Unseen(why)) => {
            format!("left to the stop-work order, which it obeys within {WAIT_LOOK} seconds: {why}")
        }
        Err(Left::Unverified) => {
            rc = 2;
            "unverified".to_owned()
        }
    };
    if let Err(e) = shift_records::record_reason(&site, "owner-stop", "") {
        eprintln!("ns: the stand-down reason was not recorded: {e}");
    }
    let agent = site
        .parent_shift()
        .and_then(|_| site.selected_shift())
        .filter(|name| !name.is_empty());
    // The same order given again, from a second window say, is one stop.
    if first {
        match &agent {
            Some(name) => shift_log::note(&site, &stopped_line(name, reason)),
            None => shift_log::note(&site, reason),
        }
    }
    let agents = site.selected_shift().map_or(Ok(String::new()), |run| {
        control::stop_agents(&site, &run, "stopped with its shift")
    });
    let agents = agents.unwrap_or_else(|lines| {
        rc = 2;
        lines
    });
    if let Some(run) = site.selected_shift() {
        if let Err(why) = resources::release_all(&site, &run) {
            eprintln!("stop-shift: {why}");
            rc = 2;
        }
    }
    let open = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .map_or(0, |t| punch::count_boxes(&t, ' '));
    println!("stopped {}", ns.display());
    if let Some(name) = agent {
        println!("agent {name}: {}", agent_line::words(&name));
    } else if site.keeps_shifts() {
        println!("shift {}", site.selected_shift().unwrap_or_default());
    }
    println!("workspace {}", r.workspace.display());
    if r.host != r.workspace {
        println!("host {}", r.host.display());
    }
    println!("watchman {watch}\nopen-items {open}");
    print!("{agents}");
    println!("deadline preserved");
    (rc, Some((r, site)))
}

/// Close the item being worked: read back what no hook recorded, then the open span.
fn settle_accounting(site: &Site, at: i64) {
    let Some(dir) = usage::dir(site) else { return };
    if fs::metadata(dir.join(nightshift_domain::layout::MARKS_FILE)).map_or(true, |m| m.len() == 0)
    {
        return;
    }
    let Some(held) = site
        .path("lock")
        .and_then(|l| lock::PidLock::acquire(&l, 10))
    else {
        shift_log::note(site, "stopped by owner with the item accounting lock busy");
        return;
    };
    if gate_usage::rebuild_unhooked(site).is_err() {
        shift_log::note(
            site,
            "usage: items worked without hooks could not be read back from the session transcript",
        );
    }
    if usage::active(site).is_some()
        && (gate_usage::sync(site, &[]).is_err() || gate_usage::flush(site, Some(at)).is_err())
    {
        shift_log::note(site, "stopped by owner with item accounting still pending");
    }
    drop(held);
}

fn exited(pid: &str) -> bool {
    match pid_alive(pid) {
        Alive::No | Alive::Invalid => true,
        Alive::Yes => process::finished(pid),
        Alive::Unknown => false,
    }
}

/// Wait until a recorded worker has exited, killing one that ignores the stop after a short grace.
fn wait_worker(pid: &str) -> bool {
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) || pid == "0" || pid == "1" {
        return true;
    }
    if exited(pid) {
        println!("already done: worker {pid} was already gone");
        return true;
    }
    let settle = || {
        // Long enough for an agent to finish renewing its sign-in.
        (0..50).any(|_| {
            exited(pid) || {
                std::thread::sleep(Duration::from_millis(100));
                false
            }
        })
    };
    if settle() {
        return true;
    }
    let ended = pid
        .parse()
        .is_ok_and(|n| process::end_group(n, process::Signal::Kill));
    if !ended {
        eprintln!("ns: worker {pid} could not be signalled");
    }
    settle()
}

/// When what is stopped is an agent, end its recorded worker and wait until it is gone.
fn stop_named_agent(site: &Site, reason: &str) -> bool {
    let Some(run) = site.selected_shift() else {
        return true;
    };
    if !site.keeps_shifts() || site.layout().agent_field(&run, "parent").is_none() {
        return true;
    }
    let pid = nightshift_infra::lease::load(site)
        .filter(|l| !l.pid.is_empty() && recorded(&l.pid, &l.start) == Alive::Yes)
        .map_or_default(|l| l.pid);
    let Ok(state) = control::agent_stop(site, &run, reason) else {
        return false;
    };
    if (state == "stopped" || state == "absent") && control::agent_close(site, &run).is_err() {
        return false;
    }
    if state != "stopped" {
        println!(
            "already done: {} was already stopped",
            agent_line::words(&run)
        );
        return true;
    }
    wait_worker(&pid)
}

/// Says why an agent still at work is taken off its item, before it is stopped: the coordinator gives
/// up on one that is stuck, and the person takes any other off. A coordinator that ends an agent
/// whose work is done gives no reason, and none is told.
fn taken_off(site: &Site, reason: &str) {
    let Some(run) = site.selected_shift() else {
        return;
    };
    let Some(parent) = site.layout().agent_field(&run, "parent") else {
        return;
    };
    if !nightshift_infra::agents::running(site, &run) {
        return;
    }
    let (word, rest) = reason.split_once(':').unwrap_or((reason, ""));
    let said = Some(rest.trim().to_owned()).filter(|r| !r.is_empty());
    if word.trim().eq_ignore_ascii_case(Why::Stuck.words()) {
        nightshift_infra::agents::left(site, Why::Stuck, said);
    } else if std::env::var("NIGHTSHIFT_SHIFT").is_ok_and(|mine| mine == parent) {
        // The coordinator's own command.
    } else {
        nightshift_infra::agents::left(site, Why::TakenOff, None);
    }
}

const STOP_USAGE: &str = include_str!("../../usage/stop-shift.txt");
const RESET_USAGE: &str = include_str!("../../usage/reset-shift.txt");
const PURGE_USAGE: &str = include_str!("../../usage/purge-workspace.txt");

pub fn run_stop(argv: &[String]) -> u8 {
    let pairs = match args(
        "stop-shift",
        argv,
        &["--project", "--shift", "--reason"],
        STOP_USAGE,
    ) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let Some(project) = value(&pairs, "--project").filter(|p| !p.is_empty()) else {
        return fail("stop-shift", "--project is required", 1);
    };
    let reason = value(&pairs, "--reason").unwrap_or_else(|| control::STOPPED_BY_OWNER.to_owned());
    if let Ok(r) = control::resolve(Path::new(&project)) {
        if let Ok(site) = Site::choose(&r.workspace, value(&pairs, "--shift")) {
            taken_off(&site, &reason);
        }
    }
    let (mut rc, done) = stop(Path::new(&project), &reason, value(&pairs, "--shift"));
    if let Some((_, site)) = done {
        if shift_history::paused(&site) {
            println!("paused its folder stays whole; Start resumes it there");
        }
        if (rc == 0 || rc == 2) && !stop_named_agent(&site, &reason) {
            rc = 2;
        }
    }
    rc
}

/// Stop, then drop the runtime markers, the deadline, a leftover stop order and tonight's policy.
fn reset(project: &Path, run: Option<String>) -> (u8, Option<Site>) {
    let r = match control::resolve(project) {
        Ok(r) => r,
        Err(e) => return (fail("reset-shift", &e.to_string(), 1), None),
    };
    if let Ok(site) = Site::open(&r.workspace, None) {
        if site
            .path("provision-transaction")
            .is_some_and(|t| t.exists())
        {
            return (fail("reset-shift", "refuse while provision-transaction.json is open; run provision recover or rollback first", 1), None);
        }
    }
    let (rc, done) = stop(project, "reset by owner", run);
    let Some((_, site)) = done.filter(|_| rc == 0 || rc == 2) else {
        return (rc, None);
    };
    control::drop_runtime_markers(&site);
    let agent = site.parent_shift().is_some();
    for key in ["stop", "deadline", "watch-reason", "shift-policy"] {
        if agent && site.table().reads_from_parent(key) {
            continue;
        }
        if let Some(p) = site.path(key) {
            if let Err(e) = nightshift_infra::write::drop_path(&p) {
                eprintln!("ns: could not remove {}: {e}", p.display());
            }
        }
    }
    shift_log::note(
        &site,
        "reset by owner — runtime markers, deadline, and shift policy cleared",
    );
    println!("reset {}\ndeadline removed", site.state().root().display());
    (rc, Some(site))
}

pub fn run_reset(argv: &[String]) -> u8 {
    let pairs = match args("reset-shift", argv, &["--project", "--shift"], RESET_USAGE) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let Some(project) = value(&pairs, "--project").filter(|p| !p.is_empty()) else {
        return fail("reset-shift", "--project is required", 1);
    };
    reset(Path::new(&project), value(&pairs, "--shift")).0
}

/// A canonical absolute path; the folder need not exist.
fn canon(path: &str) -> Option<PathBuf> {
    let raw = path.strip_suffix('/').unwrap_or(path);
    if !nightshift_domain::path_text::is_absolute(raw) {
        return None;
    }
    if raw.is_empty() {
        return Some(PathBuf::from("/"));
    }
    let p = Path::new(raw);
    if p.is_dir() && !fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()) {
        return nightshift_infra::paths::resolved(p).ok();
    }
    let parent = nightshift_infra::paths::resolved(p.parent().unwrap_or(Path::new("/"))).ok()?;
    Some(parent.join(p.file_name()?))
}

fn broad(ws: &Path) -> bool {
    let w = ws.display().to_string();
    let w = w.trim_end_matches('/');
    if w.is_empty() {
        return true;
    }
    let home =
        nightshift_infra::paths::home().and_then(|h| nightshift_infra::paths::resolved(h).ok());
    [
        "/Users", "/home", "/etc", "/usr", "/bin", "/sbin", "/var", "/opt", "/private", "/System",
        "/tmp",
    ]
    .contains(&w)
        || home.is_some_and(|h| h == Path::new(w))
        || windows_broad(ws)
}

/// A drive's root, or a folder Windows itself owns: its system, program, shared-data, temporary
/// and users folders.
fn windows_broad(ws: &Path) -> bool {
    if !cfg!(windows) {
        return false;
    }
    if ws.parent().is_none() {
        return true;
    }
    let own = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "TEMP",
        "PUBLIC",
    ]
    .into_iter()
    .filter_map(std::env::var_os)
    .map(PathBuf::from)
    .chain(nightshift_infra::paths::home().and_then(|h| h.parent().map(Path::to_path_buf)));
    let same = |p: &Path| nightshift_infra::paths::resolved(p).is_ok_and(|c| c == ws) || p == ws;
    own.into_iter().any(|p| same(&p))
}

/// The two folders of `host`, whose records can be gone already.
///
/// # Errors
/// Its link names no path, or one the person has not accepted.
fn purged_folders(host: &Path) -> Result<Folders, String> {
    match folders(host) {
        Err(WorkspaceError::Gone { records, .. }) => Ok(Folders {
            workspace: host.to_path_buf(),
            records,
        }),
        // A link to a workspace that was purged already is left over, and goes too.
        Err(e @ WorkspaceError::Link(_)) => {
            let workspace = link_target(host).ok_or_else(|| e.to_string())?;
            let records = records_folder(&workspace);
            Ok(Folders { workspace, records })
        }
        found => found.map_err(|e| e.to_string()),
    }
}

pub fn run_purge(argv: &[String]) -> u8 {
    let pairs = match args(
        "purge-workspace",
        argv,
        &["--project", "--confirm-path"],
        &super::help(PURGE_USAGE),
    ) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let Some(project) = value(&pairs, "--project").filter(|p| !p.is_empty()) else {
        return fail("purge-workspace", "--project is required", 1);
    };
    let Some(confirm) = value(&pairs, "--confirm-path").filter(|c| !c.is_empty()) else {
        return match control::resolve(Path::new(&project)) {
            Ok(r) => fail(
                "purge-workspace",
                &format!(
                    "refusing without --confirm-path {}",
                    super::records_in(
                        &r.workspace.display().to_string(),
                        &records_name(&r.workspace)
                    )
                ),
                1,
            ),
            Err(e) => fail("purge-workspace", &e.to_string(), 1),
        };
    };
    match Purge::confirmed(&project, &confirm) {
        Ok(purge) => purge.run(),
        Err(code) => code,
    }
}

/// A workspace's records the owner confirmed for deletion.
struct Purge {
    /// The project folder, and the links that lead from it to the records.
    host: PathBuf,
    links: Vec<PathBuf>,
    /// The workspace the records belong to.
    workspace: PathBuf,
    /// The workspace's records folder, as named and resolved, and as a message names it.
    ns: PathBuf,
    ns_canon: PathBuf,
    records: String,
}

impl Purge {
    /// The records `project` names, when `confirm` is exactly their path and they are safe to
    /// delete: not a broad folder, not one that holds the workspace, not reached through a link.
    fn confirmed(project: &str, confirm: &str) -> Result<Self, u8> {
        let Ok(host) = nightshift_infra::paths::resolved(project) else {
            return Err(1);
        };
        let Folders {
            workspace,
            records: ns,
        } = purged_folders(&host).map_err(|e| fail("purge-workspace", &e, 1))?;
        // A folder on a disk that is not connected is compared as it is written.
        let written = |path: &str| canon(path).unwrap_or_else(|| PathBuf::from(path));
        let (ns_canon, confirm) = (written(&ns.display().to_string()), written(confirm));
        if confirm != ns_canon {
            return Err(fail(
                "purge-workspace",
                &format!("--confirm-path must be exactly {}", ns_canon.display()),
                1,
            ));
        }
        let allowed = !broad(&workspace)
            && !broad(&ns_canon)
            && !workspace.starts_with(&ns_canon)
            && !is_link(&ns_canon)
            && (!ns_canon.is_dir()
                || nightshift_infra::paths::resolved(&ns_canon).is_ok_and(|r| r == ns_canon));
        if !allowed {
            return Err(fail(
                "purge-workspace",
                &format!("refusing to delete {}", ns_canon.display()),
                1,
            ));
        }
        let records = records_name(&workspace);
        let mut links = vec![host.join(LINK_FILE)];
        // A workspace that keeps its records in another folder names it with a link of its own.
        if workspace != host && records != STATE_FOLDER {
            links.push(workspace.join(LINK_FILE));
        }
        Ok(Self {
            host,
            links,
            workspace,
            ns,
            ns_canon,
            records,
        })
    }

    /// Resets the shift, deletes the records and the links to them, and says what was purged.
    fn run(&self) -> u8 {
        let mut rc = 0;
        if self.ns.is_dir() && !is_link(&self.ns) {
            let (code, _) = reset(&self.host, None);
            if code != 0 && code != 2 {
                return code;
            }
            rc = code;
        }
        if is_link(&self.ns_canon) {
            return fail(
                "purge-workspace",
                &format!("{} path is a symlink", self.records),
                1,
            );
        }
        if self.ns_canon.exists() && fs::remove_dir_all(&self.ns_canon).is_err() {
            return 1;
        }
        println!(
            "purged {}\nplugin install was not touched",
            self.ns_canon.display()
        );
        for link in self.links.iter().filter(|l| l.is_file() || is_link(l)) {
            remove_link(link);
        }
        if let Err(e) = self.forget_folders() {
            return fail("purge-workspace", &e, 1);
        }
        rc
    }

    /// Takes the folders the person's project list names for these records out of it, and says which
    /// earlier ones stay on disk.
    fn forget_folders(&self) -> Result<(), String> {
        let earlier = projects::records_before(&self.workspace);
        projects::forget_records(&self.workspace)?;
        for folder in earlier.iter().filter(|f| **f != self.ns_canon) {
            println!(
                "kept {}, an earlier records folder of this project",
                folder.display()
            );
        }
        Ok(())
    }
}

/// Removes a link to purged records. One Git tracks belongs to the repository, and stays.
fn remove_link(link: &Path) {
    if git::tracks(link) {
        println!(
            "kept {}: Git tracks it, so it is the repository's to remove",
            link.display()
        );
    } else if let Err(e) = fs::remove_file(link) {
        eprintln!("purge-workspace: could not remove {}: {e}", link.display());
    }
}
