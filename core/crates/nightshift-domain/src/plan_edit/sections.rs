//! The sections of a plan beside its items: reading one, writing one, and what a plan still lacks.

use std::ops::Range;

use super::item_body::{parts, tells, Parts, LIST_ONLY};
use super::{called, heading, Refused, ITEMS};
use crate::own_parts::{guarded, is_own, marked, unguarded, unmarked};
use crate::{item_order, plan_records, shift_choices};

/// What a plan says instead of its gates when it has none.
pub const NO_GATES: &str = "_None configured._";

/// The heading of the contract's gates.
pub const GATES: &str = "Gates";

/// Whether the line is the heading `name`.
fn is_heading(line: &str, name: &str) -> bool {
    heading(line).is_some_and(|h| h.eq_ignore_ascii_case(name))
}

/// Where the section `name` of the contract is: its heading's line and the lines under it. The
/// section about the shift itself is found under its earlier heading too.
pub(crate) fn section_at(lines: &[String], name: &str) -> Option<Range<usize>> {
    let at = |name: &str| lines.iter().position(|l| is_heading(l, name));
    let start = at(name).or_else(|| {
        name.eq_ignore_ascii_case(shift_choices::HEADING)
            .then(|| at(shift_choices::EARLIER_HEADING))?
    })?;
    let end = lines[start + 1..]
        .iter()
        .position(|l| l.starts_with("## "))
        .map_or(lines.len(), |n| start + 1 + n);
    Some(start..end)
}

/// Write `to` over the words of the section at `range`; whether it had any.
fn words_replaced(all: &mut Vec<String>, range: Range<usize>, name: &str, to: &str) -> bool {
    // The words alone are written over, so the space around them stays.
    let words = range.start + 1..range.end;
    let first = words.clone().find(|at| !all[*at].trim().is_empty());
    let last = words.rev().find(|at| !all[*at].trim().is_empty());
    if let (Some(first), Some(last)) = (first, last) {
        let now = all[first..=last].join("\n");
        if now.trim() != to.trim() {
            all.splice(first..=last, to.trim().lines().map(str::to_owned));
        }
        if !is_heading(&all[range.start], name) {
            all[range.start] = format!("## {name}");
        }
        return true;
    }
    false
}

/// A heading a section can take: one line.
fn heading_ok(name: &str) -> Result<&str, Refused> {
    let name = name.trim();
    if name.is_empty() || name.contains('\n') {
        return Err(Refused::Invalid(
            "a section needs a heading on one line".into(),
        ));
    }
    Ok(name)
}

/// Whether a line is the contract's title.
fn is_title(line: &str) -> bool {
    line.starts_with("# ")
}

/// Whether a line opens another section of the contract.
fn opens_section(line: &str) -> bool {
    heading(line).is_some() || is_title(line)
}

/// The contract with `to` as the person's own words under the heading `name`, whatever it is called.
pub(super) fn words(text: &str, name: &str, to: &str) -> Result<String, Refused> {
    section(text, &marked(name), &guarded(to))
}

/// The list with `to` under the heading `name`.
pub(super) fn section(text: &str, name: &str, to: &str) -> Result<String, Refused> {
    let name = heading_ok(name)?;
    if to.lines().any(opens_section) {
        return Err(Refused::Invalid(
            "the text of a section cannot open another one with # or ##; add that as a section of its own".into(),
        ));
    }
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut block: Vec<String> = Vec::new();
    if !to.trim().is_empty() {
        block.extend([format!("## {name}"), String::new()]);
        block.extend(to.trim().lines().map(str::to_owned));
        block.push(String::new());
    }
    if let Some(range) = section_at(&all, name).filter(|_| !block.is_empty()) {
        if words_replaced(&mut all, range, name, to) {
            return Ok(all.join("\n") + "\n");
        }
    }
    if let Some(range) = section_at(&all, name) {
        let there = &all[range.start];
        if let Some(first) = block.first_mut().filter(|_| is_heading(there, name)) {
            first.clone_from(there);
        }
        all.splice(range, block);
    } else if !block.is_empty() {
        // A section of the contract goes before who works and the gates, which go before the items.
        let after: &[&str] = if name == shift_choices::HEADING {
            &[GATES, ITEMS]
        } else {
            &[shift_choices::HEADING, GATES, ITEMS]
        };
        let at = after
            .iter()
            .filter_map(|name| section_at(&all, name))
            .map(|r| r.start)
            .min()
            .unwrap_or(all.len());
        all.splice(at..at, block);
    }
    Ok(all.join("\n") + "\n")
}

