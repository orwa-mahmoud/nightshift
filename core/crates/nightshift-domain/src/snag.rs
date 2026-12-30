//! A snag in a file of its own: a header, what was found, the evidence and what was done about it.
//! The log beside the files is their index. An entry typed into the log reads as the same record,
//! and a record reads back as the entry it would be there.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::decision::{self, SEPARATOR};
use crate::finding::{self, Finding, LoggedFinding, DISPOSITIONS};
use crate::old_list::{self, PageOf};
use crate::{carry, inbox, nav, record};

/// What the header of such a file calls its kind.
pub const KIND: &str = "snag";
/// The folder beside a log that holds its files.
pub const FOLDER: &str = "snags";
/// The name of a log.
pub const LOG: &str = "snag-log.md";
/// What a log says above its table.
pub const PAGE_HEAD: &str = "Close a snag in its own file, or with `ns snag close`.";
const BELOW: &str = "A bullet below the line becomes a snag.";
/// What opens the paragraph that says how a snag was settled.
const DONE: &str = "**What was done:**";
const OPEN: &str = "open";
/// The lines the template of a log ever had above its entries, which no person wrote.
const SHIPPED: &str = include_str!("snag/shipped.txt");

static PARTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+·\s+").expect("compiles"));

/// One snag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snag {
    pub title: String,
    pub evidence: String,
    /// `open`, or how it was settled.
    pub status: String,
    /// How it was settled, in full; empty while it is open.
    pub done: String,
    /// When it was found, and when it was settled.
    pub created: String,
    pub closed: String,
    /// The item it was found on, as a person reads it.
    pub item: String,
    /// The id it had as a bullet of the log, which still names it; empty for one that never was.
    pub bullet: String,
}

/// Whether the word `status` says that a snag waits for its owner.
fn is_open(status: &str) -> bool {
    status.is_empty() || status.eq_ignore_ascii_case(OPEN)
}

/// The disposition the words `done` open with, or that the entry `whole` names; `answered` for one
/// that went on as a draft or into a plan.
fn word_of(done: &str, whole: &str) -> &'static str {
    let (done, whole) = (done.to_lowercase(), whole.to_lowercase());
    DISPOSITIONS
        .into_iter()
        .find(|word| done.starts_with(word))
        .or_else(|| {
            DISPOSITIONS
                .into_iter()
                .find(|word| done.is_empty() && whole.contains(&format!("{SEPARATOR}{word}")))
        })
        .unwrap_or("answered")
}

impl Snag {
    /// An open one: what was `found`, and the evidence.
    #[must_use]
    pub fn found(found: &str, evidence: &str) -> Self {
        let (title, evidence) = titled(found.trim(), evidence.trim());
        Self {
            title,
            evidence,
            status: OPEN.to_owned(),
            ..Self::default()
        }
    }

