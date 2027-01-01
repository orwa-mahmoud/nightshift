//! The findings a snag log holds as bullets: open while a bullet carries no disposition.

use std::sync::LazyLock;

use regex::Regex;

use crate::decision::SEPARATOR;
use crate::inbox::{self, Piece};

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
static ONLY_AN_ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^item\s+(?:id\s+)?[a-z0-9]{1,4}\s*[:.]?$").expect("compiles")
});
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
#[must_use]
pub fn id_of(log: &str, text: &str) -> String {
    crate::digest::sha256_hex(format!("{log}\n{}", text.trim_end()).as_bytes())
        .chars()
        .take(ID_LENGTH)
        .collect()
}

/// Whether `text` is a day, as a finding is dated.
#[must_use]
pub fn is_day(text: &str) -> bool {
    DAY.is_match(text)
}

/// The number of the item the words `text` name; none when they name no item.
#[must_use]
pub fn item_named(text: &str) -> Option<usize> {
    ITEM.captures(text).and_then(|found| found[1].parse().ok())
}

/// Whether `text` says which item something is about and no more, as "Item 3" and "Item k7q2" do.
#[must_use]
pub fn is_item_name(text: &str) -> bool {
    ONLY_AN_ITEM.is_match(text.trim())
}

/// `text` as one line, with one space between its words.
#[must_use]
pub fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A bullet as one line, without its mark.
fn line_of(entry: &str) -> String {
    on_one_line(entry.strip_prefix("- ").unwrap_or(entry))
}

/// Whether `part` is how the log settles a finding: a disposition, or that it went on as a draft
/// or into a plan.
#[must_use]
pub fn settled_as(part: &str) -> bool {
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
        .filter(|last| parts.len() > 1 && is_day(last))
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
        item: item_named(&said),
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

/// One finding of a snag log, open or settled, as the log writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedFinding {
    /// The bullet as one line, without its mark.
    pub text: String,
    pub finding: Finding,
    /// How it was settled, as the log writes it; none while it is open.
    pub disposition: Option<String>,
}

impl LoggedFinding {
    /// Its title and the first line of its evidence, as one line.
    #[must_use]
    pub fn headline(&self) -> String {
        let Finding {
            title, evidence, ..
        } = &self.finding;
        let evidence = evidence.lines().next();
        on_one_line(
            &[Some(title.as_str()), evidence]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(SEPARATOR),
        )
    }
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

/// The words of the bullet that holds the open finding `id` in the log `text`, which people call
/// `log`; `None` when no open finding has that id.
#[must_use]
pub fn words_of(log: &str, text: &str, id: &str) -> Option<String> {
    let dispositions = DISPOSITIONS.join("|");
    entries_below(text)
        .into_iter()
        .map(|(_, entry)| entry)
        .find(|entry| !inbox::handled(entry, &dispositions) && id_of(log, entry) == id)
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

    fn open(log: &str, text: &str) -> Vec<Finding> {
        logged(log, text)
            .into_iter()
            .filter(|one| one.disposition.is_none())
            .map(|one| one.finding)
            .collect()
    }

    #[test]
    fn the_words_of_an_open_one_are_its_whole_bullet() {
        let log = format!("{LOG}- Old one\n");
        let words = |of: &str, id: &str| words_of(of, &log, id);
        let open = open("night", &log);
        assert_eq!(
            words("night", &open[0].id).as_deref().map(str::trim_end),
            Some("- The lamp flickers on item 12 · seen twice,\n  in the hall · 2026-12-10")
        );
        assert_eq!(
            words("night", &open[2].id).as_deref().map(str::trim_end),
            Some("- Old one"),
            "not the settled one of the same name"
        );
        assert_eq!(words("day", &open[0].id), None, "another log's finding");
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
}
