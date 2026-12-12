//! `ns stop-shift`, `ns reset-shift` and `ns purge-workspace`: the owner's stop-work order, the
//! reset that drops a shift's runtime, and the purge that deletes a project's Nightshift state.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nightshift_domain::punch;
use nightshift_infra::control::{self, Resolved};
use nightshift_infra::process::{pid_alive, recorded, Alive};
use nightshift_infra::site::Site;
use nightshift_infra::{gate_usage, lock, shift_log, shift_records, usage};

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

fn log(site: &Site, line: &str) {
    if let Err(e) = shift_log::append(site, line) {
        eprintln!("ns: the shift log was not written: {e}");
    }
}

fn choose(ws: &Path, named: Option<String>) -> Result<Site, String> {
    let site = Site::open(ws, None).map_err(|e| e.to_string())?;
    if !site.keeps_runs() {
        return Ok(site);
    }
    let name = named.filter(|n| !n.is_empty()).or_else(|| {
        std::env::var("NIGHTSHIFT_RUN")
            .ok()
            .filter(|n| !n.is_empty())
    });
    let runs = nightshift_domain::layout::runs(site.state());
    let list = runs.join(" ");
    match name {
        Some(n) => {
            let ok = nightshift_domain::layout::run_name_ok(&n)
                && nightshift_domain::layout::run_dir(site.state(), &n)
                    .is_some_and(|r| site.state().root().join(r).is_dir());
            if ok {
                Ok(site.for_run(&n))
            } else {
                Err(format!(
                    "no run named {n}; runs: {}",
                    if list.is_empty() { "none" } else { &list }
                ))
            }
        }
        None if runs.len() == 1 => Ok(site.for_run(&runs[0])),
        None if runs.is_empty() => Err("no runs yet; start a plan with ns start-run".into()),
        None => Err(format!(
            "several runs and none named; name one with --run: {list}"
        )),
    }
}

/// The stop-work order. Returns the exit status: 0 stopped, 1 refused, 2 a watchman or helper could
/// not be verified (the order is still written).
fn stop(project: &Path, reason: &str, run: Option<String>) -> (u8, Option<(Resolved, Site)>) {
    let Ok(r) = control::resolve(project) else {
        return (1, None);
    };
    let ns = r.workspace.join(".nightshift");
    if !ns.is_dir() {
        return (
            fail(
                "stop-shift",
                &format!("no .nightshift/ at {}", r.workspace.display()),
                1,
            ),
            None,
        );
    }
    if fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink()) {
        return (
            fail(
                "stop-shift",
                ".nightshift path is not a usable directory",
                1,
            ),
            None,
        );
    }
    let site = match choose(&r.workspace, run) {
        Ok(s) => s,
        Err(why) => return (fail("stop-shift", &why, 1), None),
    };
    let mut rc = 0;
    let at = nightshift_infra::clock::epoch_now();
    if control::write_stop(&site, reason).is_err() {
        return (1, None);
    }
    if let Err(e) = usage::pause(&site, "owner stop-work", Some(at)) {
        eprintln!("ns: the pause was not recorded: {e}");
    }
    settle_accounting(&site, at);
    if let Some(session) = site.path("session") {
        if let Err(e) = control::drop_path(&session) {
            eprintln!("ns: could not remove {}: {e}", session.display());
        }
    }
    let watch = match control::stop_watchman(&site) {
        Ok(w) if w.is_empty() => "absent".to_owned(),
        Ok(w) => w,
        Err(w) => {
            rc = 2;
            w
        }
    };
    if let Err(e) = shift_records::record_reason(&site, "owner-stop", "") {
        eprintln!("ns: the stand-down reason was not recorded: {e}");
    }
    log(&site, reason);
    let helpers = site.selected_run().map_or(Ok(String::new()), |run| {
        control::stop_run_helpers(&site, &run, "stopped with its shift")
    });
    let helpers = helpers.unwrap_or_else(|lines| {
        rc = 2;
        lines
    });
    let open = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .map_or(0, |t| punch::count_boxes(&t, ' '));
    println!("stopped {}", ns.display());
    if site.keeps_runs() {
        println!("run {}", site.selected_run().unwrap_or_default());
    }
    println!("workspace {}", r.workspace.display());
    if r.host != r.workspace {
        println!("host {}", r.host.display());
    }
    println!("watchman {watch}\nopen-items {open}");
    print!("{helpers}");
    println!("deadline preserved");
    (rc, Some((r, site)))
}