    /// The entry `entry` of a log. Every word of it is in what comes back.
    #[must_use]
    pub fn of_entry(entry: &str) -> Self {
        let words = entry
            .lines()
            .map(|line| {
                let line = line.trim_end();
                line.strip_prefix("  ").unwrap_or(line)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let words = words.strip_prefix("- ").unwrap_or(&words).trim();
        let mut parts: Vec<&str> = PARTS.split(words).collect();
        let last_day = |parts: &mut Vec<&str>| {
            let is_one = parts.len() > 1 && parts.last().is_some_and(|p| finding::is_day(p));
            if is_one {
                parts.pop().map_or_default(str::to_owned)
            } else {
                String::new()
            }
        };
        let mut created = last_day(&mut parts);
        let mut closed = String::new();
        let mut done = String::new();
        let settled = parts
            .iter()
            .rposition(|part| finding::settled_as(&finding::on_one_line(part)))
            .filter(|&at| at > 0);
        if let Some(at) = settled {
            done = finding::on_one_line(parts.remove(at));
            // Closing one writes its own day behind the one it was found on.
            let found = if at == parts.len() {
                last_day(&mut parts)
            } else {
                String::new()
            };
            closed.clone_from(&created);
            if !found.is_empty() {
                created = found;
            }
        }
        let dispositions = DISPOSITIONS.join("|");
        let is_settled = settled.is_some() || inbox::handled(entry, &dispositions);
        let status = if is_settled {
            word_of(&done, &finding::on_one_line(words))
        } else {
            // A log may say "open" where a disposition would stand, which the header says.
            parts.retain(|part| !part.eq_ignore_ascii_case(OPEN));
            OPEN
        };
        // A line may open with the item it is about, which is no title.
        let item = if parts.len() > 1 && finding::is_item_name(parts[0]) {
            finding::on_one_line(parts.remove(0))
        } else {
            String::new()
        };
        let (title, evidence) = titled(parts.split_first().map_or("", |(first, _)| first), {
            &parts.get(1..).unwrap_or_default().join(SEPARATOR)
        });
        Self {
            title,
            evidence,
            status: status.to_owned(),
            done,
            created,
            closed,
            item,
            bullet: String::new(),
        }
    }

    /// The snag the file `text` holds; `None` for one with no words, and for the reference that is
    /// left where a snag was carried from.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let text = nav::without(&text.replace("\r\n", "\n"));
        if carry::is_reference(&text) {
            return None;
        }
        let body = record::body(&text);
        // One a person wrote with no header is all body.
        let body = if body.is_empty() { text.clone() } else { body };
        let (found, done) = match body.split_once(&format!("\n{DONE}")) {
            Some((found, done)) => (found, done.trim().to_owned()),
            None => (body.as_str(), String::new()),
        };
        let found = found.trim();
        let (title, evidence) = found.split_once('\n').unwrap_or((found, ""));
        let title = title.trim_start_matches('#').trim().to_owned();
        if title.is_empty() {
            return None;
        }
        let get = |key: &str| record::get(&text, key).trim().to_owned();
        let evidence = evidence.trim();
        let mut item = get("item");
        // One titled with only the item it is about has its title in the words below.
        let (title, evidence) = if finding::is_item_name(&title) && !evidence.is_empty() {
            if item.is_empty() {
                item = title;
            }
            titled(evidence, "")
        } else {
            (title, evidence.to_owned())
        };
        let status = get("status");
        let status = match (is_open(&status), done.is_empty()) {
            (true, true) => OPEN.to_owned(),
            (true, false) => word_of(&done, "").to_owned(),
            (false, _) => status.to_lowercase(),
        };
        Some(Self {
            title,
            evidence,
            status,
            done,
            created: get("created"),
            closed: get("closed"),
            item,
            bullet: get("bullet"),
        })
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        is_open(&self.status)
    }

    /// Whether `other` is this snag, found again: the same words, open or settled the same way.
    #[must_use]
    pub fn says(&self, other: &Self) -> bool {
        self.title == other.title
            && self.evidence == other.evidence
            && self.settled() == other.settled()
    }

    /// The file that holds it, for the shift `shift`; empty for the project's own.
    #[must_use]
    pub fn file(&self, shift: &str) -> String {
        let mut fields = vec![("kind", KIND)];
        for (name, value) in [("shift", shift), ("item", &self.item)] {
            if !value.is_empty() {
                fields.push((name, value));
            }
        }
        fields.push(("status", &self.status));
        for (name, value) in [
            ("bullet", &self.bullet),
            ("created", &self.created),
            ("closed", &self.closed),
        ] {
            if !value.is_empty() {
                fields.push((name, value));
            }
        }
        let mut body = format!("# {}\n", self.title);
        for part in [self.evidence.clone(), self.done_line()] {
            if !part.is_empty() {
                body = format!("{body}\n{part}\n");
            }
        }
        record::write(&fields, &body)
    }

    fn done_line(&self) -> String {
        if self.done.is_empty() {
            String::new()
        } else {
            format!("{DONE} {}", self.done)
        }
    }

    /// Settle it: `done` says how, on the day `at`.
    pub fn settle(&mut self, done: &str, at: &str) {
        word_of(done, "").clone_into(&mut self.status);
        done.clone_into(&mut self.done);
        at.clone_into(&mut self.closed);
    }

    /// How it was settled, as a log writes it; `None` while it is open.
    #[must_use]
    pub fn settled(&self) -> Option<String> {
        if self.is_open() {
            return None;
        }
        if finding::settled_as(&finding::on_one_line(&self.done)) {
            return Some(self.done.clone());
        }
        let known = DISPOSITIONS.contains(&self.status.as_str());
        let word = if known { &self.status } else { "answered" };
        Some(finding::disposed(
            word,
            if self.done.is_empty() && !known {
                &self.status
            } else {
                &self.done
            },
        ))
    }

    /// The entry it would be in a log.
    #[must_use]
    pub fn entry(&self) -> String {
        let indented = |text: &str| text.replace('\n', "\n  ");
        let day = |at: &str| at.chars().take(10).collect::<String>();
        let mut parts = vec![self.title.clone()];
        if !self.evidence.is_empty() {
            parts.push(indented(&self.evidence));
        }
        parts.push(day(&self.created));
        if let Some(settled) = self.settled() {
            parts.push(indented(&settled));
            parts.push(day(&self.closed));
        }
        parts.retain(|part| !part.is_empty());
        format!("- {}", parts.join(SEPARATOR))
    }

    /// The finding it is to the app and to `ns snag`, under the id `id` of its file.
    #[must_use]
    pub fn finding(&self, id: &str) -> LoggedFinding {
        LoggedFinding {
            text: finding::on_one_line(self.entry().trim_start_matches("- ")),
            finding: Finding {
                id: id.to_owned(),
                title: self.title.clone(),
                evidence: self.evidence.clone(),
                day: self.created.chars().take(10).collect(),
                item: finding::item_named(&self.item),
            },
            disposition: self.settled(),
        }
    }
}

/// The file `text` with its snag settled: `done` says how, on the day `at`. Every other line stays as
/// it is; `None` when it holds no snag.
#[must_use]
pub fn settled_file(text: &str, done: &str, at: &str) -> Option<String> {
    let mut snag = Snag::read(text)?;
    snag.settle(done, at);
    let Some(next) = record::set(text, "status", &snag.status) else {
        return Some(snag.file(""));
    };
    let next = record::set(&next, "closed", at)?;
    Some(format!("{}\n\n{}\n", next.trim_end(), snag.done_line()))
}

/// A short title and the words below it, from the first part `heading` of an entry and the rest. No
/// word of either is left out.
fn titled(heading: &str, rest: &str) -> (String, String) {
    let (first, more) = heading.split_once("\n\n").unwrap_or((heading, ""));
    let first = finding::on_one_line(first);
    let rest = [more.trim(), rest]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    let (title, below) = decision::headline(&first, &rest);
    if below == rest {
        return (first, rest);
    }
    (title, below)
}

/// The words of `entry` that the file `file` made of it does not hold, each as often as it is missing.
#[must_use]
pub fn lost(entry: &str, file: &str) -> Vec<String> {
    let mut held: BTreeMap<&str, usize> = BTreeMap::new();
    for word in file.split_whitespace() {
        *held.entry(word).or_default() += 1;
    }
    entry
        .split_whitespace()
        .filter(|word| !["-", "·"].contains(word))
        .filter(|word| match held.get_mut(word) {
            Some(left) if *left > 0 => {
                *left -= 1;
                false
            }
            _ => true,
        })
        .map(str::to_owned)
        .collect()
}

/// Whether `line` is one the template of a log had, which no person wrote.
#[must_use]
pub fn is_shipped(line: &str) -> bool {
    SHIPPED.lines().any(|shipped| shipped == line.trim())
}

/// The log `text` as the index of its files: what a person wrote above its rule, `table`, and below
/// the rule everything but the entries that start on the lines `filed`.
#[must_use]
pub fn page(text: &str, filed: &[usize], table: &str) -> String {
    let words = |line: &&str| !is_shipped(line);
    let table = if table.is_empty() {
        String::new()
    } else {
        format!("{table}\n\n")
    };
    old_list::page_of(
        text,
        filed,
        &table,
        &PageOf {
            heading: "# Snag log",
            head: PAGE_HEAD,
            below: BELOW,
            read: inbox::read,
            is_a_persons: &words,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{lost, page, Snag};

    fn round(entry: &str) -> Snag {
        let snag = Snag::of_entry(entry);
        let file = snag.file("night");
        assert_eq!(lost(entry, &file), Vec::<String>::new(), "{file}");
        assert_eq!(Snag::read(&file), Some(snag.clone()), "{file}");
        snag
    }

    #[test]
    fn an_entry_becomes_a_file_with_every_word_and_reads_back_as_the_same_finding() {
        let open = round("- The export stops · 3 of 12 rows, seen on item 4 · open · 2026-12-01");
        assert!(open.is_open());
        assert_eq!(
            (open.title.as_str(), open.created.as_str()),
            ("The export stops", "2026-12-01")
        );

        let closed =
            round("- The export stops · 3 rows · 2026-12-01 · fixed in abc1234 · 2026-12-02");
        assert_eq!(closed.status, "fixed");
        assert_eq!(
            (closed.created.as_str(), closed.closed.as_str()),
            ("2026-12-01", "2026-12-02")
        );
        assert_eq!(closed.settled().as_deref(), Some("fixed in abc1234"));

        let moved = round("- A slow page · 4 s · moved to draft nqcw · 2026-12-01");
        assert_eq!(moved.status, "answered");
    }

    #[test]
    fn a_line_that_opens_with_its_item_is_titled_by_what_was_found() {
        let named = round("- Item f3v7 · The door sticks · only at night · 2026-12-01");
        assert_eq!(
            (
                named.title.as_str(),
                named.evidence.as_str(),
                named.item.as_str()
            ),
            ("The door sticks", "only at night", "Item f3v7")
        );
        // A file written with the item as its title reads the same way.
        let old =
            "---\nkind: snag\nstatus: open\n---\n# Item f3v7\n\nThe door sticks\n\nonly at night\n";
        let read = Snag::read(old).expect("a snag");
        assert_eq!(
            (
                read.title.as_str(),
                read.evidence.as_str(),
                read.item.as_str()
            ),
            ("The door sticks", "only at night", "Item f3v7")
        );
    }

    #[test]
    fn long_and_many_lined_entries_keep_every_line() {
        let long = "word ".repeat(80);
        round(&format!(
            "- {long}· seen twice\n  on two\n  pages · 2026-12-01"
        ));
        let blocks = round("- First words\n  go on\n\n  Second paragraph\n  ```\n  code\n  ```");
        assert!(blocks.evidence.contains("Second paragraph\n```\ncode\n```"));
        round("- Item 3: a link is broken · rejected-because: it is meant so");
        round("- Broken · **fixed** in words, and later · fixed, as said");
    }

    #[test]
    fn a_file_a_person_edited_is_read_as_they_meant_it() {
        let file = |status: &str, more: &str| {
            format!("---\nkind: snag\nstatus: {status}\ncreated: 2026-12-01\n---\n# Late\n\nSeen.\n{more}")
        };
        let read = |text: &str| Snag::read(text).expect("a snag");
        assert!(read(&file("open", "")).is_open());
        assert_eq!(read(&file("Fixed", "")).settled().as_deref(), Some("fixed"));
        assert_eq!(
            read(&file("open", "\n**What was done:** fixed in abc1234\n")).status,
            "fixed"
        );
        assert!(!read(&file("closed", "")).is_open());
        assert_eq!(read("# Only a title\n").title, "Only a title");
        assert_eq!(
            Snag::read("Carried forward: [Late](../x.md) · open when filed on 2026-12-01\n"),
            None
        );
    }

    #[test]
    fn a_log_becomes_its_index_and_keeps_what_is_no_entry() {
        let text = "# Snag Log\n\n> Findings ledger across shifts. Read this before reporting findings; dedupe against every entry,\n\nMine: ask Sam first.\n\n---\n\n(empty — the first walkthrough appends here)\n\n- One · 2026-12-01\n\nA loose line.\n- Two\n";
        let lines: Vec<usize> = crate::inbox::read(text)
            .placed()
            .map(|(at, _)| at)
            .collect();
        let out = page(text, &lines, "| Snag |\n| --- |");
        assert!(out.contains("Mine: ask Sam first."), "{out}");
        assert!(out.contains("A loose line."), "{out}");
        assert!(
            !out.contains("Findings ledger") && !out.contains("- One"),
            "{out}"
        );
        assert_eq!(page(&out, &[], "| Snag |\n| --- |"), out);
    }
}
