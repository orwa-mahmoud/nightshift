//! What Doctor says about the shift: its markers, the state version and any migration it offers,
//! the deadline, and a stop-work order.

use super::{
    command, fs, is_link, layout_note, migrate, offer, policy_view, Act, Origin, Record, Report,
    Seen, ShiftPolicy, Site, StateKind, LAYOUT_VERSION,
};
use crate::{deadline as deadlines, progress, status};

/// The runtime markers as read, reported after the state version.
pub(super) struct Markers {
    session_end: bool,
    pulse: bool,
    stall: String,
}

/// The runtime markers, each as a fact or a warning about an unusable path.
pub(super) fn markers(r: &mut Report, site: &Site, seen: &mut Seen) -> Markers {
    let marker = |key: &str| -> (bool, bool) {
        let p = site.path(key).unwrap_or_default();
        (p.is_file() && !is_link(&p), is_link(&p))
    };
    let (ended, ended_link) = marker("ended");
    seen.ended = ended;
    if ended_link {
        r.warn("ended path is not a usable file");
    }
    let (session_end, se_link) = marker("session-end");
    if se_link {
        r.warn("session-end path is not a usable file");
    }
    let (pulse, pulse_link) = marker("pulse");
    if pulse_link {
        r.warn("shift-pulse path is not a usable file");
    }
    let stall_path = site.path("stall").unwrap_or_default();
    let mut stall = String::new();
    if is_link(&stall_path) {
        r.warn("stall path is not a usable file");
    } else if stall_path.is_file() {
        stall = status::stall_attempts(site);
        for why in progress::unread(site) {
            r.warn(format!("progress could not be read in full: {why}"));
        }
    }
    r.fact(if seen.armed {
        "shift is armed"
    } else {
        "shift is not armed"
    });
    Markers {
        session_end,
        pulse,
        stall,
    }
}

/// The state version, the move into the current layout, then the markers.
pub(super) fn state(r: &mut Report, site: &Site, seen: &Seen, m: &Markers) {
    match seen.kind {
        StateKind::Current | StateKind::Legacy => {
            version_fact(r, seen);
            if let Ok(plan) = migrate::plan(site) {
                migrate_offer(r, &plan.records);
            }
        }
        StateKind::Future => {
            let ver = if seen.version.is_empty() {
                "unknown"
            } else {
                &seen.version
            };
            r.warn(format!(
                "state version {ver} is newer than this plugin supports ({LAYOUT_VERSION})"
            ));
            r.act(
                Act::Blocked,
                "upgrade Nightshift; never rewrite or downgrade a newer state-version",
            );
        }
        StateKind::Malformed => {
            r.broken("state-version is malformed");
            r.act(
                Act::Confirm,
                format!(
                    "inspect {} and replace it with a single integer while unarmed — never guess",
                    site.path("state-version").unwrap_or_default().display()
                ),
            );
        }
        StateKind::Absent => {}
    }
    marker_facts(r, seen, m);
}

/// The state version of a current or legacy workspace.
pub(super) fn version_fact(r: &mut Report, seen: &Seen) {
    if seen.kind == StateKind::Current {
        r.fact(format!("state version {} (current)", seen.version));
    } else if seen.version.is_empty() || seen.version == "0" {
        r.fact("state version 0 (legacy — no state-version marker; every state file sits at the top of .nightshift/)");
    } else {
        r.fact(format!(
            "state version {} ({})",
            seen.version,
            layout_note(&seen.version)
        ));
    }
}

/// The markers that are present.
pub(super) fn marker_facts(r: &mut Report, seen: &Seen, m: &Markers) {
    if seen.ended {
        r.fact("gate has clocked the shift out (.ended)");
    }
    if seen.stop {
        r.fact("STOP is present");
    }
    if m.session_end {
        r.fact("clean session-end marker is present");
    }
    if m.pulse {
        r.fact("shift-pulse marker is present");
    }
    if !m.stall.is_empty() {
        r.fact(format!("stall count {}", m.stall));
    }
}

/// The move a plan would make, as one offer, or why it waits.
pub(super) fn migrate_offer(r: &mut Report, plan: &[Record]) {
    for record in plan {
        if let Record::Stays(a, b) = record {
            r.warn(format!(
                "{a} is still at its earlier place: {b} is another file - keep one by hand"
            ));
        }
    }
    let Some(text) = offer(plan, &command("migrate-state"), LAYOUT_VERSION) else {
        return;
    };
    if let Some(Record::Refuse(why)) = plan.iter().find(|p| matches!(p, Record::Refuse(_))) {
        r.warn(format!(
            "the move into layout {LAYOUT_VERSION} waits: {why}"
        ));
        r.act(Act::Blocked, text);
        r.say(
            format!("Some of the project's records are in an earlier layout, and they cannot move yet: {why}"),
            "Once that is settled, preview the move with ns migrate-state, then run it again with --apply. No file is deleted or overwritten.",
        );
        return;
    }
    let conflicts: Vec<String> = plan
        .iter()
        .filter_map(|p| match p {
            Record::Conflict(a, _, why) if !why.is_empty() => Some(format!("{a} {why}")),
            Record::Conflict(a, b, _) => Some(format!("{a} and {b} differ")),
            _ => None,
        })
        .collect();
    if conflicts.is_empty() {
        r.act(Act::Confirm, text);
    } else {
        r.warn(format!(
            "the move into layout {LAYOUT_VERSION} is blocked: {}",
            conflicts.join("; ")
        ));
        r.act(
            Act::Confirm,
            format!(
                "keep one copy of each conflicting file by hand, then preview the move with {}",
                command("migrate-state")
            ),
        );
    }
}

