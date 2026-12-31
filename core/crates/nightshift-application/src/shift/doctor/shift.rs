//! What Doctor says about the shift: its markers, the state version and any migration it offers,
//! the deadline, and a stop-work order.

use super::{
    command, fs, offer, policy_view, stop_command, Act, InPlace, Offer, Origin, Record, Report,
    Seen, ShiftPolicy, Site, StateKind, LAYOUT_VERSION,
};
use super::{Listed, Said, Value, Words};
use crate::record::said::{said, Moment};
use crate::rules::catalog::copies;
use crate::shift::deadline as deadlines;
use crate::shift::progress;
use crate::shift::status;
use crate::system::fs::OnDisk as _;
use nightshift_domain::migrate::OLD_RECORDS_GUIDE;

/// The command that makes the change the records are offered.
const MIGRATE: [&str; 2] = ["migrate-state", "--apply"];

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
        (p.holds_file() && !p.is_link(), p.is_link())
    };
    let (ended, ended_link) = marker("ended");
    seen.ended = ended;
    let unusable = |name: &str| {
        said!(
            "markerUnusable",
            "{marker} path is not a usable file",
            marker = name
        )
    };
    if ended_link {
        r.warn(unusable("ended"));
        r.reset();
    }
    let (session_end, se_link) = marker("session-end");
    if se_link {
        r.warn(unusable("session-end"));
        r.reset();
    }
    let (pulse, pulse_link) = marker("pulse");
    if pulse_link {
        r.warn(unusable("shift-pulse"));
        r.reset();
    }
    let stall_path = site.path("stall").unwrap_or_default();
    let mut stall = String::new();
    if stall_path.is_link() {
        r.warn(unusable("stall"));
        r.reset();
    } else if stall_path.holds_file() {
        stall = status::stall_attempts(site);
        for why in progress::unread(site) {
            r.warn(said!(
                "progressUnread",
                "progress could not be read in full: {why}",
                why = why
            ));
        }
    }
    r.fact(if seen.armed {
        said!("armed", "shift is armed")
    } else {
        said!("notArmed", "shift is not armed")
    });
    Markers {
        session_end,
        pulse,
        stall,
    }
}

/// The state version, the move into the current layout, then the markers.
pub(super) fn state(r: &mut Report, site: &Site, origin: &Origin, seen: &Seen, m: &Markers) {
    match seen.kind {
        StateKind::Current | StateKind::Legacy => {
            version_fact(r, seen, &site.records_name());
            migrate_offer(r, origin.migration(site));
            copies_offer(r, site);
        }
        StateKind::Future => {
            let ver = if seen.version.is_empty() {
                "unknown"
            } else {
                &seen.version
            };
            r.warn(said!(
                "stateNewer",
                "state version {version} is newer than this plugin supports ({supported})",
                version = ver,
                supported = LAYOUT_VERSION
            ));
            r.act(
                Act::Blocked,
                said!(
                    "stateNewer",
                    "upgrade Nightshift; never rewrite or downgrade a newer state-version"
                ),
            );
        }
        StateKind::Malformed => {
            r.broken(said!("stateMalformed", "state-version is malformed"));
            r.act(
                Act::Confirm,
                said!(
                    "stateMalformed",
                    "inspect {path} and replace it with a single integer while unarmed — never guess",
                    path = site.path("state-version").unwrap_or_default().display()
                ),
            );
        }
        StateKind::Absent => {}
    }
    marker_facts(r, seen, m);
}

/// What an older layout version keeps where, in the folder `records`.
fn layout_note(version: &str, records: &str) -> Said {
    match version {
        "0" | "1" => said!(
            "layoutNote.top",
            "keeps every state file at the top of {records}/",
            records = records
        ),
        "3" => said!(
            "layoutNote.runs",
            "keeps its shifts under runs/ and its plans as files under staging/plans/"
        ),
        _ => said!(
            "layoutNote.beside",
            "keeps the shift's own files beside the shared ones, not in a shift folder"
        ),
    }
}

/// The state version of a current or legacy workspace, whose records folder is called `records`.
pub(super) fn version_fact(r: &mut Report, seen: &Seen, records: &str) {
    if seen.kind == StateKind::Current {
        r.fact(said!(
            "stateCurrent",
            "state version {version} (current)",
            version = seen.version
        ));
    } else if seen.version.is_empty() || seen.version == "0" {
        r.fact(said!(
            "stateUnmarked",
            "state version 0 (legacy — no state-version marker; every state file sits at the top of {records}/)",
            records = records
        ));
    } else {
        r.fact(said!(
            "stateEarlier",
            "state version {version} ({layout})",
            version = seen.version,
            layout = layout_note(&seen.version, records)
        ));
    }
}

