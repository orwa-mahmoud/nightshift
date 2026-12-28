//! One filed shift's entry in the history index: the shape the history-index page gives, and
//! whether an index already holds that folder. A field not on record reads unavailable.

use std::fmt::Write as _;

use crate::sharing::links;

/// What a field reads when the records do not hold it.
pub const UNAVAILABLE: &str = "unavailable";

/// The heading a new history index opens with.
pub const INDEX_HEADING: &str = "# Archived shifts";

/// The line under that heading.
pub const INDEX_INTRO: &str =
    "One entry per filed folder, from the history-context template. Fields not on record read unavailable.";

/// The condensed-history heading, which is no shift.
const CONDENSED: &str = "## Condensed history";

/// The facts one entry records. Empty fields are written as [`UNAVAILABLE`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub folder: String,
    pub title: String,
    pub version: String,
    pub objective: String,
    pub contracts: String,
    pub verification: String,
    pub sources: String,
    pub limits: String,
    pub host: String,
    pub shift_id: String,
    pub work_target: String,
    pub work_mode: String,
    pub branch: String,
    pub base: String,
    pub outcome: String,
    pub evidence: String,
    pub commits: String,
    pub duration: String,
    pub usage: String,
    pub ending: String,
    pub open_items: String,
    pub earlier: String,
    pub record_gaps: String,
}

fn shown(value: &str) -> &str {
    if value.is_empty() {
        UNAVAILABLE
    } else {
        value
    }
}

/// A new history index, heading and intro alone.
#[must_use]
pub fn empty_index() -> String {
    format!("{INDEX_HEADING}\n\n{INDEX_INTRO}\n")
}

/// Whether `text` is the older index kept as `index.md`.
#[must_use]
pub fn is_legacy_index(text: &str) -> bool {
    text.starts_with(crate::layout::LEGACY_HISTORY_HEADING)
}

fn boundary(byte: u8) -> bool {
    matches!(
        byte,
        b'/' | b' ' | b'(' | b')' | b'[' | b']' | b'{' | b'}' | b',' | b';' | b'`' | b'\n' | b'\t'
    )
}

/// Whether `text` names `folder` as a path of its own, not as a prefix of a longer name.
#[must_use]
pub fn names_folder(text: &str, folder: &str) -> bool {
    let folder = folder.trim_matches('/');
    if folder.is_empty() || text.is_empty() {
        return false;
    }
    let bytes = text.as_bytes();
    let mut from = 0;
    while from + folder.len() <= text.len() {
        let Some(at) = text[from..].find(folder) else {
            break;
        };
        let start = from + at;
        let end = start + folder.len();
        let before = start == 0 || boundary(bytes[start - 1]);
        let after = end == bytes.len() || boundary(bytes[end]);
        if before && after {
            return true;
        }
        from = start + 1;
    }
    false
}

/// Whether `index` already holds an entry for `folder`: its heading, its evidence, or a link in
/// that entry names the folder. Its other words, a date in a sentence among them, name no folder, and
/// a condensed-history section is no entry.
#[must_use]
pub fn covers(index: &str, folder: &str) -> bool {
    let mut parts = index.split("\n## ");
    let first = parts.next().unwrap_or_default();
    let sections = first.strip_prefix("## ").into_iter().chain(parts);
    for part in sections {
        let head = part.split_once('\n').map_or(part, |(h, _)| h).trim();
        if head == "Condensed history" || head.starts_with("Condensed history ") {
            continue;
        }
        let evidence = part.lines().filter(|line| line.starts_with("evidence:"));
        if names_folder(head, folder)
            || evidence.into_iter().any(|line| names_folder(line, folder))
            || links(part).iter().any(|link| names_folder(link, folder))
        {
            return true;
        }
    }
    false
}