/// The deadline file against the policy's deadline.
pub(super) fn deadline(r: &mut Report, site: &Site) {
    let raw = deadline_file(r, site);
    let policy = match policy_view::shift_policy(site) {
        ShiftPolicy::Ok(s) => s
            .document
            .get("deadlineEpoch")
            .and_then(serde_json::Value::as_u64)
            .and_then(|_| deadlines::in_policy(site))
            .map(|v| v.to_string()),
        _ => None,
    };
    if let Some(p) = policy.filter(|p| !raw.is_empty() && *p != raw) {
        r.warn(format!("deadline file {raw} does not match shift-policy deadlineEpoch {p}; the gate honours the earlier value"));
        r.act(Act::Confirm, "synchronize the deadline projection with the policy before the next arm; Doctor rewrites neither");
    }
}

/// The deadline file's digits, reported as a fact or a warning; empty when there is none to compare.
fn deadline_file(r: &mut Report, site: &Site) -> String {
    let path = site.path("deadline").unwrap_or_default();
    if is_link(&path) {
        r.warn("deadline path is not a usable file");
        return String::new();
    }
    if !path.is_file() {
        r.fact("deadline=none");
        return String::new();
    }
    let mut raw: String = fs::read_to_string(&path)
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        r.warn("deadline is not a UNIX epoch — watchmen compare integer seconds");
        return String::new();
    }
    // While an extension is being written, both places already hold the new deadline.
    if let Some(at) = deadlines::in_file(site) {
        raw = at.to_string();
    }
    let at: i64 = raw.parse().unwrap_or(i64::MAX);
    let now = crate::clock::epoch_now();
    if now >= at {
        r.fact(format!("deadline={raw} remaining=0s (elapsed)"));
    } else {
        r.fact(format!("deadline={raw} remaining={}s", at - now));
    }
    raw
}

/// What the armed, stopped, ended and staged state means for the next step.
pub(super) fn shift_state(
    r: &mut Report,
    site: &Site,
    origin: &Origin,
    seen: &Seen,
    staged: (usize, usize, usize),
) {
    if seen.armed && seen.open == 0 && !seen.ended {
        r.warn("armed with no open boxes and no .ended — clock-out may still be due");
        r.act(
            Act::Confirm,
            "ask Nightshift for status, or start so the watchman can spawn the clock-out",
        );
        r.say(
            "Every item is done, and the shift has not ended yet.",
            "Its agent ends it with its next step. If its agent is gone, start the shift again and it ends.",
        );
    }
    stop_lines(r, origin, seen);
    if site.path("punch-list").is_some_and(|p| p.is_file()) && seen.open == 0 {
        r.fact("punch list has no open items — leftover Shift contract and Gates still bind the next Hunt or Start cut");
        if !seen.armed {
            r.warn("empty punch list will inherit the current contract");
            r.act(Act::Confirm, "review punch-list.md contract and Gates before composing a new campaign; Archive files ticked items but never resets them");
            r.unlisted();
        }
    }
    staged_lines(r, seen, staged);
}

/// What a STOP file means while a shift is armed, or left over while none is.
pub(super) fn stop_lines(r: &mut Report, origin: &Origin, seen: &Seen) {
    if !seen.stop {
        return;
    }
    if seen.armed {
        r.warn("stop-work order is pending until the next stop attempt");
        r.act(Act::Confirm, format!("run {} --project {} to disarm immediately; a bare STOP file waits for the next Stop event; do not delete STOP by hand", command("stop-shift"), origin.host.display()));
        r.say(
            "The shift was told to stop, and stops when its agent next ends a turn.",
            "Nothing to do. To stop it at once, stop it on the shift's page.",
        );
    } else {
        r.warn("STOP leftover while no shift is armed — start will clear it");
        r.act(
            Act::Confirm,
            "run start when you want a new shift, which clears stale STOP",
        );
    }
}

/// The next step for staged Hunt orders, drafts and plans.
pub(super) fn staged_lines(
    r: &mut Report,
    seen: &Seen,
    (orders, drafts, plans): (usize, usize, usize),
) {
    let idle = !seen.armed && seen.open == 0;
    if orders > 0 && idle {
        r.act(
            Act::Confirm,
            "start to promote a parked Hunt order, or hunt to compose a new one",
        );
    }
    if drafts > 0 && idle {
        r.act(
            Act::Confirm,
            "add the agreed drafts to a plan with ns draft plan, or start to be offered them",
        );
    }
    if plans > 0 && idle {
        r.act(Act::Confirm, "start to choose one of the waiting plans");
    }
    if seen.open > 0 && (orders > 0 || drafts > 0) {
        r.fact(format!("staged work is informational while {} punch-list items are open — start works the current list, and drafts and Hunt orders stay staged for a later shift", seen.open));
    }
}
