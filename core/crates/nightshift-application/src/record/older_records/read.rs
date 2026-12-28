//! What an older planning record belongs to, from what is written in it, in the shifts' own records
//! and in the plans that wait.

use crate::record::said::{said, Said};
use crate::system::fs;
use std::collections::BTreeSet;

use nightshift_domain::inbox;
use nightshift_domain::naming::keys;
use nightshift_domain::punch::{items, shift_name};

use super::shifts::{files_in, ShiftAt};
use super::Owner;
use crate::filing::archive_files::PLAN_RECORD_CLOSED;
use crate::planning::plan_record::{revision, revisions_in, unnumbered_revision, ACTIONS};
use crate::planning::plans;
use crate::project::site::Site;

/// What opens the line of a plan that names its entry in the notebook, and the notebook's name.
const RECORD_LINE: &str = "Record:";
const NOTEBOOK: &str = "plan-record.md";
/// What follows the topic on that line when more is said.
const AFTER_TOPIC: [&str; 4] = [";", ".", ",", " ("];
/// The disposition that names the file a discussed plan was written to.
const CAPTURED: &str = " · captured: ";

/// One action line of a plan record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Act {
    pub(super) action: String,
    revision: String,
    /// The shift it names.
    pub(super) run: Option<String>,
    /// Everything on the line but the revision: who did it, when, and the rest.
    rest: String,
}

/// The action lines of a plan record, in its order.
pub(super) fn acts(text: &str) -> Vec<Act> {
    text.lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.trim_end().strip_prefix("- ")?.split(" · ").collect();
            let action = parts.first().filter(|a| ACTIONS.contains(a))?;
            let value = |lead: &str| {
                let mut found = parts.iter().filter_map(|p| p.strip_prefix(lead));
                found
                    .next_back()
                    .filter(|v| !v.is_empty())
                    .map(str::to_owned)
            };
            let rest: Vec<&str> = parts
                .iter()
                .filter(|p| !p.starts_with("revision "))
                .copied()
                .collect();
            Some(Act {
                action: (*action).to_owned(),
                revision: value("revision ").unwrap_or_default(),
                run: named(&parts),
                rest: rest.join(" · "),
            })
        })
        .collect()
}

/// The shift the parts of an action line name.
fn named(parts: &[&str]) -> Option<String> {
    parts
        .iter()
        .filter_map(|p| crate::planning::plan_record::shift_named(p))
        .next_back()
        .filter(|shift| !shift.is_empty())
        .map(str::to_owned)
}

/// A plan that waits to be started.
pub(super) struct Waiting {
    key: String,
    /// Its folder or file, as a message names it.
    place: String,
    text: String,
}

/// Every plan that waits: the ones in folders of their own, and the ones an earlier layout staged
/// as files, but for a copy of the very plan one of `known` started from.
pub(super) fn waiting(site: &Site, known: &[ShiftAt]) -> Vec<Waiting> {
    let mut out: Vec<Waiting> = plans::waiting(site)
        .into_iter()
        .map(|w| Waiting {
            text: crate::shift::punch_file::read(&w.list(site)).unwrap_or_default(),
            place: super::plan_name(site, &w.key),
            key: w.key,
        })
        .collect();
    let started: BTreeSet<String> = known.iter().map(|s| unnumbered_revision(&s.list)).collect();
    let staged = site
        .table()
        .rows()
        .iter()
        .filter(|r| r.key == "plans" && r.path.contains('/'));
    for row in staged {
        let dir = site.state().root().join(&row.path);
        for name in files_in(&dir, ".md") {
            let text = fs::read_to_string(dir.join(&name)).unwrap_or_default();
            if !started.contains(&unnumbered_revision(&text)) {
                out.push(Waiting {
                    key: name.trim_end_matches(".md").to_owned(),
                    place: format!("{}/{name}", row.path),
                    text,
                });
            }
        }
    }
    out
}

/// The folders of `shifts`, each once.
fn folders(shifts: &[&ShiftAt]) -> Vec<String> {
    shifts.iter().map(|s| s.dir.clone()).collect()
}

/// The items part of a revision.
fn items_of(revision: &str) -> &str {
    revision.rsplit('.').next().unwrap_or_default()
}

/// Whether the shift works from a plan at `revision`, whatever it is called.
fn at_revision(shift: &ShiftAt, at: &str) -> bool {
    !at.is_empty()
        && (shift
            .acts
            .iter()
            .any(|a| a.action == "started" && a.revision == at)
            || !shift.list.is_empty()
                && [revision(&shift.list), unnumbered_revision(&shift.list)]
                    .iter()
                    .any(|r| r == at))
}

