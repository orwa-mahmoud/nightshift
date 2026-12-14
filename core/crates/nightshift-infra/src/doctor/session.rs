//! The shift's live state as Doctor reads it: the session on shift, its lease, recovery and the watchman.

use std::fs;
use std::path::Path;

use nightshift_domain::watch_reason;

use super::{command, is_link, Act, Origin, Report, Seen};
use crate::process::{pid_alive, recorded, Alive};
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{lease, rules_check, shift_records, status, worker};

/// The recorded session: its host, identity and process.
pub(super) fn session(r: &mut Report, site: &Site, seen: &mut Seen) {
    let file = site.path("session").unwrap_or_default();
    if is_link(&file) {
        r.warn("shift-session path is not a usable file");
        return;
    }
    if !file.is_file() {
        r.fact("no .shift-session yet");
        if seen.armed && seen.open > 0 {
            r.warn("armed shift has no session record — a 500 can land before first work");
        }
        return;
    }
    let text = fs::read_to_string(&file).unwrap_or_default();
    let line = |n: usize| text.lines().nth(n).unwrap_or_default().to_owned();
    seen.sid = line(0);
    seen.transcript = line(1);
    let spid: String = line(2).chars().filter(|c| !c.is_whitespace()).collect();
    seen.host_rec = shift_records::session_host(site);
    r.fact(format!("recorded host {}", seen.host_rec));
    if seen.sid.is_empty() {
        r.warn("session id line is empty");
        r.act(
            Act::Confirm,
            "let the next tool call record identity, or accept a fresh-session fallback",
        );
    } else {
        r.fact("session id is present (not printed)");
        identity_lines(r, seen);
    }
    if is_pid(&spid) {
        if pid_alive(&spid) == Alive::Yes {
            r.fact(format!("recorded pid {spid} is alive"));
        } else {
            r.fact(format!("recorded pid {spid} is dead"));
        }
    }
}

/// Whether `pid` is written as a process id: digits only, at least one.
fn is_pid(pid: &str) -> bool {
    !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())
}

/// The kind of identity the recorded host gives the session id, and a block when it cannot be
/// resumed.
fn identity_lines(r: &mut Report, seen: &Seen) {
    let Some(kind) =
        crate::hosts::adapter(&seen.host_rec).and_then(|adapter| adapter.identity_kind(&seen.sid))
    else {
        return;
    };
    let title = crate::hosts::field(&seen.host_rec, "TITLE").unwrap_or_default();
    r.fact(format!("{title} identity kind {kind}"));
    if kind != "resumable" {
        r.warn(format!(
            "recorded {title} identity is {kind} — watchman must not claim it resumed that thread"
        ));
        r.act(
            Act::Blocked,
            format!("capture a resumable {title} session id before relying on overnight revival"),
        );
    }
}

/// The process lease: who holds it, and what a failed clock-out or a recovery means for it.
pub(super) fn lease_lines(r: &mut Report, site: &Site, origin: &Origin, seen: &mut Seen) {
    let file = site.path("lease").unwrap_or_default();
    let stop = format!(
        "{} --project {}",
        command("stop-shift"),
        origin.host.display()
    );
    if fs::symlink_metadata(&file).is_err() {
        if seen.armed && !seen.sid.is_empty() {
            r.warn("armed shift has no process lease — the bound session's next tool call must bootstrap it");
        }
        return;
    }
    let Some(l) = lease::load(site) else {
        seen.lease_state = "malformed";
        r.warn("process lease is malformed — ownership cannot be proven");
        r.act(
            Act::Blocked,
            format!("run {stop}, then Start again; never guess or edit .shift-lease"),
        );
        return;
    };
    seen.lease_state = "valid";
    seen.generation = l.generation.to_string();
    lease_holder(r, &l, seen, &stop);
    let state = if l.pid.is_empty() {
        Alive::Invalid
    } else {
        recorded(&l.pid, &l.start)
    };
    if !l.pid.is_empty() {
        if state == Alive::Yes {
            r.fact(format!("lease holder pid {} is alive", l.pid));
        } else {
            r.fact(format!("lease holder pid {} is not confirmed alive", l.pid));
        }
    }
    recovery_lines(r, site, (&l, state), seen, &stop);
}

/// Who the lease belongs to, and a block when its host disagrees with the recorded session's.
fn lease_holder(r: &mut Report, l: &lease::Lease, seen: &Seen, stop: &str) {
    r.fact(format!(
        "process lease host {} generation {}",
        l.host, l.generation
    ));
    if l.nonce.is_empty() {
        r.fact("process lease belongs to the interactive shift process");
    } else {
        r.fact("process lease belongs to a watchman recovery (capability not printed)");
    }
    if seen.host_rec != "none" && l.host != seen.host_rec {
        r.warn(format!(
            "process lease host {} disagrees with recorded session host {}",
            l.host, seen.host_rec
        ));
        r.act(
            Act::Blocked,
            format!("run {stop}, then Start again; do not rewrite the lease by hand"),
        );
    }
}

