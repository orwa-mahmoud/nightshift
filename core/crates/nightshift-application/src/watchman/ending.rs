//! Ending a shift whose agent does not: Cursor's headless turn never meets the stop hook, and any
//! agent's hooks may be off or held back. The checks are the clock-out gate's own.

use crate::host::ownership::{self, Caller, Mode, Verdict};
use crate::project::site::Site;
use crate::receipt::evidence;
use crate::shift::closing;
use crate::shift::lease;
use crate::shift::list_history;
use crate::shift::punch_file;
use crate::shift::shift_end;
use crate::shift::shift_log;
use crate::system::fs::OnDisk as _;
use crate::system::lock::SHORT_WAIT;
use crate::system::process::{self, Alive};

/// The summary and detail of the ending `why`, after the deadline's own notes. A shift with no
/// open box and no blocking evidence missing that quitting time ends without its closing records
/// is done, as at the clock-out gate: the shift log names what is missing, and no stop-work order
/// is written.
fn ending_words(
    site: &Site,
    why: &str,
    how: &str,
    ticked: usize,
    total: usize,
) -> (String, String) {
    match why {
        "stop" => {
            let reason = site
                .path("stop")
                .and_then(|f| crate::system::fs::read_to_string(f).ok())
                .and_then(|t| t.lines().next().map(|l| l.trim().to_owned()))
                .filter(|r| !r.is_empty())
                .map_or_default(|r| format!(" ({r})"));
            (
                format!("shift ended{reason}: {ticked}/{total} done"),
                format!("stop-work order, session {how}"),
            )
        }
        "deadline" => {
            let detail = format!("deadline passed, session {how}");
            let otherwise_done = ticked == total && evidence::hold(site).is_none();
            let unrecorded = otherwise_done
                .then(|| closing::quitting_time_line(site))
                .flatten();
            if let Some(line) = unrecorded {
                shift_log::note(site, &line);
                return (format!("shift done: {ticked}/{total}"), detail);
            }
            if let Some(stop) = site.path("stop") {
                if let Err(e) = crate::system::fs::write(&stop, "deadline\n") {
                    eprintln!("nightshift: {} was not written: {e}", stop.display());
                }
            }
            shift_log::note(
                site,
                &format!("quitting time — shift ended, {ticked}/{total} done, items left open"),
            );
            (
                format!("quitting time: {ticked}/{total} done, items left open"),
                detail,
            )
        }
        _ => (
            format!("shift done: {ticked}/{total}"),
            format!("every box ticked, session {how}"),
        ),
    }
}

/// End a shift no agent clocks out, run by `who` of `host` under the site lock, after the checks the
/// clock-out gate makes. `false`, said in the shift log, when the shift could not be ended.
pub(super) fn end_shift(site: &Site, host: &str, who: &str, why: &str, how: &str) -> bool {
    let log = |line: &str| shift_log::note(site, &format!("{who}: {line}"));
    let caller = Caller {
        host: host.into(),
        nonce: crate::system::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default(),
        generation: crate::system::env::var("NIGHTSHIFT_LEASE_GENERATION").unwrap_or_default(),
        ..Caller::default()
    };
    if let Verdict::Refuse(m) = ownership::unbound(site, &caller, Mode::Gate, false) {
        log(&format!("clock-out refused: ownership — {m}"));
        return false;
    }
    if let Verdict::Refuse(m) = ownership::ownership(site, &caller, Mode::Gate) {
        log(&format!("clock-out refused: ownership — {m}"));
        return false;
    }
    let punch = site.path("punch-list");
    let open = punch
        .as_deref()
        .and_then(|p| punch_file::count(p, ' '))
        .unwrap_or(0);
    let ticked = punch
        .as_deref()
        .and_then(|p| punch_file::count(p, 'x'))
        .unwrap_or(0);
    let total = open + ticked;
    if why == "ticked" {
        // Whether the list moved only decides the shift-log line the note writes itself.
        if let Err(why) = list_history::note(site) {
            log(&format!("the punch list was not noted: {why}"));
        }
        match evidence::park_unreadable(site) {
            Ok(note) if !note.is_empty() => log(&note),
            Ok(_) => {}
            Err(e) => log(&e),
        }
        if let Some(hold) = evidence::hold(site) {
            log(&format!("clock-out refused: {hold}"));
            return false;
        }
        if let Some(hold) = closing::hold(site) {
            log(&format!("clock-out refused: {hold}"));
            return false;
        }
    }
    let Some(_held) = site.hold(SHORT_WAIT) else {
        log("clock-out refused: site lock stayed busy");
        return false;
    };
    crate::shift::deadline::settle(site);
    let passed = crate::shift::deadline::in_force(site)
        .is_some_and(|at| crate::system::clock::epoch_now() >= at);
    if why == "deadline" && !passed {
        return false;
    }
    let (summary, detail) = ending_words(site, why, how, ticked, total);
    log(&format!("clocking out — {detail}"));
    if !shift_end::end(site, &summary) {
        log("clock-out refused: the ended marker was not written");
        return false;
    }
    if let Some(run) = site.selected_shift() {
        crate::verbs::clean::after(
            site.workspace(),
            &run,
            crate::verbs::clean::After::Completion,
        );
    }
    true
}

pub(super) fn every_box_ticked(site: &Site) -> bool {
    let count = |mark| {
        site.path("punch-list")
            .and_then(|p| punch_file::count(&p, mark))
            .unwrap_or(0)
    };
    count('x') > 0 && count(' ') == 0
}

/// Ends the shift whose own background worker has just ended with every item ticked and no closing
/// record missing, when no hook of its agent did. Called by the worker's launcher, so nobody waits
/// for the watchman to find the session quiet. A shift that another process took over meanwhile is
/// left to it.
pub(crate) fn worker_ended(site: &Site, nonce: &str) {
    let Some(lease) = lease::load(site) else {
        return;
    };
    // The nonce names the worker's own lease even before its pid is on it, which a worker that
    // ends at once can beat.
    let ours = !nonce.is_empty() && lease.nonce == nonce;
    let launcher =
        process::parent(&crate::system::env::process_id().to_string()).unwrap_or_default();
    let mine =
        ours || lease.pid == launcher || process::recorded(&lease.pid, &lease.start) == Alive::No;
    let armed = site.path("armed").is_some_and(|a| a.is_there());
    if armed && mine && every_box_ticked(site) {
        end_shift(site, &lease.host, "worker", "ticked", "ended");
    }
}