/// The person's own words under one heading of the contract, trimmed; `None` when the contract has no
/// such section.
#[must_use]
pub fn words_text(text: &str, name: &str) -> Option<String> {
    section_text(text, &marked(name)).map(|said| unguarded(&said))
}

/// The text under one heading of the list, trimmed; `None` when it has no such section. Under
/// [`GATES`] and the heading about the shift it is Nightshift's part, never the contract's.
#[must_use]
pub fn section_text(text: &str, name: &str) -> Option<String> {
    let all: Vec<String> = text.lines().map(str::to_owned).collect();
    section_at(&all, name).map(|r| all[r.start + 1..r.end].join("\n").trim().to_owned())
}

/// The headings above the items, in order.
fn headings(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map_while(|l| (heading(l) != Some(ITEMS)).then_some(l))
        .filter_map(heading)
}

/// The headings of the contract, in order: the person's own, without the gates and who works.
#[must_use]
pub fn section_names(text: &str) -> Vec<String> {
    headings(text)
        .filter(|name| !is_own(name))
        .map(|name| unmarked(name).to_owned())
        .collect()
}

/// The headings of the parts of the list that Nightshift works by, those it has.
#[must_use]
pub fn own_names(text: &str) -> Vec<String> {
    headings(text)
        .filter(|name| is_own(name))
        .map(str::to_owned)
        .collect()
}

/// Where the opening of the contract is: the lines under its title, up to its first section.
fn opening_at(all: &[String]) -> Range<usize> {
    let end = all
        .iter()
        .position(|l| heading(l).is_some())
        .unwrap_or(all.len());
    let start = all[..end]
        .iter()
        .position(|l| is_title(l))
        .map_or(0, |at| at + 1);
    start..end
}

/// The words of the contract under its title and above its first section, trimmed.
#[must_use]
pub fn opening_text(text: &str) -> String {
    let all: Vec<String> = text.lines().map(str::to_owned).collect();
    unguarded(all[opening_at(&all)].join("\n").trim())
}

/// The contract with the words under its title, above its first section, as `to`.
pub(super) fn opening(text: &str, to: &str) -> Result<String, Refused> {
    if to.lines().any(opens_section) {
        return Err(Refused::Invalid(
            "a line of the opening cannot start with # or ##; add a section of its own".into(),
        ));
    }
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    let range = opening_at(&all);
    let mut block: Vec<String> = Vec::new();
    if !to.trim().is_empty() {
        if range.start > 0 {
            block.push(String::new());
        }
        block.extend(guarded(to.trim()).lines().map(str::to_owned));
    }
    if range.end < all.len() && (range.start > 0 || !block.is_empty()) {
        block.push(String::new());
    }
    all.splice(range, block);
    Ok(all.join("\n") + "\n")
}

/// The contract with the section `name` under the heading `to`.
pub(super) fn rename_section(text: &str, name: &str, to: &str) -> Result<String, Refused> {
    let from = marked(heading_ok(name)?);
    let named = marked(heading_ok(to)?);
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    let range = section_at(&all, &from)
        .ok_or_else(|| Refused::Invalid(format!("the plan has no section called {name}")))?;
    if !from.eq_ignore_ascii_case(&named)
        && section_at(&all, &named).is_some_and(|held| held != range)
    {
        return Err(Refused::Invalid(format!(
            "the plan already has a section called {to}"
        )));
    }
    all[range.start] = format!("## {named}");
    Ok(all.join("\n") + "\n")
}

/// Where each section above the items is, in order.
fn contract_ranges(all: &[String]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < all.len() {
        if heading(&all[at]) == Some(ITEMS) {
            break;
        }
        let start = at;
        at += 1;
        if heading(&all[start]).is_some() {
            while at < all.len() && heading(&all[at]).is_none() {
                at += 1;
            }
            out.push(start..at);
        }
    }
    out
}

/// The contract with the section `name` at `place`, counted from 1 among its sections.
pub(super) fn move_section(text: &str, name: &str, place: usize) -> Result<String, Refused> {
    let from = marked(heading_ok(name)?);
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    let ranges = contract_ranges(&all);
    // The gates and who works stay where they are; only the person's own sections change places.
    let words: Vec<usize> = (0..ranges.len())
        .filter(|&n| heading(&all[ranges[n].start]).is_some_and(|name| !is_own(name)))
        .collect();
    let at = words
        .iter()
        .position(|&n| is_heading(&all[ranges[n].start], &from))
        .ok_or_else(|| Refused::Invalid(format!("the plan has no section called {name}")))?;
    let mut moved = words.clone();
    let one = moved.remove(at);
    moved.insert(place.saturating_sub(1).min(moved.len()), one);
    let mut order: Vec<usize> = (0..ranges.len()).collect();
    for (slot, section) in words.into_iter().zip(moved) {
        order[slot] = section;
    }
    let first = ranges.first().map_or(all.len(), |range| range.start);
    let last = ranges.last().map_or(first, |range| range.end);
    let mut next = all[..first].to_vec();
    for &from in &order {
        // The last section of a file ends in no empty line, which it needs before another one.
        if next.last().is_some_and(|line| !line.trim().is_empty()) {
            next.push(String::new());
        }
        next.extend_from_slice(&all[ranges[from].clone()]);
    }
    next.extend_from_slice(&all[last..]);
    all = next;
    Ok(all.join("\n") + "\n")
}

