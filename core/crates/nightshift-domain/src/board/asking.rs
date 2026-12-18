//! What the board asks a model about a proposal and how its answer reads, and how an accepted proposal is written into the plan's text.

use std::fmt::Write as _;

use super::{plan_records, Proposal, Replace, Scope, Stage};

/// The closing line an answer ends with to say whether the proposal holds as it stands.
pub const STANCE_LINE: &str = "Holds:";

/// Whether an answer holds the proposal, from its closing line: `Holds: yes` or `Holds: no`.
#[must_use]
pub fn stance(answer: &str) -> Option<bool> {
    let last = answer.lines().rev().find(|l| !l.trim().is_empty())?;
    let said = last
        .trim()
        .trim_matches(['`', '*'])
        .strip_prefix(STANCE_LINE)?
        .trim()
        .trim_matches(['`', '.', '*'])
        .to_ascii_lowercase();
    match said.as_str() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// What participants are asked at one stage about one revision of a proposal.
#[must_use]
pub fn ask(stage: Stage, p: &Proposal, plan_revision: Option<&str>, independent: bool) -> String {
    let what = match stage {
        Stage::Propose => "Propose how this should go into the plan: what to add, change or leave out, with evidence from the repository.",
        Stage::Review => "Review this proposal against the plan and the repository: what holds, and what is wrong or missing.",
        Stage::Challenge => "Challenge this proposal: find what is wrong, missing, contradictory or unproven in it, with evidence from the repository.",
        Stage::Revise => "Revise this proposal: give the whole revised text, then say what you changed and why.",
        Stage::Approve => "Say whether this proposal should go into the plan as it stands, and why.",
        Stage::Verify => "Verify the saved plan against this proposal: read the plan, and say what was put in, what was missed and what contradicts it.",
        Stage::Sequence => "Propose the order the plan's open items should run in, the reason for each place, and the items that can run in parallel.",
        Stage::Dispatch => "Say whether the plan is ready to start as it stands, and what would stop it.",
    };
    let mut out = String::from(what);
    if p.scope == Scope::Plan {
        out.push_str(" Weigh the whole plan against the owner's goals: missing work, contradictions, arbitrary restrictions, architecture, dependencies, work that can run in parallel, and evidence.");
    }
    if independent {
        out.push_str(
            " Give your own answer: you will see the others' after everyone has answered.",
        );
    }
    let latest = p.latest();
    put!(
        out,
        "\n\nProposal \"{}\" ({}{}), revision {}",
        p.title,
        p.scope.key(),
        p.target
            .as_deref()
            .map_or_else(String::new, |t| format!(" on {t}")),
        latest.map_or(0, |r| r.number)
    );
    if let Some(rev) = plan_revision {
        put!(out, ", with the plan at revision {rev}");
    }
    put!(
        out,
        ":\n\n{}\n\nEnd with one line: `{STANCE_LINE} yes` if it holds as it stands, or `{STANCE_LINE} no`.",
        latest.map_or("", |r| r.text.trim())
    );
    out
}

/// The lines that mark one find and replace block in a section or plan proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Markers {
    pub find: String,
    pub replace: String,
    pub end: String,
}

