//! Carrying a shift's unfinished work forward when the shift is filed: the stable identity each
//! open decision, item and snag keeps at its new place, the reference left where it was, and which
//! entries of a list or a log are still to carry.

use std::collections::BTreeSet;

use crate::archive::{links, resolve};
use crate::fence::Fences;
use crate::inbox::{self, Piece};
use crate::item_closing::{self, Closing};
use crate::punch::{self, digest_bytes, ItemState};

/// How a reference to a carried record opens, at the place the record was.
pub const REFERENCE: &str = "Carried forward: [";
/// The header field, of a carried decision or draft, that names the record it was.
pub const SOURCE: &str = "source";
/// What the fragment of a carried record's links starts with; its identity follows.
const ANCHOR: &str = "carried-";
/// How much of a digest an identity keeps.
const DIGITS: usize = 12;

/// What kind of record is carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Decision,
    Item,
    Snag,
}

impl Kind {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Decision => "decision",
            Self::Item => "item",
            Self::Snag => "snag",
        }
    }
}

fn short(text: &str) -> String {
    digest_bytes(text.as_bytes()).chars().take(DIGITS).collect()
}

/// The identity of the record `what` of the shift `shift`: the same for every attempt at filing
/// it, whatever its destination is called.
#[must_use]
pub fn identity(shift: &str, kind: Kind, what: &str) -> String {
    short(&format!("{shift}\n{}\n{what}", kind.word()))
}

/// The `source` field of a carried record: its identity and the digest of the words it was made
/// from, so a later attempt can tell whether the original changed since.
#[must_use]
pub fn source_field(identity: &str, original: &str) -> String {
    format!("{identity}.{}", short(original))
}

/// Whether the `source` field names the record `identity`.
#[must_use]
pub fn names(field: &str, identity: &str) -> bool {
    field.split('.').next() == Some(identity)
}

/// The identity the `source` field names; `None` for an empty one.
#[must_use]
pub fn identity_in(field: &str) -> Option<&str> {
    field.split('.').next().filter(|id| !id.is_empty())
}

/// The fragment that names the record `identity` in a link.
#[must_use]
pub fn anchor(identity: &str) -> String {
    format!("{ANCHOR}{identity}")
}

/// The reference left where a record was: where it is now and how it stood when filed.
#[must_use]
pub fn reference(title: &str, target: &str, status: &str, date: &str) -> String {
    format!(
        "{REFERENCE}{}]({}) · {status} when filed on {date}",
        title.replace(['[', ']'], ""),
        target.replace(' ', "%20")
    )
}

/// A reference read back: the record's title, where it is now, how it stood and the day it was filed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub title: String,
    /// The link as written, relative to the file that holds the reference.
    pub target: String,
    pub status: String,
    pub date: String,
}

/// The reference the line `line` holds; `None` for any other line.
#[must_use]
pub fn read_reference(line: &str) -> Option<Reference> {
    let rest = line.trim().trim_start_matches("- ");
    let (title, rest) = rest.strip_prefix(REFERENCE)?.split_once("](")?;
    let (target, rest) = rest.split_once(") · ")?;
    let (status, date) = rest.split_once(" when filed on ")?;
    Some(Reference {
        title: title.to_owned(),
        target: target.replace("%20", " "),
        status: status.to_owned(),
        date: date.trim().to_owned(),
    })
}

/// The reference the lines `body` under an item leave to what became of it: the last one, since a
/// shift adds its own after any an earlier shift left.
#[must_use]
pub fn reference_in(body: &[&str]) -> Option<Reference> {
    body.iter().rev().find_map(|line| read_reference(line))
}

/// Whether a file where a decision was holds only the reference to where it went.
#[must_use]
pub fn is_reference(text: &str) -> bool {
    text.lines()
        .find(|l| !l.trim().is_empty())
        .is_some_and(|l| l.starts_with(REFERENCE))
}

/// One item of a punch list with the lines under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub state: ItemState,
    pub id: String,
    pub label: String,
    /// The item's lines as written, joined by line ends, without the blank lines after it.
    pub text: String,
    /// The index, among the list's lines, just past the item's last line.
    end: usize,
}