/// Close the item being worked: read back what no hook recorded, then the open span.
fn settle_accounting(site: &Site, at: i64) {
    let Some(dir) = usage::dir(site) else { return };
    if fs::metadata(dir.join("marks.tsv")).map_or(true, |m| m.len() == 0) {
        return;
    }
    let Some(held) = site
        .path("lock")
        .and_then(|l| lock::PidLock::acquire(&l, 10))
    else {
        log(site, "stopped by owner with the item accounting lock busy");
        return;
    };
    if gate_usage::rebuild_unhooked(site).is_err() {
        log(
            site,
            "usage: items worked without hooks could not be read back from the session transcript",
        );
    }
    if usage::active(site).is_some()
        && (gate_usage::sync(site, &[]).is_err() || gate_usage::flush(site, Some(at)).is_err())
    {
        log(site, "stopped by owner with item accounting still pending");
    }
    drop(held);
}

fn exited(pid: &str) -> bool {
    match pid_alive(pid) {
        Alive::No | Alive::Invalid => true,
        Alive::Yes => {
            let stat = std::process::Command::new("ps")
                .args(["-o", "stat=", "-p", pid])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                .unwrap_or_default();
            stat.is_empty() || stat.starts_with('Z')
        }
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
        (0..20).any(|_| {
            exited(pid) || {
                std::thread::sleep(Duration::from_millis(100));
                false
            }
        })
    };
    if settle() {
        return true;
    }
    let group = std::process::Command::new("ps")
        .args(["-o", "pgid=", "-p", pid])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let target = if group == pid {
        format!("-{pid}")
    } else {
        pid.to_owned()
    };
    let kill = |t: &str| {
        std::process::Command::new("kill")
            .args(["-KILL", "--", t])
            .status()
            .is_ok_and(|s| s.success())
    };
    if !(kill(&target) || (target.starts_with('-') && kill(pid))) {
        eprintln!("ns: worker {pid} could not be signalled");
    }
    settle()
}

/// When the stopped run is a helper, end its recorded worker and wait until it is gone.
fn stop_named_helper(site: &Site, reason: &str) -> bool {
    let Some(run) = site.selected_run() else {
        return true;
    };
    if !site.keeps_runs() || site.layout().helper_field(&run, "parent").is_none() {
        return true;
    }
    let pid = nightshift_infra::lease::load(site)
        .filter(|l| !l.pid.is_empty() && recorded(&l.pid, &l.start) == Alive::Yes)
        .map(|l| l.pid)
        .unwrap_or_default();
    let Ok(state) = control::helper_stop(site, &run, reason) else {
        return false;
    };
    if (state == "stopped" || state == "absent") && control::helper_close(site, &run).is_err() {
        return false;
    }
    if state != "stopped" {
        println!("already done: helper {run} was already stopped");
        return true;
    }
    wait_worker(&pid)
}

const STOP_USAGE: &str = include_str!("../../usage/stop-shift.txt");
const RESET_USAGE: &str = include_str!("../../usage/reset-shift.txt");
const PURGE_USAGE: &str = include_str!("../../usage/purge-workspace.txt");

pub fn run_stop(argv: &[String]) -> u8 {
    let pairs = match args(
        "stop-shift",
        argv,
        &["--project", "--run", "--reason"],
        STOP_USAGE,
    ) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let Some(project) = value(&pairs, "--project").filter(|p| !p.is_empty()) else {
        return fail("stop-shift", "--project is required", 1);
    };
    let reason = value(&pairs, "--reason").unwrap_or_else(|| "stopped by owner".to_owned());
    let (mut rc, done) = stop(Path::new(&project), &reason, value(&pairs, "--run"));
    if let Some((_, site)) = done {
        if (rc == 0 || rc == 2) && !stop_named_helper(&site, &reason) {
            rc = 2;
        }
    }
    rc
}

/// Stop, then drop the runtime markers, the deadline, a leftover stop order and tonight's policy.
fn reset(project: &Path) -> (u8, Option<Site>) {
    let r = match control::resolve(project) {
        Ok(r) => r,
        Err(code) => return (code, None),
    };
    if let Ok(site) = Site::open(&r.workspace, None) {
        if site
            .path("provision-transaction")
            .is_some_and(|t| t.exists())
        {
            return (fail("reset-shift", "refuse while provision-transaction.json is open; run provision recover or rollback first", 1), None);
        }
    }
    let (rc, done) = stop(project, "reset by owner", None);
    let Some((_, site)) = done.filter(|_| rc == 0 || rc == 2) else {
        return (rc, None);
    };
    control::drop_runtime_markers(&site);
    let helper = site
        .selected_run()
        .is_some_and(|run| site.layout().helper_field(&run, "parent").is_some());
    for key in ["stop", "deadline", "watch-reason", "shift-policy"] {
        if helper && site.table().reads_from_parent(key) {
            continue;
        }
        if let Some(p) = site.path(key) {
            if let Err(e) = control::drop_path(&p) {
                eprintln!("ns: could not remove {}: {e}", p.display());
            }
        }
    }
    log(
        &site,
        "reset by owner — runtime markers, deadline, and shift policy cleared",
    );
    println!("reset {}\ndeadline removed", site.state().root().display());
    (rc, Some(site))
}