/// The Markdown of one entry, in the shape the history-index page gives.
#[must_use]
pub fn render(facts: &Facts) -> String {
    let title = shown(&facts.title);
    let version = shown(&facts.version);
    let mut out = format!("## {} — {title} ({version})\n\n", shown(&facts.folder));
    out.push_str("```text\n# history-context / preset\n");
    put!(out, "objective: {}\n", shown(&facts.objective));
    put!(out, "contracts: {}\n", shown(&facts.contracts));
    put!(out, "verification: {}\n", shown(&facts.verification));
    put!(out, "sources: {}\n", shown(&facts.sources));
    put!(out, "limits: {}\n", shown(&facts.limits));
    out.push_str("```\n");
    put!(
        out,
        "host: {} · shift {} · work target: {}, {} · branch {} from {}\n",
        shown(&facts.host),
        shown(&facts.shift_id),
        shown(&facts.work_target),
        shown(&facts.work_mode),
        shown(&facts.branch),
        shown(&facts.base)
    );
    put!(out, "outcome: {}\n", shown(&facts.outcome));
    put!(out, "evidence: {}\n", shown(&facts.evidence));
    put!(out, "commits: {}\n", shown(&facts.commits));
    put!(out, "duration: {}\n", shown(&facts.duration));
    put!(out, "usage: {}\n", shown(&facts.usage));
    put!(out, "ending: {}\n", shown(&facts.ending));
    put!(out, "open items: {}\n", shown(&facts.open_items));
    put!(out, "earlier: {}\n", shown(&facts.earlier));
    put!(out, "record gaps: {}\n", shown(&facts.record_gaps));
    out
}

/// `index` with `entry` added, unless an entry already covers `folder`. Existing words stay.
/// The new entry sits before `## Condensed history` when that section is there.
#[must_use]
pub fn append(index: &str, folder: &str, entry: &str) -> String {
    if covers(index, folder) {
        return index.to_owned();
    }
    let entry = entry.trim_end();
    let mut out = if index.trim().is_empty() {
        empty_index()
    } else {
        let mut text = index.to_owned();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text
    };
    if let Some(at) = out.find(&format!("\n{CONDENSED}")) {
        let (before, after) = out.split_at(at + 1);
        let mut next = before.to_owned();
        if !next.ends_with("\n\n") {
            if !next.ends_with('\n') {
                next.push('\n');
            }
            next.push('\n');
        }
        next.push_str(entry);
        next.push_str("\n\n");
        next.push_str(after);
        next
    } else {
        if !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(entry);
        out.push('\n');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_covered_by_its_heading_or_its_evidence() {
        let index = "# Archived shifts\n\n## 2026-12-26-one — One (0.1.0)\n\nevidence: 2026-12-26-one/\n\n## abcdef0123456789 — Two (unavailable)\n\nevidence: archive/2026-09-24/{punch-list.md}\n";
        assert!(covers(index, "2026-12-26-one"));
        assert!(covers(index, "2026-09-24"));
        assert!(!covers(index, "2026-12-26"));
        assert!(!covers(index, "2026-12-26-one-shift-2"));
    }

    #[test]
    fn a_link_covers_a_folder_and_a_date_in_a_sentence_does_not() {
        let index = "# Archived shifts\n\n## night — Night (0.1.0)\n\nevidence: night/\nearlier: [first](2026-12-14/)\nrecord gaps: kept the 2026-12-16 rule\n";
        assert!(covers(index, "2026-12-14"));
        assert!(!covers(index, "2026-12-16"));
        assert!(
            append(index, "2026-12-16", "## 2026-12-16 — Day (0.1.0)").contains("## 2026-12-16")
        );
    }

    #[test]
    fn appending_leaves_an_entry_that_is_already_there() {
        let index =
            "# Archived shifts\n\n## night — Night (unavailable)\n\noutcome: kept as written\n";
        let again = append(
            index,
            "night",
            "## night — Night (unavailable)\n\noutcome: rewritten\n",
        );
        assert_eq!(again, index);
        let added = append(
            index,
            "day",
            &render(&Facts {
                folder: "day".to_owned(),
                title: "Day".to_owned(),
                evidence: "day/".to_owned(),
                ..Facts::default()
            }),
        );
        assert!(added.contains("outcome: kept as written"));
        assert!(added.contains("## day — Day (unavailable)"));
        assert!(added.contains("objective: unavailable"));
    }
}