impl Block {
    /// Whether the item is open or stopped and nobody closed it, and no reference under it names the
    /// draft made for `identity`. A reference an earlier shift left names another identity.
    #[must_use]
    pub fn is_unfinished(&self, identity: &str) -> bool {
        self.state != ItemState::Ticked
            && self.closing().is_none()
            && !self.text.lines().skip(1).any(|l| {
                l.trim_start().starts_with(&format!("- {REFERENCE}"))
                    && named(l).as_deref() == Some(identity)
            })
    }

    /// How the item was closed without being worked, when it was.
    #[must_use]
    pub fn closing(&self) -> Option<Closing> {
        item_closing::in_body(&self.body())
    }

    /// How the item stood, in the words a reference uses.
    #[must_use]
    pub fn status(&self) -> &'static str {
        if let Some(closing) = self.closing() {
            return closing.words();
        }
        match self.state {
            ItemState::Open => "open",
            ItemState::Ticked => "done",
            ItemState::Stopped => "stopped at its budget",
        }
    }

    /// The lines under the item's box.
    #[must_use]
    pub fn body(&self) -> Vec<&str> {
        self.text.lines().skip(1).collect()
    }
}

/// The items of the list `text`, in list order, each with every line up to the next one or the next
/// section: code blocks and text that is not indented too. A heading right above the next item is
/// that one's. An item of a section after `## Items` counts, as it does for the clock-out gate.
#[must_use]
pub fn blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.split('\n').collect();
    let opens = |l: &str| {
        l.strip_prefix("## Items")
            .is_some_and(|rest| rest.chars().all(char::is_whitespace))
    };
    let Some(first) = lines.iter().position(|l| opens(l)) else {
        return Vec::new();
    };
    let fences = Fences::of(&lines[first + 1..]);
    let (mut starts, mut sections) = (Vec::new(), Vec::new());
    for (at, line) in lines.iter().enumerate().skip(first + 1) {
        if fences.covers(at - first - 1) {
            continue;
        }
        if line.starts_with("## ") {
            sections.push(at);
        } else if punch::box_state(line).is_some() {
            starts.push(at);
        }
    }
    let heading = |at: usize| {
        let rest = lines[at].trim_start_matches('#');
        rest.len() < lines[at].len()
            && rest.starts_with(char::is_whitespace)
            && !fences.covers(at - first - 1)
    };
    let ends = starts.iter().map(|start| {
        let next = |all: &[usize]| all.iter().copied().find(|at| at > start);
        [next(&starts), next(&sections)]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(lines.len())
    });
    starts
        .iter()
        .copied()
        .zip(ends)
        .filter_map(|(start, mut end)| {
            while end > start + 1 && (lines[end - 1].trim().is_empty() || heading(end - 1)) {
                end -= 1;
            }
            let head = lines[start];
            Some(Block {
                state: punch::box_state(head)?,
                id: punch::item_id(head),
                label: punch::item_label(head),
                text: lines[start..end].join("\n"),
                end,
            })
        })
        .collect()
}

/// The list `text` with `note` as the last line under the item `block`, every other line as it was.
#[must_use]
pub fn with_note(text: &str, block: &Block, note: &str) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let ending = if block.text.contains('\r') { "\r" } else { "" };
    lines.insert(block.end.min(lines.len()), format!("  - {note}{ending}"));
    let out = lines.join("\n");
    // The item was the last line of a list that ends without a line end.
    if block.end == lines.len() - 1 && !out.ends_with('\n') {
        return out + "\n";
    }
    out
}

/// The item of the list `text` that the record `identity` was made of.
#[must_use]
pub fn carried_from(text: &str, identity: &str) -> Option<Block> {
    blocks(text).into_iter().find(|b| {
        b.body()
            .iter()
            .any(|l| named(l).as_deref() == Some(identity))
    })
}

/// The line that leads from an item to the draft made of it, once the draft is kept with the shift.
#[must_use]
pub fn draft_link(title: &str, target: &str, identity: &str) -> String {
    format!(
        "Draft: [{}]({}#{})",
        title.replace(['[', ']'], ""),
        target.replace(' ', "%20"),
        anchor(identity)
    )
}