/// The markers that are present.
pub(super) fn marker_facts(r: &mut Report, seen: &Seen, m: &Markers) {
    if seen.ended {
        r.fact(said!("ended", "gate has clocked the shift out (.ended)"));
    }
    if seen.stop {
        r.fact(said!("stopPresent", "STOP is present"));
    }
    if m.session_end {
        r.fact(said!("sessionEnded", "clean session-end marker is present"));
    }
    if m.pulse {
        r.fact(said!("pulse", "shift-pulse marker is present"));
    }
    if !m.stall.is_empty() {
        r.fact(said!("stallCount", "stall count {count}", count = m.stall));
    }
}

/// The move a plan would make, as one offer, or why it waits.
pub(super) fn migrate_offer(r: &mut Report, plan: &[Record]) {
    for record in plan {
        if let Record::Stays(a, b) = record {
            r.warn(said!(
                "stillAtEarlierPlace",
                "{path} is still at its earlier place: {other} is another file; {guide}",
                path = a,
                other = b,
                guide = OLD_RECORDS_GUIDE
            ));
        }
    }
    let Some(Offer { text, in_place }) = offer(plan, &command("migrate-state"), LAYOUT_VERSION)
    else {
        return;
    };
    // The page says what changes in its own words; the text report lists each move.
    let key = match in_place {
        Some(InPlace::Entries) => "entriesOffer",
        Some(InPlace::Contracts) => "contractsOffer",
        None => "migrateOffer",
    };
    let offered = Said {
        text,
        words: Words {
            key: key.to_owned(),
            values: vec![("version", Value::Text(LAYOUT_VERSION.to_string()))],
        },
    };
    let refused = plan.iter().find_map(|p| match p {
        Record::Refuse(why) => Some(why),
        _ => None,
    });
    if in_place.is_some() {
        // The files read well as they are, so nothing is said while the change cannot be made.
        if refused.is_none() {
            r.offer(offered, &MIGRATE);
        }
        return;
    }
    if let Some(why) = refused {
        move_waits(r, why, offered);
        return;
    }
    let conflicts = conflicts_of(plan);
    if conflicts.is_empty() {
        r.offer(offered, &MIGRATE);
    } else {
        r.warn(said!(
            "moveBlocked",
            "the move into layout {version} is blocked: {conflicts}",
            version = LAYOUT_VERSION,
            conflicts = Listed::and(conflicts, "; ")
        ));
        r.act(
            Act::Confirm,
            said!(
                "moveBlocked",
                "keep both copies of each conflicting file, each under a name of its own, then preview the move with {command}; {guide}",
                command = command("migrate-state"),
                guide = OLD_RECORDS_GUIDE
            ),
        );
    }
}

/// Offers to take out what the project keeps of the catalogs that every project reads the same.
fn copies_offer(r: &mut Report, site: &Site) {
    let Some(root) = crate::installed::plugin::root() else {
        return;
    };
    match copies::of_project(&root, site) {
        Ok(held) => {
            let count = held.iter().filter(|l| l.goes()).count();
            if count > 0 {
                r.offer(
                    said!(
                        "copiesOffer",
                        "catalog copies and settings in this project that every project can share: {count}; preview the change with {command}, then run it again with --apply",
                        count = count,
                        command = command("migrate-state")
                    ),
                    &MIGRATE,
                );
            }
        }
        Err(why) => r.warn(said!(
            "copiesUnread",
            "whether the project's catalogs hold copies cannot be told: {why}",
            why = why
        )),
    }
}

/// Says that the move into this layout waits, and for `why`.
fn move_waits(r: &mut Report, why: &str, offered: Said) {
    r.warn(said!(
        "moveWaits",
        "the move into layout {version} waits: {why}",
        version = LAYOUT_VERSION,
        why = why
    ));
    r.act(Act::Blocked, offered);
    r.say(
        said!(
            "earlierLayoutWaits",
            "Some of the project's records are in an earlier layout, and they cannot move yet: {why}",
            why = why
        ),
        Some(said!(
            "earlierLayoutWaits",
            "Once that is settled, preview the move with ns migrate-state, then run it again with --apply. No file is deleted or overwritten."
        )),
    );
}

/// Each file of the plan that two places hold differently.
fn conflicts_of(plan: &[Record]) -> Vec<Said> {
    plan.iter()
        .filter_map(|p| match p {
            Record::Conflict(a, _, why) if !why.is_empty() => {
                Some(said!("conflictWhy", "{path} {why}", path = a, why = why))
            }
            Record::Conflict(a, b, _) => Some(said!(
                "conflictDiffer",
                "{path} and {other} differ",
                path = a,
                other = b
            )),
            _ => None,
        })
        .collect()
}

/// The deadline file against the policy's deadline.
pub(super) fn deadline(r: &mut Report, site: &Site) {
    let file = deadline_file(r, site);
    let policy = match policy_view::shift_policy(site) {
        ShiftPolicy::Ok(s) => s
            .document
            .get("deadlineEpoch")
            .and_then(serde_json::Value::as_u64)
            .and_then(|_| deadlines::in_policy(site)),
        _ => None,
    };
    if let Some((file, policy)) = file.zip(policy).filter(|(file, policy)| file != policy) {
        r.warn(said!(
            "deadlineDiffers",
            "deadline file {file} does not match shift-policy deadlineEpoch {policy}; the gate honours the earlier value",
            file = Moment(file),
            policy = Moment(policy)
        ));
        r.act(
            Act::Confirm,
            said!(
                "deadlineDiffers",
                "synchronize the deadline projection with the policy before the next arm; Doctor rewrites neither"
            ),
        );
    }
}

