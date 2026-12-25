//! The look-ups that list a kind of record across projects, narrowed as they were asked.

use std::path::Path;

use nightshift_domain::decision::State as Standing;
use nightshift_domain::fits;
use nightshift_domain::shift_records::ShiftState;
use nightshift_infra::clock::recorded_at;
use nightshift_infra::labels;
use nightshift_infra::labels::{Labels, PRIORITIES, TAGS};
use nightshift_infra::process::Processes;
use serde_json::{json, Map, Value};

use super::answers::{
    decision_json, draft_json, finding_json, last_seen, shift_json, state_word, unreadable,
};
use super::{decisions_of, given, shifts, LISTED};
use crate::app::projects::Summary;
use crate::app::{drafts, findings};

/// What asks for the records that carry no priority or no tag.
const NONE_SET: &str = "none";

/// The states a list of shifts can be asked for, as its argument names them.
pub(super) const STATES: [ShiftState; 4] = [
    ShiftState::Armed,
    ShiftState::Ended,
    ShiftState::Stopped,
    ShiftState::NotArmed,
];

/// The states a list of decisions can be asked for; the first when none is asked for.
pub(super) const DECISION_STATES: [&str; 3] = ["open", "answered", "all"];

/// The states a list of drafts can be asked for; the first when none is asked for.
pub(super) const DRAFT_STATES: [&str; 4] = ["open", "planned", "dropped", "all"];

/// The state of `states` the arguments ask for: the first when they name none.
fn state_of<'a>(args: &Map<String, Value>, states: &[&'a str]) -> Result<&'a str, String> {
    let Some(word) = given(args, "state") else {
        return Ok(states[0]);
    };
    states
        .iter()
        .find(|s| **s == word)
        .copied()
        .ok_or_else(|| fits::STATE.refusal(word, states))
}

/// `all` in an answer: the first of them, how many there are, and that the rest can be asked for.
fn listed(name: &str, all: Vec<Value>, missing: &[Value]) -> Value {
    let total = all.len();
    let shown: Vec<Value> = all.into_iter().take(LISTED).collect();
    let mut out = json!({ "total": total });
    if shown.len() < total {
        out["shown"] = json!(shown.len());
        out["note"] =
            json!("Only the first are here; narrow by project, state, priority, tag or words for the rest.");
    }
    out[name] = json!(shown);
    if !missing.is_empty() {
        out["couldNotBeRead"] = json!(missing);
    }
    out
}

/// What each project gives `work`, and the projects that could not be read, each by name: one that
/// is damaged leaves the others answering.
fn across<T>(
    projects: &[Summary],
    work: impl Fn(&Summary) -> Result<Vec<T>, String>,
) -> (Vec<T>, Vec<Value>) {
    let (mut out, mut missing) = (Vec::new(), Vec::new());
    for p in projects {
        match work(p) {
            Ok(found) => out.extend(found),
            Err(why) => missing.push(json!({ "project": p.name, "why": why })),
        }
    }
    (out, missing)
}

/// Whether every word of `asked` is in `said`.
fn says(asked: Option<&str>, said: &str) -> bool {
    let said = said.to_lowercase();
    asked.is_none_or(|w| {
        w.to_lowercase()
            .split_whitespace()
            .all(|w| said.contains(w))
    })
}

pub(super) fn shifts_tool(
    projects: &[Summary],
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let state = match given(args, "state") {
        None => None,
        Some(word) => Some(
            STATES
                .into_iter()
                .find(|s| state_word(*s) == word)
                .ok_or_else(|| fits::STATE.refusal(word, STATES.map(state_word)))?,
        ),
    };
    let processes = Processes::listed_once();
    let (mut out, missing) = across(projects, |p| {
        Ok(shifts(p, &processes)?
            .iter()
            .filter(|r| state.is_none_or(|s| r.standing() == s))
            .filter(|r| says(given(args, "words"), &r.title))
            .map(|r| (last_seen(r).map(|(at, _)| at), shift_json(p, r)))
            .collect())
    });
    out.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    Ok(listed(
        "shifts",
        out.into_iter().map(|(_, r)| r).collect(),
        &missing,
    ))
}

/// Whether a record carries the priority and the tag an answer is narrowed to, each by its key or
/// its name in the project's catalogs; `none` asks for the ones that carry none.
fn carries(
    (priorities, tags): &(Labels, Labels),
    args: &Map<String, Value>,
    priority: &str,
    tagged: &[String],
) -> bool {
    let wants = |labels: &Labels, asked: Option<&str>, has: &dyn Fn(&str) -> bool| {
        asked.is_none_or(|word| {
            if word.eq_ignore_ascii_case(NONE_SET) {
                has("")
            } else {
                has(labels.key_of(word).unwrap_or(word))
            }
        })
    };
    wants(priorities, given(args, "priority"), &|key| priority == key)
        && wants(tags, given(args, "tag"), &|key| {
            if key.is_empty() {
                tagged.is_empty()
            } else {
                tagged.iter().any(|t| t == key)
            }
        })
}