/// The list `text` with the item the record `identity` was made of closed on the day `date`: `link`
/// takes the place of the reference to where the record went, and a note says how it was closed.
/// `None` when the list has no such item.
#[must_use]
pub fn closed_item(
    text: &str,
    identity: &str,
    (closing, date): (Closing, &str),
    link: &str,
) -> Option<String> {
    let block = carried_from(text, identity)?;
    let count = block.text.split('\n').count();
    let within = block.end - count..block.end;
    let linked = text
        .split('\n')
        .enumerate()
        .map(|(at, line)| {
            if !within.contains(&at) || named(line).as_deref() != Some(identity) {
                return line.to_owned();
            }
            let indent = &line[..line.len() - line.trim_start().len()];
            let ending = if line.ends_with('\r') { "\r" } else { "" };
            format!("{indent}- {link}{ending}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    if block.closing() == Some(closing) {
        return Some(linked);
    }
    let block = carried_from(&linked, identity)?;
    Some(with_note(
        &linked,
        &block,
        &item_closing::note(closing, date),
    ))
}

/// One open entry of a snag log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snag {
    /// The entry as written, without the blank lines after it.
    pub text: String,
    pub identity: String,
    /// The finding in a few words, for a reference.
    pub title: String,
    /// Its place among the pieces of the log.
    at: usize,
}

/// The entries of the log `text` with none of `dispositions`, each with its own identity: two
/// with the same words are told apart by their place among the entries and references that share
/// them, so carrying the first does not rename the second. `gone` names the ones carried from a
/// part of the log that is filed already.
#[must_use]
pub fn open_snags(
    shift: &str,
    text: &str,
    dispositions: &str,
    gone: &BTreeSet<String>,
) -> Vec<Snag> {
    let read = inbox::read(text);
    let mut taken = carried_snags(text);
    taken.extend(gone.iter().cloned());
    let mut out: Vec<Snag> = Vec::new();
    for (at, piece) in read.pieces.iter().enumerate() {
        let Piece::Entry { text, .. } = piece else {
            continue;
        };
        if inbox::handled(text, dispositions) {
            continue;
        }
        let words = text.trim_end();
        let identity = (1..=taken.len() + 1)
            .map(|nth| snag_identity(shift, words, nth))
            .find(|id| !taken.contains(id));
        if let Some(identity) = identity {
            taken.insert(identity.clone());
            out.push(Snag {
                text: words.to_owned(),
                identity,
                title: inbox::key(words),
                at,
            });
        }
    }
    out
}

/// The identity of the `nth` snag of `shift` that reads `words`.
fn snag_identity(shift: &str, words: &str, nth: usize) -> String {
    identity(shift, Kind::Snag, &format!("{words}\n{nth}"))
}

/// The identities the references in the log `text` name.
#[must_use]
pub fn carried_snags(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|l| l.starts_with(REFERENCE))
        .filter_map(named)
        .collect()
}

/// The identity the links of `line` name.
fn named(line: &str) -> Option<String> {
    let (_, rest) = line.split_once(&format!("#{ANCHOR}"))?;
    let id: String = rest
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    (!id.is_empty()).then_some(id)
}

/// How the line under a carried snag that names where it came from opens.
const ORIGIN: &str = "  From: [";

/// A snag as the project's log holds it once carried.
#[must_use]
pub fn carried_entry(words: &str, from: &str) -> String {
    format!("{words}\n  From: {from}")
}

/// Whether the log `text` holds the carried snag `identity`.
#[must_use]
pub fn holds_snag(text: &str, identity: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with(ORIGIN) && named(l).as_deref() == Some(identity))
}

/// One snag the project's log has from a shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub identity: String,
    /// Its words, without the line that says where it came from.
    pub text: String,
    /// The original's words, when the copy is still as it was made.
    was: Option<String>,
    at: usize,
}

