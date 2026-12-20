//! The delivery summary of a filed shift: what each completed item came to, kept beside the
//! condensed history so it still reads once the shift's own records are gone. One file a shift:
//!
//! ```text
//! # Export notes to a folder
//! Items: 2
//! Usage: 1h 45m working, input 1800, output 700
//! Missing: 3. Count the notes
//!
//! ## 1. Write the exporter. <!-- id: w1ex -->
//! Outcome: …
//! Verification: …
//! Limitations: …
//! Decisions: …
//! References: …
//! ```
//!
//! A field runs to the next one or to the next item, over as many lines as it needs.

use std::sync::LazyLock;

use regex::Regex;

use crate::punch::{self, ItemState};
use crate::shift_records;

/// The fields of an item, in the order a person reads them.
const FIELDS: [&str; 5] = [
    "Outcome",
    "Verification",
    "Limitations",
    "Decisions",
    "References",
];
/// The fields of the shift as a whole, before its first item.
const HEAD: [&str; 3] = ["Items", "Usage", "Missing"];

/// What one completed item came to. A field the summary leaves out, or leaves empty, is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Delivered {
    pub number: Option<u64>,
    pub id: Option<String>,
    pub title: String,
    pub outcome: Option<String>,
    pub verification: Option<String>,
    pub limitations: Option<String>,
    pub decisions: Option<String>,
    pub references: Option<String>,
}

impl Delivered {
    /// Whether it says both what shipped and how it was checked.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.outcome.is_some() && self.verification.is_some()
    }
}

/// A shift's delivery summary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Delivery {
    pub title: String,
    /// How many items the shift completed, as the summary says.
    pub completed: Option<usize>,
    pub usage: Option<String>,
    /// The completed items the summary itself says it could not cover.
    pub missing: Vec<String>,
    pub items: Vec<Delivered>,
}

/// The fields `keys` in `lines`, each with its text, in the order of `keys`.
fn fields<const N: usize>(lines: &[&str], keys: [&str; N]) -> [Option<String>; N] {
    let mut found: [Vec<&str>; N] = std::array::from_fn(|_| Vec::new());
    let mut at = None;
    for line in lines {
        let opened = keys.iter().enumerate().find_map(|(i, key)| {
            let rest = line.trim_start().strip_prefix(key)?.strip_prefix(':')?;
            Some((i, rest.trim()))
        });
        match opened {
            Some((i, rest)) => {
                at = Some(i);
                found[i].push(rest);
            }
            None => {
                if let Some(i) = at {
                    found[i].push(line.trim_end());
                }
            }
        }
    }
    found.map(|text| Some(text.join("\n").trim().to_owned()).filter(|t| !t.is_empty()))
}

/// The heading `1. Title. <!-- id: ab12 -->` as a number, an id and a title.
fn heading(text: &str) -> Delivered {
    let id = Some(punch::item_id(text)).filter(|id| !id.is_empty());
    let words = text.split("<!--").next().unwrap_or_default().trim();
    let (number, title) = match words.split_once(". ") {
        Some((n, rest)) => match n.parse() {
            Ok(number) => (Some(number), rest),
            Err(_) => (None, words),
        },
        None => (None, words),
    };
    Delivered {
        number,
        id,
        title: title.trim().to_owned(),
        ..Delivered::default()
    }
}

static NEXT_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r";\s*(\d+\. )").expect("compiles"));

/// The titles a `Missing:` line names. Titles with their numbers part where the next number opens,
/// so a title keeps a semicolon of its own.
fn titles(text: &str) -> Vec<String> {
    let numbered = text
        .split_once(". ")
        .is_some_and(|(n, _)| n.parse::<u64>().is_ok());
    let parted = if numbered {
        NEXT_ITEM.replace_all(text, "\n$1").into_owned()
    } else {
        text.replace(';', "\n")
    };
    parted
        .split('\n')
        .map(|one| one.trim().to_owned())
        .filter(|one| !one.is_empty())
        .collect()
}

/// The items a shift's punch list `text` has ticked, each `(id, label)`.
#[must_use]
pub fn completed(text: &str) -> Vec<(String, String)> {
    shift_records::items(Some(text))
        .into_iter()
        .filter(|i| i.state == ItemState::Ticked)
        .map(|i| (i.id, format!("{}. {}", i.number, i.title)))
        .collect()
}