/// Refuses an empty answer whose priority or tag names no label of `projects`: nothing carries it
/// because there is no such label, which is not the same as none being left.
fn known_labels(projects: &[Summary], args: &Map<String, Value>) -> Result<(), String> {
    for (name, asked) in [
        (PRIORITIES, given(args, "priority")),
        (TAGS, given(args, "tag")),
    ] {
        let Some(word) = asked.filter(|word| !word.eq_ignore_ascii_case(NONE_SET)) else {
            continue;
        };
        // A project whose labels cannot be read is named in the answer already.
        let held: Vec<Labels> = projects
            .iter()
            .filter_map(|p| labels_of(p).ok())
            .map(|(priorities, tags)| if name == PRIORITIES { priorities } else { tags })
            .collect();
        if held.iter().any(|labels| labels.key_of(word).is_some()) {
            continue;
        }
        let mut offered: Vec<&str> = Vec::new();
        for key in held.iter().flat_map(Labels::offered) {
            if !offered.contains(&key) {
                offered.push(key);
            }
        }
        if !offered.is_empty() {
            return Err(labels::none_named(name, word, offered));
        }
    }
    Ok(())
}

fn labels_of(project: &Summary) -> Result<(Labels, Labels), String> {
    drafts::labels(Path::new(&project.path)).map_err(|e| unreadable(project, "labels", e))
}

pub(super) fn decisions_tool(
    projects: &[Summary],
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let state = state_of(args, &DECISION_STATES)?;
    let (mut out, missing) = across(projects, |p| {
        let labels = labels_of(p)?;
        Ok(decisions_of(p)?
            .iter()
            .filter(|d| match state {
                "open" => d.state == Standing::Open,
                "answered" => d.state != Standing::Open,
                _ => true,
            })
            .filter(|d| carries(&labels, args, &d.priority, &d.tags))
            .filter(|d| {
                says(
                    given(args, "words"),
                    &format!("{} {} {} {}", d.title, d.text, d.item, d.shift),
                )
            })
            .map(|d| {
                let open = d.state == Standing::Open;
                (
                    (!open, labels.0.rank(&d.priority)),
                    std::cmp::Reverse(recorded_at(&d.created)),
                    decision_json(p, d),
                )
            })
            .collect())
    });
    if out.is_empty() {
        known_labels(projects, args)?;
    }
    out.sort_by_key(|(rank, at, _)| (*rank, *at));
    Ok(listed(
        "decisions",
        out.into_iter().map(|(_, _, d)| d).collect(),
        &missing,
    ))
}

/// The drafts and ideas of `projects`, the most urgent first in each.
pub(super) fn drafts_tool(
    projects: &[Summary],
    args: &Map<String, Value>,
) -> Result<Value, String> {
    let state = state_of(args, &DRAFT_STATES)?;
    let (out, missing) = across(projects, |p| {
        let labels = labels_of(p)?;
        let waiting =
            drafts::waiting(Path::new(&p.path)).map_err(|e| unreadable(p, "drafts", e))?;
        Ok(waiting
            .drafts
            .iter()
            .filter(|d| state == "all" || d.draft.state.word() == state)
            .filter(|d| carries(&labels, args, &d.draft.priority, &d.draft.tags))
            .filter(|d| {
                let d = &d.draft;
                says(given(args, "words"), &format!("{} {}", d.title, d.body))
            })
            .map(|d| draft_json(p, d))
            .collect())
    });
    if out.is_empty() {
        known_labels(projects, args)?;
    }
    Ok(listed("drafts", out, &missing))
}

/// The findings the snag logs of `projects` leave open, the newest shift's first in each.
pub(super) fn findings_tool(projects: &[Summary], args: &Map<String, Value>) -> Value {
    let processes = Processes::listed_once();
    let (out, missing) = across(projects, |p| {
        let open = findings::open_asking(Path::new(&p.path), &processes)
            .map_err(|e| unreadable(p, "snag logs", e))?;
        Ok(open
            .iter()
            .filter(|f| {
                let f = &f.found;
                let item = f.item.as_ref().map_or("", |(_, title)| title.as_str());
                says(
                    given(args, "words"),
                    &format!(
                        "{} {} {} {item}",
                        f.finding.title, f.finding.evidence, f.shift
                    ),
                )
            })
            .map(|f| finding_json(p, f))
            .collect())
    });
    listed("findings", out, &missing)
}
