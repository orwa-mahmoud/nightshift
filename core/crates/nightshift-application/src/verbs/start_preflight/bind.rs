//! The bind phase: after the binding probe and before the watchman, one plugin copy must answer
//! the session, and a host whose recorded identity decides how a revival resumes checks it. A
//! refused bind takes back what this start armed.

use crate::host::hosts;
use crate::project::site::Site;
use crate::rules::verdicts::Verdicts;
use crate::shift::control;
use crate::shift::fence::{self, Occupant};
use crate::shift::lease;
use crate::shift::shift_log;
use crate::shift::shift_records;
use crate::system::fs::OnDisk as _;

use super::Opts;

/// How far back a copy's answer counts, in seconds.
const COPIES_WINDOW: i64 = 600;

fn log(site: &Site, line: &str) {
    if let Err(e) = shift_log::append(site, line) {
        eprintln!("start-preflight: the shift log was not written: {e}");
    }
}

fn remove(path: Option<std::path::PathBuf>) {
    let Some(path) = path else { return };
    if let Err(e) = crate::system::fs::remove_file(&path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("start-preflight: {} was not removed: {e}", path.display());
        }
    }
}

/// Take back the marker, the session the probe claimed and the lease, in this one process.
fn undo_start(site: &Site, o: &Opts, v: &mut Verdicts, topic: &str) {
    if o.dry_run {
        return;
    }
    remove(site.path("armed"));
    remove(site.path("session"));
    if control::lease_reset_stale(site).is_ok() {
        log(site, &format!("start: refused at bind ({topic}) - removed .shift-armed and .shift-session and reset the lease; nothing was armed"));
        v.ok("disarmed removed .shift-armed and .shift-session and reset the lease");
    } else {
        log(site, &format!("start: refused at bind ({topic}) - removed .shift-armed and .shift-session; the lease could not be reset"));
        v.refuse(&format!(
            "lease could not be reset after the refused start at {}",
            site.path("lease").unwrap_or_default().display()
        ));
        v.repair("run Nightshift reset to clear the lease, then run Start again");
    }
}

/// The host's own identity check; `false` when the host has none.
fn check_identity(host: &str, sid: &str, v: &mut Verdicts) -> bool {
    let Some(kind) = hosts::adapter(host).and_then(|adapter| adapter.identity_kind(sid)) else {
        return false;
    };
    match kind {
        "resumable" => v.ok(&format!("{host}-identity resumable")),
        "missing" => v.warn(&format!("{host}-identity missing - same-thread recovery is unavailable until an identity is recorded, so revival falls back to a fresh session whose handover is the punch list")),
        kind => {
            v.refuse(&format!(
                "{host}-identity {kind} - the watchman must not claim it resumed that thread"
            ));
            v.repair("stop before the watchman or item work; the bind phase has taken this start back and nothing is armed");
        }
    }
    true
}

/// Whether this process belongs to the worker the lease was issued to.
fn its_worker(site: &Site) -> bool {
    let nonce = crate::system::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default();
    !nonce.is_empty() && lease::load(site).is_some_and(|l| l.nonce == nonce)
}

/// Run the phase. Returns the exit status.
pub fn run(site: &Site, o: &Opts, v: &mut Verdicts) -> u8 {
    // Another Start launched a worker after this conversation's preflight: the shift is that
    // worker's, so nothing of it is taken back.
    let by = fence::occupant(site).filter(|by| matches!(by, Occupant::Worker(_)));
    if let Some(by) = by.filter(|_| !its_worker(site)) {
        v.refuse(&format!("session {}", by.works("this shift")));
        v.repair(&by.gives_way(site));
        return 1;
    }
    let there = |key| site.path(key).is_some_and(|p| p.holds_file());
    if !there("armed") {
        v.refuse("armed this shift is not armed, so there is no start to bind");
        v.repair("run Start again from its preflight");
        return 1;
    }
    let sid = shift_records::session_line(site, 1);
    let host = if there("session") {
        shift_records::session_host(site)
    } else {
        let trust = hosts::field(&o.host, "HOOKS_TRUST").unwrap_or_default();
        v.warn(&format!("session no Nightshift hook of {} answered the binding probe, so no gate holds this shift and no guard protects it. {trust}", o.host));
        o.host.clone()
    };
    v.ok(&format!("session-host {host}"));
    let copies = shift_records::clashing_copies(site, &host, COPIES_WINDOW);
    if copies.len() > 1 {
        let named: Vec<String> = copies
            .iter()
            .map(|(root, version)| format!("{root} ({version})"))
            .collect();
        v.refuse(&format!(
            "copies {} Nightshift copies answer this {host} session: {} - each writes every usage mark and receipt again",
            copies.len(),
            named.join(" and ")
        ));
        v.repair("disable the extra copy in this host's plugin settings and leave copies installed by another host enabled, start a new conversation, and run Start again");
        undo_start(site, o, v, "copies");
        return 1;
    }
    if !check_identity(&host, &sid, v) {
        v.ok("session-identity not-applicable");
    }
    if v.refused {
        undo_start(site, o, v, "session-identity");
        return 1;
    }
    if !o.dry_run {
        log(site, &format!("shift started ({host})"));
    }
    0
}