/// Reads a delivery summary.
#[must_use]
pub fn parse(text: &str) -> Delivery {
    let lines: Vec<&str> = text.lines().collect();
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("## "))
        .map(|(i, _)| i)
        .collect();
    let head = &lines[..starts.first().copied().unwrap_or(lines.len())];
    let [completed, usage, missing] = fields(head, HEAD);
    let ends = starts.iter().skip(1).copied().chain([lines.len()]);
    let items = starts
        .iter()
        .copied()
        .zip(ends)
        .map(|(start, end)| {
            let [outcome, verification, limitations, decisions, references] =
                fields(&lines[start + 1..end], FIELDS);
            Delivered {
                outcome,
                verification,
                limitations,
                decisions,
                references,
                ..heading(lines[start].trim_start_matches("## "))
            }
        })
        .collect();
    Delivery {
        title: head
            .iter()
            .find_map(|l| l.strip_prefix("# "))
            .unwrap_or_default()
            .trim()
            .to_owned(),
        completed: completed.and_then(|n| n.parse().ok()),
        usage,
        missing: missing.map_or_default(|m| titles(&m)),
        items,
    }
}

/// How far a summary covers the items its shift completed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage {
    pub completed: usize,
    pub covered: usize,
    /// The completed items it does not cover, as far as anything names them.
    pub missing: Vec<String>,
}

impl Delivery {
    /// The coverage against `done`, the `(id, label)` of every item the shift's own list has
    /// ticked; `None` once that list is gone, when only the summary's own count is left.
    #[must_use]
    pub fn coverage(&self, done: Option<&[(String, String)]>) -> Coverage {
        let whole = |id: &str| {
            self.items
                .iter()
                .any(|i| i.id.as_deref() == Some(id) && i.is_complete())
        };
        if let Some(done) = done {
            let missing: Vec<String> = done
                .iter()
                .filter(|(id, _)| !whole(id))
                .map(|(_, label)| label.clone())
                .collect();
            return Coverage {
                completed: done.len(),
                covered: done.len() - missing.len(),
                missing,
            };
        }
        let mut missing = self.missing.clone();
        missing.extend(self.items.iter().filter(|i| !i.is_complete()).map(|i| {
            i.number
                .map_or_else(|| i.title.clone(), |n| format!("{n}. {}", i.title))
        }));
        let covered = self.items.iter().filter(|i| i.is_complete()).count();
        Coverage {
            completed: self
                .completed
                .unwrap_or_default()
                .max(covered + missing.len()),
            covered,
            missing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    const TEXT: &str = "# Export notes\nItems: 3\nUsage: 1h working\nMissing: 3. Count the notes\n\n## 1. Write the exporter. <!-- id: w1ex -->\nOutcome: Notes go to a folder,\none file each.\nVerification: `make test` passed\nDecisions: Skip empty notes: they hold nothing.\n\n## 2. Number the copies. <!-- id: n2co -->\nOutcome: Copies are numbered.\nVerification:\n";

    #[test]
    fn a_summary_gives_each_item_its_fields_over_several_lines() {
        let read = parse(TEXT);
        assert_eq!(read.title, "Export notes");
        assert_eq!(read.usage.as_deref(), Some("1h working"));
        let first = &read.items[0];
        assert_eq!((first.number, first.id.as_deref()), (Some(1), Some("w1ex")));
        assert_eq!(first.title, "Write the exporter.");
        assert_eq!(
            first.outcome.as_deref(),
            Some("Notes go to a folder,\none file each.")
        );
        assert_eq!(
            first.decisions.as_deref(),
            Some("Skip empty notes: they hold nothing.")
        );
        assert_eq!(read.items[1].verification, None);
    }

    #[test]
    fn a_title_with_a_semicolon_is_one_missing_item() {
        let read = parse("# Night\nItems: 3\nMissing: 3. Lock it; also at night; 4. Dim it\n");
        assert_eq!(read.missing, ["3. Lock it; also at night", "4. Dim it"]);
        assert_eq!(read.coverage(None).completed, 3);
    }

    #[test]
    fn an_item_with_no_verification_or_no_section_is_missing() {
        let read = parse(TEXT);
        let done = [
            ("w1ex", "1. Write"),
            ("n2co", "2. Number"),
            ("c3nt", "3. Count"),
        ]
        .map(|(id, label)| (id.to_owned(), label.to_owned()));
        let with_records = read.coverage(Some(&done));
        assert_eq!((with_records.completed, with_records.covered), (3, 1));
        assert_eq!(with_records.missing, ["2. Number", "3. Count"]);
        let alone = read.coverage(None);
        assert_eq!((alone.completed, alone.covered), (3, 1));
        assert_eq!(
            alone.missing,
            ["3. Count the notes", "2. Number the copies."]
        );
    }
}
