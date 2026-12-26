//! The findings a snag log leaves open: each a bullet that carries no disposition yet. The log's
//! own words stay as they are; closing one writes its disposition at the end of its bullet.

use std::sync::LazyLock;

use regex::Regex;

use crate::decision::SEPARATOR;
use crate::inbox::{self, Piece};
use crate::punch::digest_bytes;

/// What can close a finding, as the log names them.
pub const DISPOSITIONS: [&str; 5] = [
    "fixed",
    "ignored",
    "answered",
    "rejected-because",
    "accepted-tradeoff",
];

/// How much of the digest an id keeps.
const ID_LENGTH: usize = 8;

static ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bitem\s+([0-9]+)\b").expect("compiles"));
static DAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$").expect("compiles"));

static COMMIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^`?[0-9a-f]{7,64}\b").expect("compiles"));

/// A disposition as the log writes it, with why. A finding is fixed in a commit; words that name none
/// follow the disposition as any other reason does.
#[must_use]
pub fn disposed(disposition: &str, why: &str) -> String {
    match (disposition, why) {
        (_, "") => disposition.to_owned(),
        ("fixed", why) if COMMIT.is_match(why) => format!("fixed in {why}"),
        (_, why) => format!("{disposition}: {why}"),
    }
}

/// One open finding.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Finding {
    /// Worked out from its log and its words, since the log gives it none.
    pub id: String,
    pub title: String,
    /// What the bullet says after its title, its day left out.
    pub evidence: String,
    /// The day it was found, when the bullet says.
    pub day: String,
    /// The number of the item it names; none when it names no item.
    pub item: Option<usize>,
}

/// The id of the entry `text` in the log people call `log`.
fn id_of(log: &str, text: &str) -> String {
    digest_bytes(format!("{log}\n{}", text.trim_end()).as_bytes())
        .chars()
        .take(ID_LENGTH)
        .collect()
}

/// A bullet as one line, without its mark.
fn line_of(entry: &str) -> String {
    entry
        .strip_prefix("- ")
        .unwrap_or(entry)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn finding(log: &str, entry: &str) -> Finding {
    logged_finding(log, entry).0
}

/// Whether `part` is how the log settles a finding: a disposition, or that it went on as a draft
/// or into a plan.
fn settled_as(part: &str) -> bool {
    let lower = part.to_lowercase();
    DISPOSITIONS.iter().any(|word| {
        lower == *word
            || lower.starts_with(&format!("{word} "))
            || lower.starts_with(&format!("{word}:"))
    }) || inbox::handled(&format!("- x · {part}"), &DISPOSITIONS.join("|"))
}

/// One entry read into its finding and, when the log settled it, how.
fn logged_finding(log: &str, entry: &str) -> (Finding, Option<String>) {
    let said = line_of(entry);
    let mut parts: Vec<&str> = said.split(SEPARATOR).map(str::trim).collect();
    let day = parts
        .last()
        .filter(|last| parts.len() > 1 && DAY.is_match(last))
        .map_or_default(|last| (*last).to_owned());
    if !day.is_empty() {
        parts.pop();
    }
    let disposition = parts
        .iter()
        .rposition(|part| settled_as(part))
        .filter(|&at| at > 0)
        .map(|at| parts.remove(at).to_owned());
    let found = Finding {
        id: id_of(log, entry),
        title: parts.first().map_or_default(|t| (*t).to_owned()),
        // Some logs say "open" where a disposition would stand, which the list already says.
        evidence: parts
            .get(1..)
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|part| !part.eq_ignore_ascii_case("open"))
            .collect::<Vec<_>>()
            .join(SEPARATOR),
        day,
        item: ITEM.captures(&said).and_then(|c| c[1].parse().ok()),
    };
    (found, disposition)
}

/// Every entry below the log's rule, with the line it starts on, in the order they stand.
fn entries_below(text: &str) -> Vec<(usize, String)> {
    let read = inbox::read(text);
    let rule = read.rule.unwrap_or(0);
    read.pieces
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Entry { start, text } if start > rule => Some((start, text)),
            _ => None,
        })
        .collect()
}

/// Every entry below the log's rule with no disposition, with the line it starts on, in the order
/// they stand.
fn open_entries(text: &str) -> Vec<(usize, String)> {
    let dispositions = DISPOSITIONS.join("|");
    entries_below(text)
        .into_iter()
        .filter(|(_, entry)| !inbox::handled(entry, &dispositions))
        .collect()
}

/// One finding of a snag log, open or settled, as the log writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedFinding {
    /// The bullet as one line, without its mark.
    pub text: String,
    pub finding: Finding,
    /// How it was settled, as the log writes it; none while it is open.
    pub disposition: Option<String>,
}

/// Every finding of the log `text`, which people call `log`, open and settled, in the order they
/// stand.
#[must_use]
pub fn logged(log: &str, text: &str) -> Vec<LoggedFinding> {
    entries_below(text)
        .into_iter()
        .map(|(_, entry)| {
            let (finding, disposition) = logged_finding(log, &entry);
            LoggedFinding {
                text: line_of(&entry),
                finding,
                disposition,
            }
        })
        .collect()
}

/// The findings still open in the log `text`, which people call `log`.
#[must_use]
pub fn open(log: &str, text: &str) -> Vec<Finding> {
    open_entries(text)
        .iter()
        .map(|(_, entry)| finding(log, entry))
        .collect()
}

/// The log with `said` at the end of the finding `id`, every other line as it was; `None` when no
/// open finding has that id.
#[must_use]
pub fn closed(log: &str, text: &str, id: &str, said: &str) -> Option<String> {
    let (start, entry) = open_entries(text)
        .into_iter()
        .find(|(_, entry)| id_of(log, entry) == id)?;
    let above: usize = text
        .split_inclusive('\n')
        .take(start - 1)
        .map(str::len)
        .sum();
    let mut next = text.to_owned();
    next.insert_str(
        above + entry.trim_end().len(),
        &format!("{SEPARATOR}{said}"),
    );
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fix_told_in_words_is_not_written_as_a_commit() {
        assert_eq!(
            disposed("fixed", "abc1234, the footer"),
            "fixed in abc1234, the footer"
        );
        assert_eq!(
            disposed("fixed", "The timeout is longer now"),
            "fixed: The timeout is longer now"
        );
        let log = format!(
            "# Log\n\n---\n\n- A door sticks · {}\n",
            disposed("fixed", "Oiled")
        );
        assert!(open("night", &log).is_empty(), "{log}");
    }

    const LOG: &str = "# Snag Log\n\n- not an entry · above the rule\n\n---\n\n- The lamp flickers on item 12 · seen twice,\n  in the hall · 2026-12-10\n- Old one · seen · fixed in abc1234 · 2026-12-01\n- A door sticks\n\nA note somebody left.\n";

    #[test]
    fn only_the_open_ones_are_listed_with_their_item_and_day() {
        let open = open("night", LOG);
        assert_eq!(
            open.iter()
                .map(|f| (
                    f.title.as_str(),
                    f.evidence.as_str(),
                    f.day.as_str(),
                    f.item
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "The lamp flickers on item 12",
                    "seen twice, in the hall",
                    "2026-12-10",
                    Some(12)
                ),
                ("A door sticks", "", "", None),
            ]
        );
    }

    #[test]
    fn one_that_went_on_as_a_draft_or_into_a_plan_is_not_open() {
        for gone in [
            "- Slow page · seen once · owner: fix it; moved to draft nqcw · 2026-12-20",
            "- Slow page · seen once · moved to the plan Quality week, item ab12",
            "- Slow page · kept for later as a draft",
            "- Slow page · Now [draft nqcw](../staging/drafts/slow-nqcw.md)",
        ] {
            assert!(
                open("night", &format!("---\n\n{gone}\n")).is_empty(),
                "{gone}"
            );
        }
        for stays in [
            "- A draft moved to the plan page loses its title · seen once",
            "- Slow page · the button moved to the left",
        ] {
            assert_eq!(
                open("night", &format!("---\n\n{stays}\n")).len(),
                1,
                "{stays}"
            );
        }
    }

    #[test]
    fn closing_one_changes_its_bullet_and_nothing_else() {
        let lamp = &open("night", LOG)[0];
        let next = closed("night", LOG, &lamp.id, "ignored: sold · 2026-12-16").unwrap();
        assert_eq!(
            next,
            LOG.replace(
                "in the hall · 2026-12-10\n",
                "in the hall · 2026-12-10 · ignored: sold · 2026-12-16\n"
            )
        );
        assert_eq!(open("night", &next).len(), 1);
        assert_eq!(closed("night", &next, &lamp.id, "fixed"), None);
        // The same words in another log are another finding.
        assert_ne!(open("day", LOG)[0].id, lamp.id);
    }

    #[test]
    fn every_entry_keeps_its_evidence_how_it_was_settled_and_its_day() {
        let logged = logged("night", LOG);
        assert_eq!(
            logged
                .iter()
                .map(|one| (
                    one.finding.title.as_str(),
                    one.finding.evidence.as_str(),
                    one.disposition.as_deref(),
                    one.finding.day.as_str()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "The lamp flickers on item 12",
                    "seen twice, in the hall",
                    None,
                    "2026-12-10"
                ),
                ("Old one", "seen", Some("fixed in abc1234"), "2026-12-01"),
                ("A door sticks", "", None, ""),
            ]
        );
    }

    #[test]
    fn a_finding_recorded_twice_is_closed_in_its_own_bullet() {
        let log = "---\n\n- A door sticks · fixed in abc1234\n- A door sticks\n";
        let id = &open("night", log)[0].id;
        assert_eq!(
            closed("night", log, id, "ignored: sold").as_deref(),
            Some("---\n\n- A door sticks · fixed in abc1234\n- A door sticks · ignored: sold\n")
        );
    }
}
