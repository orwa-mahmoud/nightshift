//! How a project's records read in an answer, each with the app's link to it.

use nightshift_domain::calendar::{utc_epoch, utc_text};
use nightshift_domain::carry::Kind as Carry;
use nightshift_domain::find::Kind;
use nightshift_domain::plan_records::Decision;
use nightshift_domain::punch::ItemState;
use nightshift_domain::scheduled::parse_stamp;
use nightshift_domain::shift_records::ShiftState;
use serde_json::{json, Value};

use super::LISTED;
use crate::app::computer_use::{ComputerUse, ProjectUse};
use crate::app::projects::Summary;
use crate::app::shifts::{Carried, Shift};
use crate::app::{drafts, find, findings};

/// How much of one record's text an answer carries, in characters.
const READ_CHARS: usize = 24_000;

/// A title as one plain line, without its Markdown marks.
pub(in crate::app) fn plain(title: &str) -> String {
    title
        .replace("**", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn state_word(state: ShiftState) -> &'static str {
    match state {
        ShiftState::Armed => "running",
        ShiftState::Ended => "ended",
        ShiftState::Stopped => "stopped",
        ShiftState::NotArmed => "not started",
    }
}

/// When a shift's log says something last happened, as it was written.
pub(super) fn last_seen(shift: &Shift) -> Option<(i64, String)> {
    shift
        .shift_log
        .as_ref()?
        .lines
        .iter()
        .rev()
        .find_map(|line| {
            let (stamp, _) = line.split_once(" \u{b7} ")?;
            // Older logs write the time in UTC.
            let at = parse_stamp(stamp).or_else(|| utc_epoch(stamp))?;
            Some((at, stamp.to_owned()))
        })
}

pub(in crate::app) fn shift_json(project: &Summary, shift: &Shift) -> Value {
    let link = find::shift_path(&project.id, &shift.id);
    let working = shift
        .items
        .iter()
        .find(|i| shift.in_hand.contains(&i.id))
        .filter(|_| shift.gone.is_none())
        .map(|i| plain(&i.title));
    json!({
        "shift": plain(&shift.title), "project": project.name, "state": state_word(shift.standing()),
        // Armed, and whoever worked it is gone.
        "nobodyAtWork": shift.gone.is_some(),
        "itemsDone": shift.count(ItemState::Ticked), "items": shift.items.len(),
        // Of a finished shift, the items whose evidence was asked for and is not there.
        "evidenceMissing": (!shift.evidence_missing.is_empty()).then_some(&shift.evidence_missing),
        "workingOn": working, "lastActivity": last_seen(shift).map(|(_, stamp)| stamp),
        "lastActivityAt": last_seen(shift).map(|(at, _)| utc_text(at)),
        "link": link,
    })
}

fn decision_link(project: &str, id: &str) -> String {
    let page = find::project_path(project);
    find::highlighted(
        &format!("{page}{}", find::DECISIONS_TAB),
        Kind::Decision,
        id,
    )
}

/// One record a filed shift left open: how it stood then, and the link to it in the project now.
pub(super) fn carried_json(project: &Summary, shift: &Shift, carried: &Carried) -> Value {
    let item = shift
        .items
        .iter()
        .find(|i| carried.item_id.as_ref() == Some(&i.id));
    let (tab, kind) = match carried.kind {
        Carry::Item => (find::DRAFTS_TAB, Kind::Draft),
        Carry::Decision => (find::DECISIONS_TAB, Kind::Decision),
        Carry::Snag => (find::FINDINGS_TAB, Kind::Finding),
    };
    let list = format!("{}{tab}", find::project_path(&project.id));
    let link = match &carried.record_id {
        Some(id) => find::highlighted(&list, kind, id),
        None => list,
    };
    json!({
        "was": carried.kind.word(), "title": plain(&carried.reference.title), "item": item.map(|i| i.number),
        "stoodWhenArchived": carried.reference.status, "link": link,
    })
}

pub(super) fn decision_json(project: &Summary, d: &Decision) -> Value {
    json!({
        "decision": plain(&d.title), "project": project.name, "state": d.state.word(),
        "shift": d.shift, "item": plain(d.item_title.as_deref().unwrap_or(&d.item)), "parked": d.created,
        "answer": (!d.answer.is_empty()).then_some(&d.answer),
        "priority": (!d.priority.is_empty()).then_some(&d.priority), "tags": d.tags, "id": d.id, "projectId": project.id,
        "filedWithItsShift": d.archived, "link": decision_link(&project.id, &d.id),
    })
}

pub(in crate::app) fn unreadable(project: &Summary, what: &str, e: impl std::fmt::Debug) -> String {
    format!(
        "the {what} of the project {} cannot be read: {e:?}",
        project.name
    )
}

pub(super) fn draft_json(project: &Summary, d: &drafts::Listed) -> Value {
    let page = format!("{}{}", find::project_path(&project.id), find::DRAFTS_TAB);
    let d = &d.draft;
    json!({
        "draft": plain(&d.title), "kind": d.kind.word(), "project": project.name,
        "state": d.state.word(), "priority": (!d.priority.is_empty()).then_some(&d.priority),
        "tags": d.tags, "waitsFor": d.after, "id": d.id, "projectId": project.id,
        "link": find::highlighted(&page, Kind::Draft, &d.id),
    })
}

pub(in crate::app) fn finding_link(project: &str, id: &str) -> String {
    let page = format!("{}{}", find::project_path(project), find::FINDINGS_TAB);
    find::highlighted(&page, Kind::Finding, id)
}

pub(super) fn finding_json(project: &Summary, f: &findings::Listed) -> Value {
    let found = &f.found;
    json!({
        "finding": plain(&found.finding.title), "seen": plain(&found.finding.evidence),
        "project": project.name, "projectId": project.id, "found": found.finding.day, "id": found.finding.id,
        "shift": found.shift, "item": found.item.as_ref().map(|(_, title)| plain(title)),
        "link": finding_link(&project.id, &found.finding.id),
    })
}

/// The first of a record's text, with a word on it when there is more.
pub(super) fn clipped(markdown: &str) -> String {
    let mut out: String = markdown.chars().take(READ_CHARS).collect();
    if out.len() < markdown.len() {
        out.push_str("\n\n[The record goes on; the person reads all of it at its link.]");
    }
    out
}

/// What a shift uses of the computer, in words: a conversation asks for the figures, not the chart.
pub(super) fn computer_use_json(used: &ComputerUse) -> Value {
    json!({
        "recording": used.recording,
        "now": used.now.as_ref().map(nightshift_infra::computer_use::words),
        "highest": used.highest.map(|figures| figures.to_string()),
        "notes": used.limits.words(),
        "insideSession": used.inside_session(),
    })
}

/// The same for a whole project, with the newest of its shifts.
pub(super) fn project_use_json(project: &Summary, used: &ProjectUse) -> Value {
    let shifts: Vec<Value> = used
        .shifts
        .iter()
        .take(LISTED)
        .map(|shift| {
            json!({
                "shift": plain(&shift.title),
                "now": shift.now.as_ref().map(nightshift_infra::computer_use::words),
                "highest": shift.highest.map(|figures| figures.to_string()),
                "notes": shift.limits.words(),
                "link": find::shift_path(&project.id, &shift.id),
            })
        })
        .collect();
    json!({
        "recording": used.recording,
        "now": used.now.map(|now| now.to_string()),
        "disk": used.disk.to_string(),
        "shifts": shifts,
        "shiftsInAll": used.shifts.len(),
        "shiftsWithNothingRecorded": used.unrecorded,
        "recordedSince": used.since().map(nightshift_infra::computer_use::time),
    })
}