/// The snags the project's log `text` has from the log of `shift` that links name `target`.
/// `back` gives a copy's words as the original had them, with its links as written there.
#[must_use]
pub fn copied_snags(
    shift: &str,
    text: &str,
    target: &str,
    back: impl Fn(&str) -> String,
) -> Vec<Copied> {
    let link = format!("]({target}#{ANCHOR}");
    let read = inbox::read(text);
    let found: Vec<(usize, &str, &str)> = read
        .pieces
        .iter()
        .enumerate()
        .filter_map(|(at, piece)| {
            let Piece::Entry { text, .. } = piece else {
                return None;
            };
            let (words, from) = text.trim_end().rsplit_once(&format!("\n{ORIGIN}"))?;
            from.contains(&link).then_some((at, words, from))
        })
        .collect();
    let all = read.pieces.len();
    found
        .into_iter()
        .filter_map(|(at, words, from)| {
            let identity = named(from)?;
            let original = back(words);
            // A disposition or a note added later stands after the link or on a line below it.
            let whole = from.ends_with(')') && !from.contains('\n');
            let untouched =
                whole && (1..=all).any(|nth| snag_identity(shift, &original, nth) == identity);
            Some(Copied {
                identity,
                text: words.to_owned(),
                was: untouched.then_some(original),
                at,
            })
        })
        .collect()
}

/// What is to be done with one open snag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The project's log has it: an earlier attempt put it there.
    There,
    Add,
    /// It was edited after it was copied: its newest words take the place of this copy.
    Instead(Copied),
    /// It was edited after it was copied, and so was this copy.
    Both(Copied),
    /// It may be this copy with other words, or another snag.
    Unsure(Copied),
}

/// What is to be done with the snags of a log, given the copies the project has of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnagPlan {
    pub open: Vec<(Snag, Step)>,
    /// Copies of snags that were closed in the shift's log since.
    pub closed: Vec<Copied>,
}

/// The words of `text`, for telling an edited entry from another one.
fn words_of(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// How alike two entries are, `None` when nothing says they are one: half of the shorter one's
/// words in the other. The same finding in other words comes before any other.
fn likeness(one: &str, other: &str) -> Option<(bool, usize)> {
    let (a, b) = (words_of(one), words_of(other));
    let shared = a.intersection(&b).count();
    (shared > 0 && shared * 2 >= a.len().min(b.len()))
        .then(|| (inbox::key(one) == inbox::key(other), shared))
}

/// The place in `copies` of the one most like `text`, the earliest among equals.
fn most_alike(text: &str, copies: &[Copied]) -> Option<usize> {
    copies
        .iter()
        .enumerate()
        .filter_map(|(at, c)| {
            let was = c.was.as_deref().unwrap_or(&c.text);
            Some((likeness(text, was)?, std::cmp::Reverse(at)))
        })
        .max()
        .map(|(_, std::cmp::Reverse(at))| at)
}

/// Settle each of the `open` snags of the log `text` against the `copies` the project has. A copy
/// whose original still reads as it did is told by its identity; one whose original was edited, by
/// being the copy no original claims and reading alike. `gone` is as for [`open_snags`], and
/// `shown` gives a snag's words as the project's log has them.
#[must_use]
pub fn settle_snags(
    text: &str,
    open: Vec<Snag>,
    copies: &[Copied],
    (dispositions, gone): (&str, &BTreeSet<String>),
    shown: impl Fn(&str) -> String,
) -> SnagPlan {
    let referred = carried_snags(text);
    let mut left: Vec<Copied> = copies
        .iter()
        .filter(|c| {
            !referred.contains(&c.identity)
                && !gone.contains(&c.identity)
                && !open.iter().any(|s| s.identity == c.identity)
        })
        .cloned()
        .collect();
    let read = inbox::read(text);
    let closed: Vec<&str> = read
        .pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Entry { text, .. } if inbox::handled(text, dispositions) => {
                Some(text.trim_end())
            }
            _ => None,
        })
        .collect();
    let mut out = SnagPlan::default();
    // A disposition is written after the words: an original that only gained one is plain to see.
    let ended = |c: &Copied| {
        c.was
            .as_deref()
            .is_some_and(|was| closed.iter().any(|e| e.starts_with(was)))
    };
    out.closed.extend(left.extract_if(.., |c| ended(c)));
    out.open = open
        .into_iter()
        .map(|snag| {
            let step = if copies.iter().any(|c| c.identity == snag.identity) {
                Step::There
            } else if let Some(at) = most_alike(&snag.text, &left) {
                let copy = left.remove(at);
                if copy.was.is_some() || copy.text == shown(&snag.text) {
                    Step::Instead(copy)
                } else {
                    Step::Both(copy)
                }
            } else {
                Step::Add
            };
            (snag, step)
        })
        .collect();
    out.closed.extend(left.extract_if(.., |c| {
        c.was
            .as_deref()
            .is_some_and(|was| closed.iter().any(|e| likeness(e, was).is_some()))
    }));
    if let Some(copy) = left.first() {
        for (_, step) in out.open.iter_mut().filter(|(_, s)| *s == Step::Add) {
            *step = Step::Unsure(copy.clone());
        }
    }
    out
}