pub(super) fn gates(text: &str, commands: &[String]) -> Result<String, Refused> {
    if let Some(bad) = commands
        .iter()
        .find(|c| c.trim().is_empty() || c.contains(['`', '\n']))
    {
        return Err(Refused::Invalid(format!(
            "a gate is one command on one line, without backticks: {bad}"
        )));
    }
    let now = section_text(text, GATES).unwrap_or_default();
    let mut lines: Vec<String> = now.lines().map(str::to_owned).collect();
    let of_line = |l: &str| {
        LIST_ONLY.is_match(l).then(|| {
            l.trim_start()
                .trim_start_matches(['-', '*', ' ', '\t'])
                .trim()
                .trim_matches('`')
                .trim()
                .to_owned()
        })
    };
    let wanted: Vec<String> = commands.iter().map(|c| c.trim().to_owned()).collect();
    lines.retain(|l| {
        of_line(l).is_none_or(|c| wanted.contains(&c))
            && (wanted.is_empty() || l.trim() != NO_GATES)
    });
    let listed = |lines: &[String]| -> Vec<usize> {
        (0..lines.len())
            .filter(|at| of_line(&lines[*at]).is_some())
            .collect()
    };
    let slots = listed(&lines);
    for (at, command) in slots.iter().zip(&wanted) {
        if of_line(&lines[*at]).as_ref() != Some(command) {
            lines[*at] = format!("- `{command}`");
        }
    }
    for at in slots.iter().skip(wanted.len()).rev() {
        lines.remove(*at);
    }
    let mut fresh: Vec<String> = wanted
        .iter()
        .skip(slots.len())
        .map(|c| format!("- `{c}`"))
        .collect();
    if wanted.is_empty() && !lines.iter().any(|l| l.trim() == NO_GATES) {
        fresh.push(NO_GATES.to_owned());
    }
    let after = listed(&lines).last().copied();
    if let (None, false) = (after, fresh.is_empty()) {
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        if !lines.is_empty() {
            fresh.insert(0, String::new());
        }
    }
    let at = after.map_or(lines.len(), |at| at + 1);
    lines.splice(at..at, fresh);
    section(text, GATES, &lines.join("\n"))
}

/// What a plan lacks, for a person to read; nothing here keeps it from starting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lack {
    /// The open items that name nothing that shows the work.
    Evidence(Vec<usize>),
    /// The contract names no command to run.
    Gates,
    /// An open item waits for one the plan does not hold.
    Missing { place: usize, waits_for: u64 },
    /// An open item waits for one that comes after it.
    Later { place: usize, waits_for: u64 },
}

/// What the plan `text` lacks, the gravest first.
#[must_use]
pub fn lacks(text: &str) -> Vec<Lack> {
    let items = plan_records::plan("", text, None).items;
    let open: Vec<_> = items.iter().filter(|i| i.is_open_work()).collect();
    let mut out = Vec::new();
    for item in &open {
        let body: Vec<&str> = item.body.iter().map(String::as_str).collect();
        for waits_for in item_order::in_body(&body) {
            let place = item.number;
            match called(&items, waits_for) {
                None => out.push(Lack::Missing { place, waits_for }),
                Some(i) if i.is_open_work() && i.number >= place => {
                    out.push(Lack::Later { place, waits_for });
                }
                Some(_) => {}
            }
        }
    }
    let without = |part: fn(Parts) -> Option<String>| -> Vec<usize> {
        open.iter()
            .filter(|i| !part(parts(&i.body)).is_some_and(|says| tells(&says)))
            .map(|i| i.number)
            .collect()
    };
    if crate::own_parts::gates_of(text).is_empty() {
        out.push(Lack::Gates);
    }
    let unshown = without(|p| p.evidence);
    if !unshown.is_empty() {
        out.push(Lack::Evidence(unshown));
    }
    out
}
