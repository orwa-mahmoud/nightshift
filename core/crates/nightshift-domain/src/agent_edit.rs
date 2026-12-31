//! One agent of a plan, read and written where its own line or entry says it. Every other entry of
//! the line, and every other line, stays as it is written.

use regex::Regex;

use crate::competition::in_body;
use crate::competition_edit::{self, said_as, INDENT};
use crate::fits::{BUILDER_ENTRY, FALLBACK, REVIEWER};
use crate::own_parts::is_words;
use crate::plan_edit::{
    change_shift_lines, section_at, section_text, with_body, Lines, Refused, ShiftLine, ITEMS,
};
use crate::plan_records::{plan_field, ITEM_FIELD, PLAN_FIELD};
use crate::shift_choices::HEADING;
use crate::team::{
    at_once, builder_entries, builders_said, counted, with_at_once, BUILDERS, EARLIER_BUILDERS,
    MAIN,
};
use crate::worker_seats::{fallback_entries, review_entries, Role, NOBODY};
use crate::written_list::{within, List};

/// Where a plan says who one agent is. An entry counts from 1; none is a new one at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Coordinator,
    /// One of the shift's own Builders, and how many work as it when that is asked for.
    AnyBuilder {
        entry: Option<usize>,
        count: Option<u64>,
    },
    /// What one role's line says of the item, or of every item that says nothing.
    Role {
        role: Role,
        item: Option<String>,
    },
    /// One of the item's Reviewers or fallbacks, or of every item that names none.
    Entry {
        role: Role,
        item: Option<String>,
        entry: Option<usize>,
    },
    Candidate {
        item: String,
        entry: usize,
    },
    Judge {
        item: String,
        entry: Option<usize>,
    },
}

fn refused(why: impl Into<String>) -> Refused {
    Refused::Invalid(why.into())
}

/// Where the line of `role` is among `lines`, and where its words stand: the last one counts.
fn role_line(
    lines: &[String],
    field: &Regex,
    role: Role,
) -> Option<(usize, std::ops::Range<usize>)> {
    lines.iter().enumerate().rev().find_map(|(at, line)| {
        let found = field.captures(line).filter(|_| !is_words(line))?;
        let words = found.get(2)?.as_str().trim();
        (Role::named(&found[1]) == Some(role)).then(|| {
            let said = within(line, words);
            (at, said)
        })
    })
}

/// `line`, a role's, called by the role's own name.
fn renamed(line: &str, field: &Regex, role: Role) -> String {
    field
        .captures(line)
        .and_then(|found| found.get(1))
        .map_or_else(
            || line.to_owned(),
            |name| said_as(line, name.range(), role.label()),
        )
}

/// `lines` with the words of `role` as given; empty ones take the line off. `None` when there is no
/// such line to write over.
fn over(lines: &[String], field: &Regex, role: Role, words: &str) -> Option<Vec<String>> {
    let (at, said) = role_line(lines, field, role)?;
    let mut out = lines.to_vec();
    if words.is_empty() {
        out.remove(at);
    } else if &lines[at][said.clone()] != words {
        out[at] = renamed(&said_as(&lines[at], said, words), field, role);
    }
    Some(out)
}

/// The lines under an item with the words of one of its roles as given.
fn on_item(body: &[String], role: Role, words: &str) -> Vec<String> {
    if let Some(out) = over(body, &ITEM_FIELD, role, words) {
        return out;
    }
    let mut out = body.to_vec();
    if words.is_empty() {
        return out;
    }
    let lead = body
        .iter()
        .find(|l| !l.trim().is_empty())
        .map_or(INDENT, |l| &l[..l.len() - l.trim_start().len()]);
    let line = format!("{lead}- {}: {words}", role.label());
    let beside = body.iter().position(|l| ITEM_FIELD.is_match(l));
    out.insert(beside.map_or(0, |at| at + 1), line);
    out
}

/// The plan with the words of the contract's line for `role` as given.
fn on_contract(text: &str, role: Role, words: &str) -> Result<String, Refused> {
    let all: Vec<String> = text.lines().map(str::to_owned).collect();
    let end = section_at(&all, ITEMS).map_or(all.len(), |r| r.start);
    let (contract, items) = all.split_at(end);
    let joined = |contract: &[String]| [contract, items].concat().join("\n") + "\n";
    if let Some(out) = over(contract, &PLAN_FIELD, role, words) {
        return Ok(crate::plan_edit::without_empty_shift(&joined(&out)));
    }
    if words.is_empty() {
        return Ok(text.to_owned());
    }
    let line = format!("{}: {words}", role.label());
    if let Some(at) = contract.iter().rposition(|l| plan_field(l).is_some()) {
        let mut out = contract.to_vec();
        // As a bullet beside a bullet.
        let lead = contract[at]
            .split(|c: char| c.is_alphabetic() || c == '*')
            .next();
        out.insert(at + 1, format!("{}{line}", lead.unwrap_or_default()));
        return Ok(joined(&out));
    }
    crate::plan_edit::add_to_shift(text, &[String::new(), line])
}

