//! The shift's live state as Doctor reads it: the session on shift, its lease, recovery and the watchman.

use crate::said::{said, Moment};
use std::fs;

use nightshift_domain::watch_reason;

use super::{command, is_link, Act, Origin, Report, Seen};
use crate::process::{pid_alive, recorded, Alive};
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::watchman_start::{self, Watching};
use crate::{lease, shift_records, status, worker};

/// The recorded session: its host, identity and process.
pub(super) fn session(r: &mut Report, site: &Site, seen: &mut Seen) {
    let file = site.path("session").unwrap_or_default();
    if is_link(&file) {
        r.warn(said!(
            "sessionUnusable",
            "shift-session path is not a usable file"
        ));
        r.reset();
        return;
    }
    if !file.is_file() {
        r.fact(said!("noSession", "no .shift-session yet"));
        if seen.armed && seen.open > 0 {
            r.warn(said!(
                "armedNoSession",
                "armed shift has no session record — a 500 can land before first work"
            ));
            r.say(
                said!(
                    "runningUnworked",
                    "The shift is marked as running, and no agent has worked on it yet."
                ),
                Some(said!(
                    "restartIfGone",
                    "If its agent is gone, stop the shift and start it again."
                )),
            );
        }
        return;
    }
    let text = fs::read_to_string(&file).unwrap_or_default();
    let line = |n: usize| text.lines().nth(n).unwrap_or_default().to_owned();
    seen.sid = line(0);
    seen.transcript = line(1);
    let spid: String = line(2).chars().filter(|c| !c.is_whitespace()).collect();
    seen.host_rec = shift_records::session_host(site);
    r.fact(said!(
        "recordedHost",
        "recorded host {host}",
        host = seen.host_rec
    ));
    if seen.sid.is_empty() {
        r.warn(said!("sessionIdEmpty", "session id line is empty"));
        r.act(
            Act::Confirm,
            said!(
                "sessionIdEmpty",
                "let the next tool call record identity, or accept a fresh-session fallback"
            ),
        );
    } else {
        r.fact(said!("sessionId", "session id is present (not printed)"));
        identity_lines(r, seen);
    }
    if is_pid(&spid) {
        r.fact(match pid_alive(&spid) {
            Alive::Yes => said!("pidAlive", "recorded pid {pid} is alive", pid = spid),
            Alive::Unknown => said!(
                "pidUnseen",
                "recorded pid {pid} cannot be checked by this command",
                pid = spid
            ),
            Alive::No | Alive::Invalid => {
                said!("pidDead", "recorded pid {pid} is dead", pid = spid)
            }
        });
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
    r.fact(said!(
        "identityKind",
        "{agent} identity kind {kind}",
        agent = title,
        kind = kind
    ));
    if kind != "resumable" {
        r.warn(said!(
            "identityNotResumable",
            "recorded {agent} identity is {kind} — watchman must not claim it resumed that thread",
            agent = title,
            kind = kind
        ));
        r.act(
            Act::Blocked,
            said!(
                "identityNotResumable",
                "capture a resumable {agent} session id before relying on overnight revival",
                agent = title
            ),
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
            r.warn(said!(
                "armedNoLease",
                "armed shift has no process lease — the bound session's next tool call must bootstrap it"
            ));
            r.say(
                said!(
                    "noAgentHolds",
                    "No agent holds the running shift at this moment. Its agent takes it up again with its next step."
                ),
                Some(said!(
                    "restartIfGone",
                    "If its agent is gone, stop the shift and start it again."
                )),
            );
        }
        return;
    }
    let Some(l) = lease::load(site) else {
        seen.lease_state = "malformed";
        r.warn(said!(
            "leaseMalformed",
            "process lease is malformed — ownership cannot be proven"
        ));
        r.act(
            Act::Blocked,
            said!(
                "leaseMalformed",
                "run {command}, then Start again; never guess or edit .shift-lease",
                command = stop
            ),
        );
        r.reset();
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
            r.fact(said!(
                "leaseHolderAlive",
                "lease holder pid {pid} is alive",
                pid = l.pid
            ));
        } else {
            r.fact(said!(
                "leaseHolderUnconfirmed",
                "lease holder pid {pid} is not confirmed alive",
                pid = l.pid
            ));
        }
    }
    recovery_lines(r, site, (&l, state), seen, &stop);
}