/// The find and replace blocks a section or plan proposal's text holds, in order; text outside
/// them is the proposal's own explanation.
///
/// # Errors
/// No block, or one that is not closed.
pub fn edits_of(text: &str, markers: &Markers) -> Result<Vec<Replace>, String> {
    enum In {
        Out,
        Find(Vec<String>),
        Replace(Vec<String>, Vec<String>),
    }
    let mut out = Vec::new();
    let mut at = In::Out;
    for line in text.lines() {
        let mark = line.trim_end();
        at = match at {
            In::Out if mark == markers.find => In::Find(Vec::new()),
            In::Out => In::Out,
            In::Find(find) if mark == markers.replace => In::Replace(find, Vec::new()),
            In::Find(mut find) => {
                find.push(line.to_owned());
                In::Find(find)
            }
            In::Replace(find, with) if mark == markers.end => {
                out.push(Replace {
                    find: find.join("\n"),
                    replace: with.join("\n"),
                });
                In::Out
            }
            In::Replace(find, mut with) => {
                with.push(line.to_owned());
                In::Replace(find, with)
            }
        };
    }
    if !matches!(at, In::Out) {
        return Err(format!(
            "a block opened with {} is not closed with {}",
            markers.find, markers.end
        ));
    }
    if out.is_empty() {
        return Err(format!(
            "a section or plan proposal holds its changes as blocks: {}, the text to find, {}, what it becomes, {}",
            markers.find, markers.replace, markers.end
        ));
    }
    Ok(out)
}

/// The item block an accepted idea becomes: its title as an item line carrying `id`, numbered
/// after the plan's `count` items, and its text under it. A text that is an item block already
/// keeps its own line and gets the id when it has none.
#[must_use]
pub fn idea_item(title: &str, text: &str, count: usize, id: &str) -> String {
    let text = text.trim_end();
    let first = text.lines().next().unwrap_or("");
    if crate::punch::box_state(first).is_some() {
        let mut out = String::new();
        for (i, line) in text.lines().enumerate() {
            if i == 0 && crate::punch::item_id(line).is_empty() {
                put!(out, "{} <!-- id: {id} -->\n", line.trim_end());
            } else {
                put!(out, "{line}\n");
            }
        }
        return out;
    }
    let title = title.trim();
    let stop = if title.ends_with(['.', '?', '!']) {
        ""
    } else {
        "."
    };
    let mut out = format!("- [ ] **{}. {title}{stop}** <!-- id: {id} -->\n", count + 1);
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let t = line.trim_start();
        if line.starts_with([' ', '\t']) || t.starts_with("- ") {
            put!(out, "  {}\n", line.trim_end());
        } else {
            put!(out, "  - {}\n", t.trim_end());
        }
    }
    out
}

/// The plan with the proposal's latest revision in it: an idea as a new item `id` at the end of
/// `## Items`, a section or plan proposal as its find and replace blocks made in order. Every item
/// already there keeps its line, its id and its fields.
///
/// # Errors
/// A proposal with no text, blocks that cannot be read, or one whose text is not in the plan
/// exactly once.
pub fn into_plan(plan: &str, p: &Proposal, id: &str, markers: &Markers) -> Result<String, String> {
    let text = p.latest().map_or("", |r| r.text.as_str());
    match p.scope {
        Scope::Idea => {
            let count = plan_records::plan("", plan, None).items.len();
            Ok(crate::plan::insert_items(
                plan,
                &idea_item(&p.title, text, count, id),
            ))
        }
        Scope::Section | Scope::Plan => {
            let edits = edits_of(text, markers)?;
            crate::council::apply_edits(plan, &edits)
        }
    }
}

/// What of an accepted proposal the plan no longer holds: for an idea, its item when the item is
/// gone; for a section or plan proposal, each replacement that is not in the plan. Empty when the
/// saved plan holds all of it.
#[must_use]
pub fn missing_from(plan: &str, p: &Proposal, markers: &Markers) -> Vec<String> {
    match p.scope {
        Scope::Idea => {
            let held = p
                .item
                .as_ref()
                .is_some_and(|id| crate::punch::item_ids(plan).contains(id));
            if held {
                Vec::new()
            } else {
                vec![p.title.clone()]
            }
        }
        Scope::Section | Scope::Plan => {
            let text = p.latest().map_or("", |r| r.text.as_str());
            edits_of(text, markers)
                .unwrap_or_default()
                .into_iter()
                .filter(|e| !e.replace.trim().is_empty() && !plan.contains(&e.replace))
                .map(|e| e.replace.lines().next().unwrap_or("").trim().to_owned())
                .collect()
        }
    }
}