/// The list that a role's line holds: its Reviewers, or what takes over.
fn role_list(role: Role, words: &str) -> List<'static> {
    List {
        value: words.to_owned(),
        split: if role == Role::Review {
            &review_entries
        } else {
            &fallback_entries
        },
        own: &|_| true,
    }
}

/// What the line of `role` says now, of the item or of every item.
fn role_words(text: &str, item: Option<&str>, role: Role) -> Result<String, Refused> {
    let lines = Lines::of(text);
    let (said, field) = if let Some(id) = item {
        let at = lines.find(id).ok_or(Refused::NoItem)?;
        (lines.all[at.start + 1..at.end].to_vec(), &ITEM_FIELD)
    } else {
        let end = section_at(&lines.all, ITEMS).map_or(lines.all.len(), |r| r.start);
        (lines.all[..end].to_vec(), &PLAN_FIELD)
    };
    Ok(role_line(&said, field, role).map_or_default(|(at, words)| said[at][words].to_owned()))
}

/// The plan with the words of one role's line as given.
pub(crate) fn set_role(
    text: &str,
    item: Option<&str>,
    role: Role,
    words: &str,
) -> Result<String, Refused> {
    let words = words.trim();
    let is_list = matches!(role, Role::Fallback | Role::Review);
    let to = if is_list && !words.is_empty() {
        let mut list = role_list(role, &role_words(text, item, role)?);
        list.write(&role_list(role, words).said(), "; ");
        list.value
    } else {
        words.to_owned()
    };
    match item {
        Some(id) => with_body(text, id, |body| Ok(on_item(body, role, &to))),
        None => on_contract(text, role, &to),
    }
}

/// The words of the line's entries as written, in order; one for a line that names one agent, none
/// where it is silent.
///
/// # Errors
/// The plan has no such item.
pub fn said(text: &str, line: &Line) -> Result<Vec<String>, Refused> {
    let one = |words: &str| {
        Some(words.trim().to_owned())
            .filter(|w| !w.is_empty())
            .into_iter()
            .collect::<Vec<_>>()
    };
    let section = || section_text(text, HEADING).unwrap_or_default();
    Ok(match line {
        Line::Coordinator => one(crate::shift_choices::said(&section(), MAIN).unwrap_or_default()),
        Line::AnyBuilder { .. } => {
            let section = section();
            let words = builders_said(&section).unwrap_or_default();
            builder_entries(words)
                .into_iter()
                .map(|at| counted(&words[at]).1.to_owned())
                .collect()
        }
        Line::Role { role, item } => one(&role_words(text, item.as_deref(), *role)?),
        Line::Entry { role, item, .. } => {
            role_list(*role, &role_words(text, item.as_deref(), *role)?).said()
        }
        Line::Candidate { item, .. } | Line::Judge { item, .. } => {
            let lines = Lines::of(text);
            let at = lines.find(item).ok_or(Refused::NoItem)?;
            let body: Vec<&str> = lines.all[at.start + 1..at.end]
                .iter()
                .map(String::as_str)
                .collect();
            let plan = in_body(&body);
            match line {
                Line::Judge { .. } => plan.map_or_default(|p| p.judge.models),
                _ => plan.map_or_default(|p| p.seats),
            }
        }
    })
}