/// The deadline the file names, reported as a fact or a warning; `None` when there is none to compare.
fn deadline_file(r: &mut Report, site: &Site) -> Option<i64> {
    let path = site.path("deadline").unwrap_or_default();
    if path.is_link() {
        r.warn(said!(
            "markerUnusable",
            "{marker} path is not a usable file",
            marker = "deadline"
        ));
        r.reset();
        return None;
    }
    if !path.holds_file() {
        r.fact(said!("noDeadline", "deadline=none"));
        return None;
    }
    let raw: String = fs::read_to_string(&path)
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        r.warn(said!(
            "deadlineNotEpoch",
            "deadline is not a UNIX epoch — watchmen compare integer seconds"
        ));
        r.reset();
        return None;
    }
    // While an extension is being written, both places already hold the new deadline.
    let at = deadlines::in_file(site).unwrap_or_else(|| raw.parse().unwrap_or(i64::MAX));
    let now = crate::system::clock::epoch_now();
    if now >= at {
        r.fact(said!(
            "deadlinePassed",
            "deadline={epoch} remaining=0s (elapsed)",
            epoch = Moment(at)
        ));
    } else {
        r.fact(said!(
            "deadline",
            "deadline={epoch} remaining={seconds}s",
            epoch = Moment(at),
            seconds = at - now
        ));
    }
    Some(at)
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
        r.warn(said!(
            "clockOutDue",
            "armed with no open boxes and no .ended — clock-out may still be due"
        ));
        r.act(
            Act::Confirm,
            said!(
                "clockOutDue",
                "ask Nightshift for status, or start so the watchman can spawn the clock-out"
            ),
        );
        r.say(
            said!(
                "doneNotEnded",
                "Every item is done, and the shift has not ended yet."
            ),
            Some(said!(
                "doneNotEnded",
                "Its agent ends it with its next step. If its agent is gone, start the shift again and it ends."
            )),
        );
    }
    stop_lines(r, site, origin, seen);
    let finished = site.path("punch-list").is_some_and(|p| p.holds_file()) && seen.open == 0;
    if finished && site.selected_shift().is_some() {
        r.fact(said!("listDone", "punch list has no open items"));
    } else if finished {
        // Every shift of an earlier layout is written in the project's one list.
        r.fact(said!(
            "noOpenItems",
            "punch list has no open items — leftover Shift contract and Gates still bind the next Hunt or Start cut"
        ));
        if !seen.armed {
            r.warn(said!(
                "inheritsContract",
                "empty punch list will inherit the current contract"
            ));
            r.act(
                Act::Confirm,
                said!(
                    "inheritsContract",
                    "review the punch list's contract and Gates before composing a new campaign; Archive files ticked items but never resets them"
                ),
            );
            r.unlisted();
        }
    }
    staged_lines(r, seen, staged);
}

/// What a STOP file means while a shift is armed, or left over while none is.
pub(super) fn stop_lines(r: &mut Report, site: &Site, origin: &Origin, seen: &Seen) {
    if !seen.stop {
        return;
    }
    if seen.armed {
        r.warn(said!(
            "stopPending",
            "stop-work order is pending until the next stop attempt"
        ));
        r.act(
            Act::Confirm,
            said!(
                "stopPending",
                "run {command} --project {path} to disarm immediately; a bare STOP file waits for the next Stop event; do not delete STOP by hand",
                command = stop_command(site),
                path = origin.as_argument()
            ),
        );
        r.say(
            said!(
                "toldToStop",
                "The shift was told to stop, and stops when its agent next ends a turn."
            ),
            Some(said!(
                "toldToStop",
                "Nothing to do. To stop it at once, stop it on the shift's page."
            )),
        );
    } else {
        r.warn(said!(
            "stopLeftover",
            "STOP leftover while no shift is armed — start will clear it"
        ));
        r.act(
            Act::Confirm,
            said!(
                "stopLeftover",
                "run start when you want a new shift, which clears stale STOP"
            ),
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
            said!(
                "promoteOrder",
                "start to promote a parked Hunt order, or hunt to compose a new one"
            ),
        );
    }
    if drafts > 0 && idle {
        r.act(
            Act::Confirm,
            said!(
                "planDrafts",
                "add the agreed drafts to a plan with ns draft plan, or start to be offered them"
            ),
        );
    }
    if plans > 0 && idle {
        r.act(
            Act::Confirm,
            said!("choosePlan", "start to choose one of the waiting plans"),
        );
    }
    if seen.open > 0 && (orders > 0 || drafts > 0) {
        r.fact(said!(
            "stagedWaits",
            "staged work is informational while {count} punch-list items are open — start works the current list, and drafts and Hunt orders stay staged for a later shift",
            count = seen.open
        ));
    }
}
