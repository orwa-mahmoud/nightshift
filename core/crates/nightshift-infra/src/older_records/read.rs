//! What an older planning record belongs to, from what is written in it, in the shifts' own records
//! and in the plans that wait.

use std::collections::BTreeSet;
use std::fs;

use nightshift_domain::inbox;
use nightshift_domain::naming::slug;
use nightshift_domain::punch::shift_name;

use super::shifts::{files_in, ShiftAt};
use super::Owner;
use crate::plan_record::{revision, revisions_in, unnumbered_revision, ACTIONS};
use crate::plans;
use crate::site::Site;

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
    action: String,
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
        .filter_map(|p| crate::plan_record::shift_named(p))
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
            text: fs::read_to_string(w.list(site)).unwrap_or_default(),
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
/// owner may have edited the contract or the gates since, so the items speak for the list.
fn started_by(shift: &ShiftAt, act: &Act) -> bool {
    act.revision.is_empty()
        || at_revision(shift, &act.revision)
        || !shift.list.is_empty()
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
    let plan = waiting.iter().find(|w| w.key == key).or_else(|| {
        waiting
            .iter()
            .find(|w| !key.is_empty() && slug(&shift_name(&w.text)) == key)
    });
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
                why: "more than one shift works from a revision it names".into(),
                shifts: folders(several),
            }
        }
    }
    let alike: Vec<&ShiftAt> = known.iter().filter(|s| s.called(key)).collect();
    if alike.is_empty() {
        return Owner::Open(
            "it names no start, and no shift works from a revision it names".into(),
        );
    }
    Owner::Unsure {
        why: "it names no start, and only its name is that of a shift".into(),
        shifts: folders(&alike),
    }
}

/// The owner of a record whose last start is `acts[last]`.
fn started(acts: &[Act], last: usize, known: &[ShiftAt]) -> Owner {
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
    let unsure = |why: String, of: &[&ShiftAt]| Owner::Unsure {
        why,
        shifts: folders(of),
    };
    let run = acts[last].run.as_deref().unwrap_or("with no name");
    match proven.as_slice() {
        [one] => {
            if !here {
                return unsure(
                    "it names more than one start, and only one of those shifts is in this project"
                        .into(),
                    &proven,
                );
            }
            if let Some(act) = acts[last + 1..]
                .iter()
                .find(|a| a.action != "reviewed" && a.revision != acts[last].revision)
            {
                return unsure(
                    format!(
                        "its plan was {} again at revision {} after shift {run} started",
                        act.action, act.revision
                    ),
                    &proven,
                );
            }
            if let Some((own, older)) = conflict(&one.acts, acts) {
                return unsure(
                    format!(
                        "it says {} at revision {}, and the shift's own record says revision {}",
                        older.action, older.revision, own.revision
                    ),
                    &proven,
                );
            }
            Owner::Shift(one.dir.clone())
        }
        [] if alike.is_empty() => {
            Owner::Open(format!("shift {run}, which started from it, is not in this project"))
        }
        [] => unsure(
            format!(
                "it says shift {run} started at revision {}, and the shift of that name works from another",
                acts[last].revision
            ),
            &alike,
        ),
        several => unsure("more than one shift started from it".into(), several),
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

/// What the notebook's `entry` about `topic` belongs to; `alone` when no other entry is about it.
pub(super) fn entry(
    (text, topic, alone): (&str, &str, bool),
    known: &[ShiftAt],
    waiting: &[Waiting],
) -> Owner {
    let names_plan = |key: &str| plan_places(key).iter().any(|p| names_path(text, p));
    if let Some(w) = waiting.iter().find(|w| names_entry(&w.text, topic)) {
        return Owner::Plan(w.place.clone());
    }
    let captured = text
        .lines()
        .filter_map(|l| l.split_once(CAPTURED))
        .map(|(_, to)| to.trim())
        .next_back()
        .unwrap_or_default();
    let held = revisions_in(text);
    let of = |proof: &dyn Fn(&ShiftAt) -> bool| -> Vec<&ShiftAt> {
        known.iter().filter(|s| proof(s)).collect()
    };
    let proven = of(&|s| {
        names_entry(&s.list, topic)
            || places(s).iter().any(|p| names_path(captured, p))
            || held.iter().any(|r| at_revision(s, r))
    });
    let unsure = |why: &str, shifts: &[&ShiftAt]| Owner::Unsure {
        why: why.to_owned(),
        shifts: folders(shifts),
    };
    // A newer plan may have the file name an earlier one was written to.
    if let Some(w) = waiting.iter().find(|w| names_plan(&w.key)) {
        return if proven.is_empty() {
            Owner::Plan(w.place.clone())
        } else {
            unsure(
                &format!(
                    "a shift names it, and it names the plan that waits in {}",
                    w.place
                ),
                &proven,
            )
        };
    }
    match proven.as_slice() {
        [one] if !alone && names_entry(&one.list, topic) => {
            unsure("the notebook has more than one entry of this name", &proven)
        }
        [one] if !one.finished => Owner::AtWork(one.dir.clone()),
        [one] => Owner::Shift(one.dir.clone()),
        [] => {
            let key = slug(topic);
            let alike = of(&|s| {
                names_plan(s.name())
                    || places(s).iter().any(|p| names_path(text, p))
                    || !key.is_empty() && s.called(&key)
            });
            if alike.is_empty() {
                Owner::Open("no shift or waiting plan names it".into())
            } else {
                unsure(
                    "only a name or a mention ties it to a shift, and no list names it",
                    &alike,
                )
            }
        }
        several => unsure("more than one shift names it", several),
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