/// What a failed clock-out or a recovery worker, alive as `state` says, means for the lease.
fn recovery_lines(
    r: &mut Report,
    site: &Site,
    (l, state): (&lease::Lease, Alive),
    seen: &Seen,
    stop: &str,
) {
    let alive = state == Alive::Yes;
    let wait = format!("wait until the recovery worker exits, or run {stop}; reopening the recorded conversation stays blocked while that worker holds the lease");
    if crate::fence::reason_code(site) == "clock-out-failed" {
        r.warn("terminal clock-out failed without releasing the shift");
        if l.nonce.is_empty() {
            r.fact("process lease restored to the interactive shift; the recorded conversation can operate");
            r.act(
                Act::Confirm,
                format!("reopen the recorded conversation to continue or run {stop}; Start re-arms after Stop"),
            );
        } else if alive {
            r.fact("recovery worker is alive; the recorded conversation cannot reclaim yet");
            r.act(Act::Confirm, wait);
        } else {
            r.fact(format!("recovery worker is not confirmed alive after a failed clock-out; run {stop}, then Start"));
        }
    } else if !l.nonce.is_empty() && alive {
        r.fact("recovery worker is alive; the recorded conversation cannot reclaim yet");
        r.act(Act::Confirm, wait);
    } else if !l.nonce.is_empty() && !seen.sid.is_empty() && state == Alive::No {
        r.fact(format!("lease held by a dead recovery attempt (generation {}, pid {}); the recorded conversation reclaims it on its next tool call", l.generation, l.pid));
    }
}

/// The watchman: alive, stale, from a removed install, or missing while it is needed.
pub(super) fn watchman(r: &mut Report, site: &Site, seen: &Seen) {
    let file = site.path("watchman").unwrap_or_default();
    let unusable = is_link(&file);
    let (mut alive, mut removed) = (false, false);
    let pid = if unusable {
        r.warn("watchman pidfile path is not a usable file");
        String::new()
    } else {
        pidfile_pid(&file)
    };
    if is_pid(&pid) {
        (alive, removed) = watchman_pid(r, site, (&file, &pid), seen.armed);
    } else if !unusable {
        r.fact("no live watchman pid file");
    }
    let code = crate::fence::reason_code(site);
    if !code.is_empty() {
        r.fact(format!(
            "watchman reason {code} ({})",
            watch_reason::label(&code)
        ));
    }
    if let Some(stuck) = status::stuck_sentence(site) {
        r.warn(stuck);
    }
    let minutes = rules_check::rule(
        site,
        "watchMinutes",
        std::env::var("NIGHTSHIFT_WATCH").ok().as_deref(),
    );
    if seen.armed && seen.open > 0 && !alive && !unusable && !removed && minutes != "0" {
        r.warn("shift is armed with open boxes and no watchman — a crash or usage limit will not be revived");
        r.act(Act::Confirm, format!("arm it again with ns start-watchman --host <this host>: it changes nothing else about the shift, and says why if it cannot arm (its output is in {}); or work the list in the live session", site.name("watchman-log")));
    }
}

/// The pid on the first line of the watchman pidfile, blanks removed; empty when it is no file.
fn pidfile_pid(file: &Path) -> String {
    if !file.is_file() {
        return String::new();
    }
    fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Whether the watchman `pid` recorded in `file` is alive, and whether it runs from a removed
/// install; a stale one is told, and is safe to remove when no shift is `armed`.
fn watchman_pid(
    r: &mut Report,
    site: &Site,
    (file, pid): (&Path, &str),
    armed: bool,
) -> (bool, bool) {
    if pid_alive(pid) != Alive::Yes {
        r.fact(format!("watchman pid {pid} is stale"));
        if !armed {
            r.act(
                Act::Safe,
                "remove leftover .watchman — the recorded process is gone and no shift is armed",
            );
        }
        return (false, false);
    }
    if let Some(sentence) = status::removed_install(site, file, pid) {
        r.warn(sentence);
        return (false, true);
    }
    r.fact(format!("watchman pid {pid} is alive"));
    (true, false)
}

/// Evidence, liveness, activity, the checkpoint, stalls and the tooling cache.
pub(super) fn liveness(r: &mut Report, site: &Site) {
    r.fact(format!("evidence {}", status::evidence_counts(site)));
    r.fact(format!("liveness {}", status::liveness(site)));
    if let Some(idle) = status::idle_sentence(site) {
        r.fact(idle);
    }
    match shift_records::pulse_epoch(site) {
        Some(at) => r.fact(format!("last activity epoch {at}")),
        None => r.fact("last activity none"),
    }
    r.fact(format!(
        "last checkpoint {}",
        worker::checkpoint_token(site)
    ));
    r.fact(format!("stall attempts {}", status::stall_attempts(site)));
    let caps = site.path("capabilities").unwrap_or_default();
    if is_plain_file(&caps) {
        let n = fs::read_to_string(&caps)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("items").cloned())
            .map_or(0, |items| match items {
                serde_json::Value::Array(a) => a.len(),
                serde_json::Value::Object(o) => o.len(),
                serde_json::Value::String(s) => s.chars().count(),
                _ => 0,
            });
        r.fact(format!("tooling cache items={n}"));
    }
}