/// The log `text` with the pieces `at` names replaced by what is given for each, or taken out.
fn with_pieces(text: &str, changes: &[(usize, Option<String>)]) -> String {
    let mut out = String::new();
    for (at, piece) in inbox::read(text).pieces.into_iter().enumerate() {
        let (Piece::Entry { text, .. } | Piece::Kept(text)) = piece;
        match changes.iter().find(|(place, _)| *place == at) {
            Some((_, None)) => continue,
            Some((_, Some(now))) => {
                out.push_str(now);
                out.push_str(&text[text.trim_end().len()..]);
            }
            None => out.push_str(&text),
        }
        out.push('\n');
    }
    out
}

/// The log `text` each open snag was read from, with the given reference in the place of each.
#[must_use]
pub fn with_references(text: &str, snags: &[(Snag, String)]) -> String {
    let changes: Vec<_> = snags
        .iter()
        .map(|(snag, line)| (snag.at, Some(line.clone())))
        .collect();
    with_pieces(text, &changes)
}

/// The project's log `text` with each copy as its entry reads now, or without it.
#[must_use]
pub fn with_copies(text: &str, copies: &[(Copied, Option<String>)]) -> String {
    let changes: Vec<_> = copies
        .iter()
        .map(|(copy, now)| (copy.at, now.clone()))
        .collect();
    with_pieces(text, &changes)
}

/// A folder under the state folder that moves, with every link to it following: `from` and `to`
/// are relative to the state folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub from: String,
    pub to: String,
}

impl Move {
    /// Where the path `rel` is once the folder has moved.
    #[must_use]
    pub fn now(&self, rel: &str) -> String {
        match rel.strip_prefix(&self.from) {
            Some("") => self.to.clone(),
            Some(rest) if rest.starts_with('/') => format!("{}{rest}", self.to),
            _ => rel.to_owned(),
        }
    }

    /// `text`, written in the folder `old`, as it reads from the folder `new`: every relative link
    /// names what it named, in the moved folder when it was in it. A link that already does, and
    /// one that is no relative path, stays as written.
    #[must_use]
    pub fn relink(&self, text: &str, old: &str, new: &str) -> String {
        self.relink_where(text, old, new, |_, _| true)
    }