pub fn run_reset(argv: &[String]) -> u8 {
    let pairs = match args("reset-shift", argv, &["--project"], RESET_USAGE) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let Some(project) = value(&pairs, "--project").filter(|p| !p.is_empty()) else {
        return fail("reset-shift", "--project is required", 1);
    };
    reset(Path::new(&project)).0
}

/// A canonical absolute path; the folder need not exist.
fn canon(path: &str) -> Option<PathBuf> {
    let raw = path.strip_suffix('/').unwrap_or(path);
    if !raw.starts_with('/') {
        return None;
    }
    if raw.is_empty() {
        return Some(PathBuf::from("/"));
    }
    let p = Path::new(raw);
    if p.is_dir() && !fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()) {
        return fs::canonicalize(p).ok();
    }
    let parent = fs::canonicalize(p.parent().unwrap_or(Path::new("/"))).ok()?;
    Some(parent.join(p.file_name()?))
}

fn broad(ws: &Path) -> bool {
    let w = ws.display().to_string();
    let w = w.trim_end_matches('/');
    if w.is_empty() {
        return true;
    }
    let home = std::env::var("HOME")
        .ok()
        .and_then(|h| fs::canonicalize(h).ok());
    [
        "/Users", "/home", "/etc", "/usr", "/bin", "/sbin", "/var", "/opt", "/private", "/System",
        "/tmp",
    ]
    .contains(&w)
        || home.is_some_and(|h| h == Path::new(w))
}

fn read_link(host: &Path) -> Option<PathBuf> {
    let link = host.join(".nightshift-link");
    let text = fs::read_to_string(&link).ok()?;
    let lines: Vec<&str> = text.split_terminator('\n').collect();
    if lines.len() != 1
        || !lines[0].starts_with('/')
        || fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink())
    {
        return None;
    }
    fs::canonicalize(lines[0]).ok().or_else(|| canon(lines[0]))
}

pub fn run_purge(argv: &[String]) -> u8 {
    let pairs = match args(
        "purge-workspace",
        argv,
        &["--project", "--confirm-path"],
        PURGE_USAGE,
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
                    "refusing without --confirm-path {}/.nightshift",
                    r.workspace.display()
                ),
                1,
            ),
            Err(_) => fail("purge-workspace", "--confirm-path is required", 1),
        };
    };
    let Ok(host) = fs::canonicalize(&project) else {
        return 1;
    };
    let link = host.join(".nightshift-link");
    let workspace = if link.exists() || fs::symlink_metadata(&link).is_ok() {
        let Some(w) = read_link(&host) else { return 1 };
        w
    } else {
        host.clone()
    };
    let ns = workspace.join(".nightshift");
    let (Some(ns_canon), Some(confirm)) = (canon(&ns.display().to_string()), canon(&confirm))
    else {
        return 1;
    };
    if confirm != ns_canon {
        return fail(
            "purge-workspace",
            &format!("--confirm-path must be exactly {}", ns_canon.display()),
            1,
        );
    }
    let allowed = !broad(&workspace)
        && !fs::symlink_metadata(&ns_canon).is_ok_and(|m| m.file_type().is_symlink())
        && (!ns_canon.is_dir() || fs::canonicalize(&ns_canon).is_ok_and(|r| r == ns_canon));
    if !allowed {
        return fail(
            "purge-workspace",
            &format!("refusing to delete {}", ns_canon.display()),
            1,
        );
    }
    let mut rc = 0;
    if ns.is_dir() && !fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink()) {
        let (code, _) = reset(&host);
        if code != 0 && code != 2 {
            return code;
        }
        rc = code;
    }
    if fs::symlink_metadata(&ns_canon).is_ok_and(|m| m.file_type().is_symlink()) {
        return fail("purge-workspace", ".nightshift path is a symlink", 1);
    }
    if ns_canon.exists() && fs::remove_dir_all(&ns_canon).is_err() {
        return 1;
    }
    if link.is_file() || fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink()) {
        if let Err(e) = fs::remove_file(&link) {
            eprintln!("purge-workspace: could not remove {}: {e}", link.display());
        }
    }
    println!(
        "purged {}\nplugin install was not touched",
        ns_canon.display()
    );
    rc
}