/// Who the lease belongs to, and a block when its host disagrees with the recorded session's.
fn lease_holder(r: &mut Report, l: &lease::Lease, seen: &Seen, stop: &str) {
    r.fact(said!(
        "lease",
        "process lease host {host} generation {generation}",
        host = l.host,
        generation = l.generation
    ));
    if l.nonce.is_empty() {
        r.fact(said!(
            "leaseInteractive",
            "process lease belongs to the interactive shift process"
        ));
    } else {
        r.fact(said!(
            "leaseRecovery",
            "process lease belongs to a watchman recovery (capability not printed)"
        ));
    }
    if seen.host_rec != "none" && l.host != seen.host_rec {
        r.warn(said!(
            "leaseHostDiffers",
            "process lease host {host} disagrees with recorded session host {recorded}",
            host = l.host,
            recorded = seen.host_rec
        ));
        r.act(
            Act::Blocked,
            said!(
                "leaseHostDiffers",
                "run {command}, then Start again; do not rewrite the lease by hand",
                command = stop
            ),
        );
        r.reset();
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
    let wait = || {
        said!(
            "recoveryAlive",
            "wait until the recovery worker exits, or run {command}; reopening the recorded conversation stays blocked while that worker holds the lease",
            command = stop
        )
    };
    let worker_alive = || {
        said!(
            "recoveryAlive",
            "recovery worker is alive; the recorded conversation cannot reclaim yet"
        )
    };
    if crate::fence::reason_code(site) == "clock-out-failed" {
        r.warn(said!(
            "clockOutFailed",
            "terminal clock-out failed without releasing the shift"
        ));
        if l.nonce.is_empty() {
            r.fact(said!(
                "leaseRestored",
                "process lease restored to the interactive shift; the recorded conversation can operate"
            ));
            r.act(
                Act::Confirm,
                said!(
                    "clockOutFailed",
                    "reopen the recorded conversation to continue or run {command}; Start re-arms after Stop",
                    command = stop
                ),
            );
        } else if alive {
            r.fact(worker_alive());
            r.act(Act::Confirm, wait());
        } else {
            r.reset();
            r.fact(said!(
                "recoveryUnconfirmed",
                "recovery worker is not confirmed alive after a failed clock-out; run {command}, then Start",
                command = stop
            ));
        }
    } else if !l.nonce.is_empty() && alive {
        r.fact(worker_alive());
        r.act(Act::Confirm, wait());
    } else if !l.nonce.is_empty() && !seen.sid.is_empty() && state == Alive::No {
        r.fact(said!(
            "leaseOfDeadRecovery",
            "lease held by a dead recovery attempt (generation {generation}, pid {pid}); the recorded conversation reclaims it on its next tool call",
            generation = l.generation,
            pid = l.pid
        ));
    }
}

/// The watchman: alive, stale, from a removed install, or missing while it is needed.
pub(super) fn watchman(r: &mut Report, site: &Site, seen: &Seen) {
    let watching = watchman_start::watching(site);
    match &watching {
        Watching::Alive(pid) => r.fact(said!(
            "watchmanAlive",
            "watchman pid {pid} is alive",
            pid = pid
        )),
        Watching::Unseen(_, sentence) => r.fact(sentence.clone()),
        Watching::Penned(_, sentence) => {
            r.warn(sentence.clone());
            r.act(
                Act::Confirm,
                said!(
                    "watchmanPenned",
                    "start it outside the sandbox, in a terminal of your own, where it takes this one's place: {command}",
                    command = watchman_start::command(site, None)
                ),
            );
        }
        Watching::Removed(_, sentence) => r.warn(sentence.clone()),
        Watching::Stale(pid) => {
            r.fact(said!(
                "watchmanStale",
                "watchman pid {pid} is stale",
                pid = pid
            ));
            if !seen.armed {
                r.act(
                    Act::Safe,
                    said!(
                        "watchmanStale",
                        "remove leftover .watchman — the recorded process is gone and no shift is armed"
                    ),
                );
            }
        }
        Watching::Unusable => r.warn(said!(
            "watchmanUnusable",
            "watchman pidfile path is not a usable file"
        )),
        Watching::None => r.fact(said!("noWatchman", "no live watchman pid file")),
    }
    let code = crate::fence::reason_code(site);
    if !code.is_empty() {
        let known = watch_reason::known(&code);
        let label = super::keyed(
            format!(
                "watchReason.{}",
                if known { code.as_str() } else { "unknown" }
            ),
            watch_reason::label(&code).to_owned(),
        );
        r.fact(said!(
            "watchReason",
            "watchman reason {code} ({label})",
            code = code,
            label = label
        ));
    }
    if let Some(stuck) = status::stuck_said(site) {
        r.warn(stuck);
    }
    let uncovered = matches!(watching, Watching::Stale(_) | Watching::None);
    if uncovered && watchman_start::wanted(site) {
        let start = watchman_start::command(site, None);
        r.warn(said!(
            "noWatchmanArmed",
            "shift is armed with open boxes and no watchman — a crash or usage limit will not be revived"
        ));
        r.act(
            Act::Confirm,
            said!(
                "noWatchmanArmed",
                "arm it again with {command}: it changes nothing else about the shift, and says why if it cannot arm (its output is in {path}); or work the list in the live session",
                command = start,
                path = site.name("watchman-log")
            ),
        );
        r.say(
            said!(
                "runsWithoutWatchman",
                "The shift runs without a watchman, so nothing brings its agent back after a crash or a usage limit."
            ),
            Some(said!(
                "runsWithoutWatchman",
                "Start its watchman on the shift's page, or with {command}. Nothing else about the shift changes.",
                command = start
            )),
        );
    }
}

/// Evidence, liveness, activity, the checkpoint, stalls and the tooling cache.
pub(super) fn liveness(r: &mut Report, site: &Site) {
    r.fact(said!(
        "evidence",
        "evidence {counts}",
        counts = status::evidence_counts(site)
    ));
    let liveness = status::liveness(site);
    r.fact(said!(
        "liveness",
        "liveness {state}",
        state = super::keyed(format!("liveness.{liveness}"), liveness.to_owned())
    ));
    if let Some(idle) = status::idle_said(site) {
        r.fact(idle);
    }
    match shift_records::pulse_epoch(site) {
        Some(at) => r.fact(said!(
            "lastActivity",
            "last activity epoch {epoch}",
            epoch = Moment(at)
        )),
        None => r.fact(said!("noActivity", "last activity none")),
    }
    r.fact(said!(
        "checkpoint",
        "last checkpoint {checkpoint}",
        checkpoint = worker::checkpoint_token(site)
    ));
    r.fact(said!(
        "stallAttempts",
        "stall attempts {count}",
        count = status::stall_attempts(site)
    ));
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
        r.fact(said!(
            "toolingCache",
            "tooling cache items={count}",
            count = n
        ));
    }
}
