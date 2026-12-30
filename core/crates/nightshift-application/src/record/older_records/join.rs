//! Two plan records as one. A record is read as entries: its title, each paragraph under it, each
//! bullet with what is written under it, and each section whole, with who wrote it. An entry is
//! there already only when the other record holds the same one; the same words in somebody else's
//! entry are not it.

use std::collections::HashMap;

use nightshift_domain::fence::Fences;

use crate::planning::plan_record::ACTIONS;

/// The title a record that has none is set apart by.
const TITLE: &str = "# Record";

/// What the lines before the one at hand are part of, which says what that one can begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Within {
    /// The title and the paragraphs under it.
    Head,
    /// The bullets of the record itself.
    Bullets,
    /// A section, with the level of its heading.
    Section(usize),
}

/// The level of the heading `line` is; 0 for any other line.
fn level(line: &str) -> usize {
    let rest = line.trim_start_matches('#');
    if rest.is_empty() || rest.starts_with(' ') {
        line.len() - rest.len()
    } else {
        0
    }
}

/// Whether `line` says who did what with the plan: such a line is an entry wherever it stands.
fn is_action(line: &str) -> bool {
    line.strip_prefix("- ")
        .and_then(|l| l.split_once(" · "))
        .is_some_and(|(action, _)| ACTIONS.contains(&action))
}

/// What an entry that `line` begins is part of; `None` when the line goes on with the entry before
/// it. `apart` says whether a blank line or nothing stands before it.
fn begins(line: &str, within: Within, apart: bool) -> Option<Within> {
    match level(line) {
        0 if is_action(line) => Some(Within::Bullets),
        0 if line.starts_with("- ") => {
            (!matches!(within, Within::Section(_))).then_some(Within::Bullets)
        }
        0 => (within == Within::Head && apart).then_some(Within::Head),
        1 => Some(Within::Head),
        own => match within {
            Within::Section(around) if own > around => None,
            _ => Some(Within::Section(own)),
        },
    }
}

/// The entries of the record `text`, in its order, and what its end is part of.
fn entries(text: &str) -> (Vec<String>, Within) {
    let lines: Vec<&str> = text.lines().collect();
    let fences = Fences::of(&lines);
    let mut out: Vec<String> = Vec::new();
    let mut within = Within::Head;
    let mut apart = true;
    for (at, line) in lines.iter().enumerate() {
        let blank = line.trim().is_empty();
        let in_code = fences.around(at).is_some_and(|first| first != at);
        let next = if blank || in_code {
            None
        } else {
            begins(line, within, apart)
        };
        if let Some(next) = next {
            within = next;
            out.push((*line).to_owned());
        } else if let Some(entry) = out.last_mut() {
            entry.push('\n');
            entry.push_str(line);
        }
        // What follows a title is a paragraph of its own.
        apart = !in_code && (blank || level(line) == 1);
    }
    for entry in &mut out {
        entry.truncate(entry.trim_end().len());
    }
    (out, within)
}

/// The record `own` with each entry of `more` it does not hold after its own, in the order `more`
/// has them; `more` itself when there is no record yet. `same` is what an entry is compared by.
pub(super) fn joined(own: &str, more: &str, same: impl Fn(&str) -> String) -> String {
    if own.trim().is_empty() {
        return more.to_owned();
    }
    let (held, mut within) = entries(own);
    let mut have: HashMap<String, usize> = HashMap::new();
    for entry in &held {
        *have.entry(same(entry)).or_default() += 1;
    }
    let (theirs, _) = entries(more);
    let title = theirs
        .iter()
        .chain(&held)
        .find(|e| level(e.lines().next().unwrap_or_default()) == 1)
        .map_or(TITLE, String::as_str);
    let mut out = own.to_owned();
    for entry in &theirs {
        if let Some(left) = have.get_mut(&same(entry)).filter(|n| **n > 0) {
            *left -= 1;
            continue;
        }
        let first = entry.lines().next().unwrap_or_default();
        // Under the last entry here it would read as part of that one: a title sets it apart.
        let next = begins(first, within, true).unwrap_or_else(|| {
            add(&mut out, title, true);
            begins(first, Within::Head, true).unwrap_or(Within::Head)
        });
        add(
            &mut out,
            entry,
            (within, next) != (Within::Bullets, Within::Bullets),
        );
        within = next;
    }
    out
}

/// Add `entry` to the end of `out`, after a blank line when it is to stand `apart`.
fn add(out: &mut String, entry: &str, apart: bool) {
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if apart && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(entry);
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(entry: &str) -> String {
        entry.to_owned()
    }

    /// Every entry of `more` is in what the two make, and joining them again changes nothing.
    fn join(own: &str, more: &str) -> String {
        let once = joined(own, more, plain);
        assert!(once.starts_with(own), "{once}");
        let (held, _) = entries(&once);
        for entry in entries(own).0.iter().chain(&entries(more).0) {
            assert!(held.contains(entry), "{entry:?} is an entry of:\n{once}");
        }
        assert_eq!(joined(&once, more, plain), once, "joined twice");
        assert_eq!(joined(&once, own, plain), once, "joined with itself");
        once
    }

    const OWN: &str = "# Record — Night\n\n- approved · Ali · 2026-12-01 · revision a.b.c\n\n## Review by Ali\n\n- Looks right.\n";

    #[test]
    fn the_same_words_by_somebody_else_are_another_entry() {
        let more = "# Record — Night\n\n- approved · Ali · 2026-12-01 · revision a.b.c\n\n## Review by Omar\n\n- Looks right.\n- reviewed · Omar · 2026-12-03 · revision a.b.c\n";
        assert_eq!(
            join(OWN, more),
            format!("{OWN}\n## Review by Omar\n\n- Looks right.\n\n- reviewed · Omar · 2026-12-03 · revision a.b.c\n")
        );
    }

    #[test]
    fn nothing_is_read_into_the_entry_it_is_put_after() {
        for more in [
            // A bullet and a paragraph of the record, after a section of the other.
            "# Record — Night\n\nWhy we do it.\n\n- a note\n  with more\n\n  and more\n- a note\n",
            // Another title, a deeper heading and a code block that looks like entries.
            "# Record — Night shift\n\n### Details\n\n- Looks right.\n\n```\n- started · x\n\n## no\n```\n",
            "- a note\n\nWith a paragraph of its own.\n",
            "Only words.\n",
        ] {
            join(OWN, more);
            join(more, OWN);
        }
    }

    #[test]
    fn an_entry_held_in_part_or_twice_is_not_dropped() {
        let own = "# R\n\n- a note\n  by Ali\n";
        assert_eq!(join(own, "# R\n\n- a note\n"), format!("{own}- a note\n"));
        let twice = "# R\n\n- again\n- again\n";
        assert_eq!(joined("# R\n\n- again\n", twice, plain), twice);
    }
}