/// Whether the shift called as the start `act` names it works from the plan that start had. The
/// owner may have edited the contract or the gates since, so the items speak for the list. A start
/// that names no revision has only a name to tell its shift by, which proves nothing.
fn started_by(shift: &ShiftAt, act: &Act) -> bool {
    at_revision(shift, &act.revision)
        || !act.revision.is_empty()
            && !items(&shift.list).is_empty()
            && [revision(&shift.list), unnumbered_revision(&shift.list)]
                .iter()
                .any(|r| items_of(r) == items_of(&act.revision))
}

/// An action both records hold at different revisions.
fn conflict<'a>(own: &'a [Act], older: &'a [Act]) -> Option<(&'a Act, &'a Act)> {
    let differ = |a: &Act, b: &Act| {
        let same = a.rest == b.rest || a.action == "started" && a.run.is_some() && a.run == b.run;
        a.action == b.action
            && same
            && !a.revision.is_empty()
            && !b.revision.is_empty()
            && a.revision != b.revision
    };
    own.iter()
        .find_map(|a| older.iter().find(|b| differ(a, b)).map(|b| (a, b)))
}

/// What the record of the plan `key` belongs to.
pub(super) fn record(key: &str, text: &str, known: &[ShiftAt], waiting: &[Waiting]) -> Owner {
    let acts = acts(text);
    let held = revisions_in(text);
    let titled = |w: &&Waiting| keys(&shift_name(&w.text)).iter().any(|k| k == key);
    let plan = waiting
        .iter()
        .find(|w| w.key == key)
        .or_else(|| waiting.iter().find(titled));
    let plan_is = |w: &Waiting| Owner::Plan(w.place.clone());
    // The plan that waits is the one this record tells of when the record names its revision.
    if let Some(w) = plan.filter(|w| {
        held.contains(&revision(&w.text)) || held.contains(&unnumbered_revision(&w.text))
    }) {
        return plan_is(w);
    }
    let owner = match acts.iter().rposition(|a| a.action == "started") {
        None => never_started(key, &held, known),
        Some(last) => started(&acts, last, known),
    };
    // A plan of the same name is a newer one only when the record is a shift's beyond doubt.
    match (plan, &owner) {
        (Some(w), Owner::Unsure { .. } | Owner::Open(_)) => plan_is(w),
        (Some(w), Owner::Shift(_)) if held.is_empty() => plan_is(w),
        _ => owner,
    }
}

/// The owner of a record that names no start: the shift that works from a revision it names.
fn never_started(key: &str, held: &BTreeSet<String>, known: &[ShiftAt]) -> Owner {
    let found: Vec<&ShiftAt> = known
        .iter()
        .filter(|s| held.iter().any(|r| at_revision(s, r)))
        .collect();
    match found.as_slice() {
        [one] => return Owner::Shift(one.dir.clone()),
        [] => {}
        several => {
            return Owner::Unsure {
                why: said!(
                    "revisionOfSeveral",
                    "more than one shift works from a revision it names"
                ),
                shifts: folders(several),
            }
        }
    }
    let alike: Vec<&ShiftAt> = known.iter().filter(|s| s.called(key)).collect();
    if alike.is_empty() {
        return Owner::Open(said!(
            "namesNoStart",
            "it names no start, and no shift works from a revision it names"
        ));
    }
    Owner::Unsure {
        why: said!(
            "onlyItsName",
            "it names no start, and only its name is that of a shift"
        ),
        shifts: folders(&alike),
    }
}

/// The name a start gives its shift, as a sentence names it.
fn run_of(act: &Act) -> Said {
    act.run.as_deref().map_or_else(
        || said!("shiftWithNoName", "with no name"),
        |run| said!("shiftNamed", "{shift}", shift = run),
    )
}

/// What a start that names no revision says of itself.
fn no_revision(act: &Act) -> Said {
    said!(
        "namesNoRevision",
        "it names no revision shift {shift} started from",
        shift = run_of(act)
    )
}