    /// As [`Self::relink`], changing only a link for which `when` holds, given the path it names as
    /// written in `new` and the one it would name instead.
    #[must_use]
    pub fn relink_where(
        &self,
        text: &str,
        old: &str,
        new: &str,
        when: impl Fn(&str, &str) -> bool,
    ) -> String {
        let out = links(text, |target| {
            let end = target
                .find(|c: char| c == '#' || c.is_whitespace())
                .unwrap_or(target.len());
            let (path, rest) = target.split_at(end);
            if path.is_empty()
                || path.starts_with('<')
                || crate::path_text::is_absolute(path)
                || crate::archive::has_scheme(path)
            {
                return target.to_owned();
            }
            let named = self.now(&resolve(old, path));
            let as_is = resolve(new, path);
            if as_is == named || !when(&as_is, &named) {
                return target.to_owned();
            }
            let mut link = crate::migrate::relative(new, &named);
            if path.ends_with('/') {
                link.push('/');
            }
            format!("{link}{rest}")
        });
        if text.ends_with('\n') {
            out
        } else {
            out.trim_end_matches('\n').to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISPOSITIONS: &str = "fixed|ignored";
    const LOG: &str =
        "# Snag Log\n\n---\n\n- same · seen\n- done · fixed in abc\n- same · seen\n\n- other\n  wrapped\n";

    fn open(text: &str) -> Vec<Snag> {
        open_snags("s1", text, DISPOSITIONS, &BTreeSet::new())
    }

    fn line_for(snag: &Snag) -> String {
        reference(
            &snag.title,
            &format!("../snag-log.md#{}", anchor(&snag.identity)),
            "open",
            "2026-12-12",
        )
    }

    #[test]
    fn a_reference_is_read_back_as_it_was_written() {
        let line = super::reference(
            "Keep [the] column",
            "../../staging/drafts/keep it.md#carried-1a2b",
            "open",
            "2026-12-20",
        );
        let read = super::read_reference(&format!("  - {line}")).expect("a reference");
        assert_eq!(read.title, "Keep the column");
        assert_eq!(read.target, "../../staging/drafts/keep it.md#carried-1a2b");
        assert_eq!(
            (read.status.as_str(), read.date.as_str()),
            ("open", "2026-12-20")
        );
        assert_eq!(super::read_reference("- [x] **1. Done.**"), None);
    }

    #[test]
    fn an_item_carried_twice_went_where_its_last_reference_says() {
        let line = |draft: &str| format!("  - {}", reference("Dim", draft, "open", "2026-12-20"));
        let (earlier, own) = (line("old-aa11.md"), line("new-bb22.md"));
        let body = ["  - Dim it.", earlier.as_str(), own.as_str()];
        let target = reference_in(&body).map(|r| r.target);
        assert_eq!(target.as_deref(), Some("new-bb22.md"));
        assert_eq!(reference_in(&body[..1]), None);
    }

    #[test]
    fn two_snags_with_the_same_words_keep_their_own_identities_as_they_are_carried() {
        let before = open(LOG);
        assert_eq!(before.len(), 3);
        assert_ne!(before[0].identity, before[1].identity);
        let now = with_references(LOG, &[(before[0].clone(), line_for(&before[0]))]);
        let ids =
            |all: &[Snag]| -> Vec<String> { all.iter().map(|s| s.identity.clone()).collect() };
        assert_eq!(ids(&open(&now)), ids(&before[1..]));
        assert!(now.contains("- done · fixed in abc\n- same · seen\n\n- other\n  wrapped\n"));
        // A part of the log written after the first was filed holds a snag of its own.
        let gone = carried_snags(&now);
        let late = open_snags("s1", "- same · seen\n", DISPOSITIONS, &gone);
        assert_ne!(late[0].identity, before[0].identity);
    }

    /// The project's log once every open snag of `log` was copied there and none was referred to.
    fn copied(log: &str) -> String {
        open(log)
            .iter()
            .fold("# Snag Log\n\n---\n\n- mine\n".to_owned(), |out, s| {
                let from = format!("[night](shift.md#{})", anchor(&s.identity));
                out + &carried_entry(&s.text, &from) + "\n"
            })
    }

    fn settled(log: &str, project: &str) -> SnagPlan {
        let none = BTreeSet::new();
        settle_snags(
            log,
            open(log),
            &copied_snags("s1", project, "shift.md", str::to_owned),
            (DISPOSITIONS, &none),
            str::to_owned,
        )
    }

    fn steps(plan: &SnagPlan) -> Vec<&str> {
        plan.open
            .iter()
            .map(|(_, step)| match step {
                Step::There => "there",
                Step::Add => "add",
                Step::Instead(_) => "instead",
                Step::Both(_) => "both",
                Step::Unsure(_) => "unsure",
            })
            .collect()
    }

    #[test]
    fn an_edited_snag_takes_the_place_of_its_copy_and_a_new_one_is_added() {
        let project = copied(LOG);
        assert_eq!(steps(&settled(LOG, &project)), ["there"; 3]);
        // One of two alike is edited, one is retitled, and one is new.
        let edited = LOG
            .replacen("- same · seen\n", "- same · seen again, worse\n", 1)
            .replace("- other\n  wrapped", "- other one\n  wrapped twice")
            + "- brand new · today\n";
        let plan = settled(&edited, &project);
        assert_eq!(steps(&plan), ["instead", "there", "instead", "add"]);
        assert_eq!(plan.closed, []);

        let (snag, Step::Instead(copy)) = &plan.open[0] else {
            panic!("{plan:?}");
        };
        let entry = carried_entry(&snag.text, "[night](shift.md#x)");
        let now = with_copies(&project, &[(copy.clone(), Some(entry))]);
        assert_eq!(now.matches("- same · seen\n").count(), 1);
        assert_eq!(now.matches("- same · seen again, worse\n").count(), 1);
        assert!(now.contains("- mine\n"));
    }

    #[test]
    fn a_copy_is_never_overwritten_on_a_guess() {
        let project = copied(LOG);
        // The copy was edited too.
        let both = project.replacen("- other\n  wrapped\n", "- other\n  wrapped, mine\n", 1);
        let edited = LOG.replace("  wrapped", "  wrapped, worse");
        assert_eq!(steps(&settled(&edited, &both)), ["there", "there", "both"]);
        // Nothing in common: the original may have been rewritten, or removed and another added.
        let another = LOG.replace("- other\n  wrapped", "- paint dries slowly");
        assert_eq!(
            steps(&settled(&another, &project)),
            ["there", "there", "unsure"]
        );
        // Closed since it was copied, as it read or with more words.
        for closed in ["wrapped · fixed in abc", "wrapped worse · fixed in abc"] {
            let plan = settled(&LOG.replace("wrapped", closed), &project);
            assert_eq!(steps(&plan), ["there", "there"]);
            assert_eq!(plan.closed.len(), 1);
            let now = with_copies(&project, &[(plan.closed[0].clone(), None)]);
            assert!(!now.contains("other") && now.contains("- mine\n"));
        }
    }

    #[test]
    fn an_item_is_unfinished_until_its_own_reference_is_under_it() {
        let list = "# P\n\n## Items\n\n- [x] **1. A.** <!-- id: aa11 -->\n- [-] **2. B.** <!-- id: bb22 -->\n  - Do it.\n\n  - Verify: it.\n\n- [ ] **3. B.** <!-- id: cc33 -->\n\n## After\n\nWords.\n\n- [ ] **4. C.** <!-- id: dd44 -->\n";
        let all = blocks(list);
        assert_eq!(all.len(), 4);
        assert_eq!(all[2].text.lines().count(), 1);
        assert_eq!(all[1].text.lines().count(), 4);
        let target = format!("x.md#{}", anchor("one"));
        let now = with_note(
            list,
            &all[1],
            &reference("B", &target, all[1].status(), "d"),
        );
        assert!(now.contains(
            "  - Verify: it.\n  - Carried forward: [B](x.md#carried-one) · stopped at its budget when filed on d\n\n- [ ]"
        ));
        let open = |identity: &str| -> Vec<String> {
            blocks(&now)
                .into_iter()
                .filter(|b| b.is_unfinished(identity))
                .map(|b| b.id)
                .collect()
        };
        assert_eq!(open("one"), ["cc33", "dd44"]);
        assert_eq!(open("two"), ["bb22", "cc33", "dd44"]);
    }

    #[test]
    fn an_item_holds_every_line_up_to_the_next_one() {
        let code = "```bash\n## not a heading\n- [ ] not an item\n```";
        let first = format!(
            "- [ ] **1. A.** <!-- id: aa11 -->\n  - Run:\n\n{code}\n\nPlain words.\n\n- Verify: it runs."
        );
        let list = format!(
            "# P\n\n## Items\n\n{first}\n\n### Second half\n\n- [ ] **2. B.** <!-- id: bb22 -->\n```\nnever closed\n\n- [ ] **3. C.**\n\n## After\n\nwords\n"
        );
        let all = blocks(&list);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].text, first);
        assert!(all[1].text.ends_with("never closed"));
        let now = with_note(&list, &all[0], "R");
        assert!(now.contains("- Verify: it runs.\n  - R\n\n### Second half\n"));
    }

    #[test]
    fn links_follow_the_moved_folder_and_links_that_still_open_stay_as_written() {
        let m = Move {
            from: "shifts/night".into(),
            to: "filed/old/night".into(),
        };
        let page = "[a](receipts/a.md#x) [gone](nowhere.md) [p](../../inbox/d.md) [w](https://x.y) [s](../../shifts/night/b/ \"t\")\n";
        assert_eq!(
            m.relink(page, "shifts/night", "filed/old/night"),
            "[a](receipts/a.md#x) [gone](nowhere.md) [p](../../../inbox/d.md) [w](https://x.y) [s](b/ \"t\")\n"
        );
        assert_eq!(
            m.relink(
                "[r](../../receipts/a.md)",
                "shifts/night/inbox/decisions",
                "inbox/decisions"
            ),
            "[r](../../filed/old/night/receipts/a.md)"
        );
    }
}