/// The plan with one entry of the shift's own Builders changed: how many may work at once follows
/// from how many each entry asks for.
fn any_builder(
    text: &str,
    entry: Option<usize>,
    count: Option<u64>,
    words: &str,
) -> Result<String, Refused> {
    let section = section_text(text, HEADING).unwrap_or_default();
    let now = builders_said(&section).unwrap_or_default().to_owned();
    let counts = |words: &str| -> Vec<u64> {
        builder_entries(words)
            .into_iter()
            .map(|at| counted(&words[at]).0)
            .collect()
    };
    let had = counts(&now);
    let place = match entry {
        Some(n) if n == 0 || n > had.len() => {
            return Err(refused(
                BUILDER_ENTRY.refusal(&n.to_string(), 1..=had.len()),
            ))
        }
        Some(n) => n - 1,
        None => had.len(),
    };
    let mut list = List {
        value: now.clone(),
        split: &builder_entries,
        own: &|_| true,
    };
    let spec = |count: u64| format!("{count} × {words}");
    match (entry, words.is_empty()) {
        (Some(_), true) => list.remove(place),
        (Some(_), false) => {
            let at = builder_entries(&now)[place].clone();
            let was = now[at].to_owned();
            let (of_it, who) = counted(&was);
            let to = count.unwrap_or(of_it);
            // The number stays written as it is when it stays the same.
            let next = if to == of_it {
                said_as(&was, within(&was, who), words)
            } else {
                spec(to)
            };
            list.set(place, &next);
        }
        (None, true) => return Ok(text.to_owned()),
        (None, false) => {
            let next = spec(count.unwrap_or(1));
            if had.is_empty() {
                let opening = with_at_once(&now, at_once(&now).unwrap_or(0).max(1));
                list.value = format!(
                    "{}: {next}",
                    opening.trim_end().trim_end_matches([':', '.'])
                );
            } else {
                list.add(place, &next, "; ");
            }
        }
    }
    let after = counts(&list.value);
    let to = if after.is_empty() || (after == had) {
        at_once(&list.value).unwrap_or(1)
    } else {
        after.iter().fold(0u64, |sum, n| sum.saturating_add(*n))
    };
    let mut next = with_at_once(&list.value, to);
    if after.is_empty() {
        next = next.trim_end().trim_end_matches(':').to_owned();
    }
    change_shift_lines(
        text,
        &[ShiftLine {
            name: BUILDERS,
            earlier: Some(EARLIER_BUILDERS),
            words: next,
        }],
    )
}