/// The shifts that the starts in `acts` prove, those that only have a name they give, and whether
/// every start has a shift among `known`.
fn starts<'a>(acts: &[Act], known: &'a [ShiftAt]) -> (Vec<&'a ShiftAt>, Vec<&'a ShiftAt>, bool) {
    let mut proven: Vec<&ShiftAt> = Vec::new();
    let mut alike: Vec<&ShiftAt> = Vec::new();
    let mut here = true;
    for act in acts.iter().filter(|a| a.action == "started") {
        let run = act.run.as_deref().unwrap_or_default();
        let called: Vec<&ShiftAt> = known.iter().filter(|s| s.called(run)).collect();
        let mut by: Vec<&ShiftAt> = called
            .iter()
            .filter(|s| started_by(s, act))
            .copied()
            .collect();
        if by.is_empty() {
            // Its folder may be named for a date and its title changed; the revision still tells.
            by.extend(known.iter().filter(|s| at_revision(s, &act.revision)));
        }
        here &= !by.is_empty();
        for (from, to) in [(by, &mut proven), (called, &mut alike)] {
            for shift in from {
                if !to.iter().any(|s| s.dir == shift.dir) {
                    to.push(shift);
                }
            }
        }
    }
    (proven, alike, here)
}

/// The owner of a record whose last start is `acts[last]`.
fn started(acts: &[Act], last: usize, known: &[ShiftAt]) -> Owner {
    let (proven, alike, here) = starts(acts, known);
    let unsure = |why: Said, of: &[&ShiftAt]| Owner::Unsure {
        why,
        shifts: folders(of),
    };
    let run = run_of(&acts[last]);
    match proven.as_slice() {
        [one] => {
            if let Some(act) = acts
                .iter()
                .find(|a| a.action == "started" && a.revision.is_empty())
            {
                return unsure(
                    said!(
                        "onlyAName",
                        "{start}, only a name",
                        start = no_revision(act)
                    ),
                    &proven,
                );
            }
            if !here {
                return unsure(
                    said!(
                        "oneStartHere",
                        "it names more than one start, and only one of those shifts is in this project"
                    ),
                    &proven,
                );
            }
            if let Some(act) = acts[last + 1..]
                .iter()
                .find(|a| a.action != "reviewed" && a.revision != acts[last].revision)
            {
                return unsure(
                    said!(
                        "plannedAgain",
                        "its plan was {action} again at revision {revision} after shift {shift} started",
                        action = act.action,
                        revision = act.revision,
                        shift = run
                    ),
                    &proven,
                );
            }
            if let Some((own, older)) = conflict(&one.acts, acts) {
                return unsure(
                    said!(
                        "revisionsDiffer",
                        "it says {action} at revision {revision}, and the shift's own record says revision {own}",
                        action = older.action,
                        revision = older.revision,
                        own = own.revision
                    ),
                    &proven,
                );
            }
            Owner::Shift(one.dir.clone())
        }
        [] if alike.is_empty() => {
            Owner::Open(said!(
                "startedElsewhere",
                "shift {shift}, which started from it, is not in this project",
                shift = run
            ))
        }
        [] if acts[last].revision.is_empty() => unsure(
            said!(
                "onlyTheName",
                "{start}, and only the name is that of a shift",
                start = no_revision(&acts[last])
            ),
            &alike,
        ),
        [] => unsure(
            said!(
                "otherRevision",
                "it says shift {shift} started at revision {revision}, and the shift of that name works from another",
                shift = run,
                revision = acts[last].revision
            ),
            &alike,
        ),
        several => unsure(
            said!("startedSeveral", "more than one shift started from it"),
            several,
        ),
    }
}

/// What an entry of the notebook is about: its first words, without their emphasis.
pub(super) fn topic(entry: &str) -> String {
    let key = inbox::key(entry);
    let words: Vec<&str> = key.split_whitespace().collect();
    words.join(" ").trim_matches('*').trim().to_owned()
}

/// Whether the list `text` names the notebook's entry about `topic` as its record.
fn names_entry(text: &str, topic: &str) -> bool {
    !topic.is_empty()
        && text.lines().any(|line| {
            let Some(said) = line.trim().strip_prefix(RECORD_LINE) else {
                return false;
            };
            let Some((file, about)) = said.split_once(" — ") else {
                return false;
            };
            file.contains(NOTEBOOK)
                && about.trim().strip_prefix(topic).is_some_and(|rest| {
                    rest.is_empty() || AFTER_TOPIC.iter().any(|end| rest.starts_with(end))
                })
        })
}

/// Whether `text` names the path `path`, whole or with more under it.
fn names_path(text: &str, path: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    text.match_indices(path).any(|(at, _)| {
        let (before, after) = (&text[..at], &text[at + path.len()..]);
        !before.ends_with(part) && !after.starts_with(part)
    })
}

