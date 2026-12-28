//! `ns stop-shift`, `ns reset-shift` and `ns purge-workspace`: the owner's stop-work order, the
//! reset that drops a shift's runtime, and the purge that deletes a project's Nightshift state.

use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::watchman::WAIT_LOOK;
use nightshift_domain::agent_line;
use nightshift_domain::leaving::Why;
use nightshift_domain::punch;
use nightshift_domain::shift_history::PauseWhy;
use nightshift_infra::control::{self, Left, Resolved};
use nightshift_infra::process::{self, pid_alive, recorded, Alive};
use nightshift_infra::purge::{self, Found, Purge, Refused};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::{no_records, records_folder, records_name};
use nightshift_infra::{
    gate_usage, lock, provision, punch_file, resources, shift_history, shift_log, shift_records,
    turn, usage,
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

/// The shift a stop-work order is for, or why there is none it could reach.
fn stoppable(project: &Path, run: Option<String>) -> Result<(Resolved, Site), String> {
    let r = control::resolve(project).map_err(|e| e.to_string())?;
    let ns = records_folder(&r.workspace);
    if !ns.is_dir() {
        return Err(no_records(&r.workspace));
    }
    if fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(format!(
            "{} path is not a usable directory",
            records_name(&r.workspace)
        ));
    }
    let site = Site::choose(&r.workspace, run)?;
    Ok((r, site))
}

/// The stop-work order. Returns the exit status: 0 stopped, 1 refused, 2 a watchman or agent could
/// not be verified (the order is still written).
fn stop(project: &Path, reason: &str, run: Option<String>) -> (u8, Option<(Resolved, Site)>) {
    let (r, site) = match stoppable(project, run) {
        Ok(found) => found,
        Err(why) => return (fail("stop-shift", &why, 1), None),
    };
    let mut rc = 0;
    let at = nightshift_infra::clock::epoch_now();
    let first = match control::write_stop(&site, reason) {
        Ok(first) => first,
        Err(e) => {
            let why = format!("the stop-work order was not written, so the shift goes on: {e}");
            return (fail("stop-shift", &why, 1), None);
        }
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
        .map_or(0, |p| punch::count_boxes(&punch_file::shown(&p), ' '));
    println!("stopped {}", records_folder(&r.workspace).display());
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

/// End a shift under a stop-work order that nobody is left to clock out of. `false` when it stays
/// armed.
pub fn end_unattended(site: &Site) -> bool {
    let ended = nightshift_infra::shift_end::end_stopped(site);
    if let Some(run) = site.selected_shift().filter(|_| ended) {
        super::clean::after(site.workspace(), &run, super::clean::After::Completion);
    }
    ended
}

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
    let unattended = control::resolve(Path::new(&project))
        .ok()
        .and_then(|r| Site::choose(&r.workspace, value(&pairs, "--shift")).ok())
        .is_some_and(|site| turn::unattended(&site));
    let (rc, done) = stop(Path::new(&project), &reason, value(&pairs, "--shift"));
    done.map_or(rc, |(_, site)| carried_out(&site, &reason, unattended, rc))
}

/// What follows a stop-work order that is written: the clock-out where nobody is left to do it, and the
/// end of the agent the order names. `rc` is how the order went so far; the answer is how it all went.
fn carried_out(site: &Site, reason: &str, unattended: bool, mut rc: u8) -> u8 {
    if unattended && site.parent_shift().is_none() && site.is_live() {
        if end_unattended(site) {
            println!("clocked out no conversation was at work on it");
        } else {
            rc = fail("stop-shift", "the shift could not be ended, so it stays armed until a conversation of the project ends its turn", 2);
        }
    }
    if shift_history::paused(site) {
        println!("paused its folder stays whole; Start resumes it there");
    }
    if (rc == 0 || rc == 2) && !stop_named_agent(site, reason) {
        rc = 2;
    }
    rc
}

/// Refuses while an install that was begun for the site's shift is not settled: its record tells how
/// to undo it.
fn settled(site: &Site) -> Result<(), u8> {
    if provision::is_open(site) {
        return Err(fail("reset-shift", "refuse while provision-transaction.json is open; run provision recover or rollback first", 1));
    }
    Ok(())
}

/// Stop, then drop the runtime markers, the deadline, a leftover stop order and tonight's policy.
fn reset(project: &Path, run: Option<String>) -> (u8, Option<Site>) {
    let r = match control::resolve(project) {
        Ok(r) => r,
        Err(e) => return (fail("reset-shift", &e.to_string(), 1), None),
    };
    if let Ok(site) = Site::open(&r.workspace, run.clone()) {
        if let Err(code) = settled(&site) {
            return (code, None);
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
    match confirmed(Path::new(&project), &confirm) {
        Ok(purge) => purge_records(Path::new(&project), purge),
        Err(why) => fail("purge-workspace", &why, 1),
    }
}

/// The records of the project in the folder `project`, when `confirm` is exactly their path and they
/// are safe to delete.
fn confirmed(project: &Path, confirm: &str) -> Result<Purge, String> {
    let found = Found::of(project, &[]).map_err(|e| e.to_string())?;
    found.confirmed(confirm).map_err(|why| match why {
        Refused::Another(records) => {
            format!("--confirm-path must be exactly {}", records.display())
        }
        why => why.to_string(),
    })
}

/// Resets the shifts, deletes the records and the links to them, and says what was purged.
fn purge_records(project: &Path, purge: Purge) -> u8 {
    let (records, name) = (
        purge.found().records().to_path_buf(),
        purge.found().name().to_owned(),
    );
    let rc = if purge.found().is_there() {
        reset_every(project, purge.found().workspace())
    } else {
        0
    };
    if rc != 0 && rc != 2 {
        return rc;
    }
    let Ok(done) = purge.delete() else {
        return fail("purge-workspace", &format!("{name} path is a symlink"), 1);
    };
    let not_removed = |one: &purge::Left| {
        eprintln!(
            "purge-workspace: could not remove {}: {}",
            one.path.display(),
            one.why
        );
    };
    if !done.left.is_empty() {
        done.left.iter().for_each(not_removed);
        let why = format!(
            "{} is not purged; run this again once what is left can be removed",
            records.display()
        );
        return fail("purge-workspace", &why, 1);
    }
    println!(
        "purged {}\nplugin install was not touched",
        records.display()
    );
    done.links.iter().for_each(not_removed);
    for kept in &done.kept {
        println!("{kept}");
    }
    match done.listed {
        Some(why) => fail("purge-workspace", &why, 1),
        None => rc,
    }
}

/// Resets every shift of `workspace`, the workspace of `project`. The exit status is the first one that stops a purge,
/// else 0, or 2 when something could not be verified.
fn reset_every(project: &Path, workspace: &Path) -> u8 {
    let Ok(site) = Site::open(workspace, None) else {
        // It says what is wrong with them.
        return reset(project, None).0;
    };
    let every = site.each_shift();
    if let Some(code) = every.iter().find_map(|shift| settled(shift).err()) {
        return code;
    }
    let mut rc = 0;
    for shift in &every {
        let (code, _) = reset(project, shift.selected_shift());
        if code != 0 && code != 2 {
            return code;
        }
        rc = rc.max(code);
    }
    rc
}