/// The plan with one agent written as `words`; empty ones take its line off, its entry out of the
/// list, or leave a candidate to the item's own Builder.
pub(crate) fn set(text: &str, line: &Line, words: &str) -> Result<String, Refused> {
    let words = words.trim();
    match line {
        Line::Coordinator => change_shift_lines(
            text,
            &[ShiftLine {
                name: MAIN,
                earlier: None,
                words: words.to_owned(),
            }],
        ),
        Line::AnyBuilder { entry, count } => any_builder(text, *entry, *count, words),
        Line::Role { role, item } => set_role(text, item.as_deref(), *role, words),
        Line::Entry { role, item, entry } => {
            let item = item.as_deref();
            let mut list = role_list(*role, &role_words(text, item, *role)?);
            if entry.is_none() && list.value.trim() == NOBODY {
                list.value.clear();
            }
            let had = list.said().len();
            match entry {
                // Nobody stands for the whole line.
                _ if *role == Role::Review && words == NOBODY => words.clone_into(&mut list.value),
                Some(n) if *n == 0 || *n > had => {
                    let kind = if *role == Role::Review {
                        REVIEWER
                    } else {
                        FALLBACK
                    };
                    return Err(refused(kind.refusal(&n.to_string(), 1..=had)));
                }
                Some(n) if words.is_empty() => list.remove(n - 1),
                Some(n) => list.set(n - 1, words),
                None => list.add(had, words, "; "),
            }
            let next = list.value.trim().to_owned();
            match item {
                Some(id) => with_body(text, id, |body| Ok(on_item(body, *role, &next))),
                None => on_contract(text, *role, &next),
            }
        }
        Line::Candidate { item, entry } => with_body(text, item, |body| {
            competition_edit::with_candidate(body, *entry, words).map_err(Refused::Invalid)
        }),
        Line::Judge { item, entry } => with_body(text, item, |body| {
            competition_edit::with_judge(body, *entry, words).map_err(Refused::Invalid)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan_edit::{apply, Edit};

    const PLAN: &str = "# Punch List — Tides\r\n\r\nThe contract.\r\n\r\n* **Worker:** claude\r\n<!-- who takes over -->\r\nFallback: codex then claude, the fast one; cursor model grok\r\n\r\n## Run\r\n\r\n- Checks: never\r\n\r\n  (see the board)\r\n- **Main:** claude model opus\r\n- Helpers: at most 3 at once: 2 cursor model grok; a fast one; codex.\r\n\r\n\r\n## Items\r\n\r\n- [ ] **1. Read.** (Mina asked) <!-- id: r1ad -->\r\n    - Read the gauges.\r\n    - Review:   codex\r\n    - Verify: look\r\n";

    /// The lines that changed: what each said, and what it says now.
    fn changed(line: Line, words: &str) -> (Vec<String>, Vec<String>) {
        let edit = Edit::Agent {
            line,
            words: words.to_owned(),
        };
        let next = apply(PLAN, &edit).expect("written");
        assert_eq!(next.matches('\n').count(), next.matches("\r\n").count());
        let only = |a: &str, b: &str| -> Vec<String> {
            a.lines()
                .filter(|l| !b.lines().any(|o| o == *l))
                .map(str::to_owned)
                .collect()
        };
        (only(PLAN, &next), only(&next, PLAN))
    }

    fn one(line: Line, words: &str) -> String {
        let (was, now) = changed(line, words);
        assert!(was.len() <= 1 && now.len() <= 1, "{was:?} {now:?}");
        now.into_iter().next().unwrap_or_default()
    }

    #[test]
    fn one_agent_is_written_on_its_own_line_and_every_other_byte_stays() {
        let of = |role, item: Option<&str>| Line::Role {
            role,
            item: item.map(str::to_owned),
        };
        let item = Some("r1ad");
        assert_eq!(one(Line::Coordinator, "codex"), "- **Main:** codex");
        assert_eq!(
            one(of(Role::Builder, None), "codex"),
            "* **Builder:** codex"
        );
        assert_eq!(one(of(Role::Review, item), "none"), "    - Review:   none");
        assert_eq!(
            one(of(Role::Builder, item), "codex"),
            "    - Builder: codex"
        );
        assert_eq!(one(of(Role::Review, item), ""), "");
        assert_eq!(one(of(Role::Review, item), "codex"), "");
        let fallback = |item: Option<&str>, entry| Line::Entry {
            role: Role::Fallback,
            item: item.map(str::to_owned),
            entry,
        };
        assert_eq!(
            one(fallback(None, Some(3)), "codex"),
            "Fallback: codex then claude, the fast one; codex"
        );
        assert_eq!(
            one(fallback(None, Some(1)), ""),
            "Fallback: claude, the fast one; cursor model grok"
        );
        assert_eq!(
            one(fallback(item, None), "claude"),
            "    - Fallback: claude"
        );
        let reviewer = |entry| Line::Entry {
            role: Role::Review,
            item: item.map(str::to_owned),
            entry,
        };
        assert_eq!(
            one(reviewer(None), "claude"),
            "    - Review:   codex; claude"
        );
        assert_eq!(one(reviewer(Some(1)), "none"), "    - Review:   none");
        assert_eq!(
            one(reviewer(Some(1)), ""),
            "",
            "the last one takes the line"
        );
        assert!(matches!(
            apply(
                PLAN,
                &Edit::Agent {
                    line: fallback(None, Some(4)),
                    words: String::new()
                }
            ),
            Err(Refused::Invalid(_))
        ));
    }

    #[test]
    fn one_of_the_shifts_builders_changes_and_the_number_at_once_follows() {
        let at = |entry, count| Line::AnyBuilder { entry, count };
        for (line, words, says) in [
            (
                at(Some(1), None),
                "claude",
                "at most 3 at once: 2 claude; a fast one; codex.",
            ),
            (
                at(Some(1), Some(4)),
                "claude",
                "at most 6 at once: 4 × claude; a fast one; codex.",
            ),
            (
                at(Some(3), None),
                "",
                "at most 3 at once: 2 cursor model grok; a fast one.",
            ),
            (
                at(None, Some(2)),
                "claude",
                "at most 6 at once: 2 cursor model grok; a fast one; codex; 2 × claude.",
            ),
        ] {
            assert_eq!(one(line, words), format!("- Builders: {says}"));
        }
        assert_eq!(
            said(PLAN, &at(None, None)).expect("read"),
            ["cursor model grok", "a fast one", "codex"]
        );
        let text = "# P\n\n## Items\n";
        let first = apply(
            text,
            &Edit::Agent {
                line: at(None, None),
                words: "codex".into(),
            },
        )
        .expect("written");
        assert!(
            first.contains("- Builders: at most 1 at once: 1 × codex\n"),
            "{first}"
        );
        let none = apply(
            &first,
            &Edit::Agent {
                line: at(Some(1), None),
                words: String::new(),
            },
        )
        .expect("written");
        assert!(none.contains("- Builders: at most 1 at once\n"), "{none}");
    }
}