/// The paths a live shift had or has, in the folders of every layout.
fn places(shift: &ShiftAt) -> Vec<String> {
    use nightshift_domain::layout::{LAYOUT_3_SHIFTS_FOLDER, SHIFTS_FOLDER};
    let name = shift.name();
    vec![
        shift.dir.clone(),
        format!("{LAYOUT_3_SHIFTS_FOLDER}/{name}"),
        format!("{SHIFTS_FOLDER}/{name}"),
    ]
}

/// The paths the plan `key` had or has.
fn plan_places(key: &str) -> [String; 2] {
    [format!("plans/{key}.md"), format!("plans/{key}")]
}

/// Every revision the notebook's `entry` names, on any of its lines.
fn revisions_named(entry: &str) -> BTreeSet<String> {
    let lines: Vec<&str> = entry.lines().map(str::trim_start).collect();
    revisions_in(&lines.join("\n"))
}

/// What the notebook's entry `text` about `topic` belongs to. Only what it says itself proves it a
/// shift's: a revision that shift works from, or the shift's filed folder as what it was captured to.
/// A topic a list names, a title or the name of a folder may be another's. An entry nobody closed is
/// a discussion that goes on, whatever it names.
pub(super) fn entry((text, topic): (&str, &str), known: &[ShiftAt], waiting: &[Waiting]) -> Owner {
    let names_plan = |key: &str| plan_places(key).iter().any(|p| names_path(text, p));
    let held = revisions_named(text);
    let at_held =
        |list: &str| held.contains(&revision(list)) || held.contains(&unnumbered_revision(list));
    if let Some(w) = waiting
        .iter()
        .find(|w| names_entry(&w.text, topic) || !w.text.is_empty() && at_held(&w.text))
    {
        return Owner::Plan(w.place.clone());
    }
    let captured = text
        .lines()
        .filter_map(|l| l.split_once(CAPTURED))
        .map(|(_, to)| to.trim())
        .next_back()
        .unwrap_or_default();
    let of = |tie: &dyn Fn(&ShiftAt) -> bool| -> Vec<&ShiftAt> {
        known.iter().filter(|s| tie(s)).collect()
    };
    let proven = of(&|s| {
        // A live folder's name may be a later shift's; a filed one is that shift's alone.
        s.filed && names_path(captured, &s.dir) || held.iter().any(|r| at_revision(s, r))
    });
    let unsure = |why: Said, shifts: &[&ShiftAt]| Owner::Unsure {
        why,
        shifts: folders(shifts),
    };
    // A newer plan may have the file name an earlier one was written to, which what is proven tells.
    if let Some(w) = waiting
        .iter()
        .find(|w| proven.is_empty() && names_plan(&w.key))
    {
        return Owner::Plan(w.place.clone());
    }
    let keys = keys(topic);
    let ties = if proven.is_empty() {
        of(&|s| {
            names_entry(&s.list, topic)
                || names_plan(s.name())
                || places(s).iter().any(|p| names_path(text, p))
                || keys.iter().any(|key| s.called(key))
        })
    } else {
        proven.clone()
    };
    match ties.as_slice() {
        [] => Owner::Open(said!("namedByNone", "no shift or waiting plan names it")),
        [one] if !one.finished => Owner::AtWork(one.dir.clone()),
        _ if !inbox::handled(text, PLAN_RECORD_CLOSED) => unsure(
            said!(
                "stillOpen",
                "it is still open, so it may go on after the shift it names"
            ),
            &ties,
        ),
        [one] if !proven.is_empty() => Owner::Shift(one.dir.clone()),
        _ if !proven.is_empty() => unsure(
            said!("severalAtIt", "more than one shift is at what it names"),
            &ties,
        ),
        _ => unsure(
            said!(
                "onlyATopic",
                "only a topic, a name or a mention ties it to a shift"
            ),
            &ties,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_names_its_entry_by_the_whole_topic() {
        let list =
            "## Plan\n\nRecord: `staging/plan-record.md` — Word tools; see also the thread\n";
        assert!(names_entry(list, "Word tools"));
        assert!(!names_entry(list, "Word"));
        assert!(!names_entry(
            "Record: `notes.md` — Word tools\n",
            "Word tools"
        ));
    }

    #[test]
    fn a_path_is_named_whole() {
        assert!(names_path("see `runs/night/punch-list.md`", "runs/night"));
        assert!(names_path("[it](../shifts/night)", "shifts/night"));
        assert!(!names_path("runs/night-2/punch-list.md", "runs/night"));
        assert!(!names_path("dry-runs/night", "runs/night"));
    }
}
