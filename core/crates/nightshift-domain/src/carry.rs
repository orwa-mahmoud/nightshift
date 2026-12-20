//! Carrying a shift's unfinished work forward when the shift is filed: the stable identity each
//! open decision, item and snag keeps at its new place, the reference left where it was, and which
//! entries of a list or a log are still to carry.

use crate::archive::{links, resolve};
use crate::inbox::{self, Inbox, Piece};
use crate::punch::{self, digest_bytes, ItemState};

/// How a reference to a carried record opens, at the place the record was.
pub const REFERENCE: &str = "Carried forward: [";
/// The header field, of a carried decision or draft, that names the record it was.
pub const SOURCE: &str = "source";
/// What the fragment of a carried snag's links starts with; its identity follows.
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

/// The fragment that names the snag `identity` in a link.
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
    /// Whether the item is open or stopped and nothing says it was carried yet.
    #[must_use]
    pub fn is_unfinished(&self) -> bool {
        self.state != ItemState::Ticked && !self.is_carried()
    }

    fn is_carried(&self) -> bool {
        self.text.lines().skip(1).any(|l| {
            l.strip_prefix("  - ")
                .is_some_and(|l| l.starts_with(REFERENCE))
        })
    }

    /// How the item stood, in the words a reference uses.
    #[must_use]
    pub fn status(&self) -> &'static str {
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

/// The items of the list `text`, each with its lines, in list order.
#[must_use]
pub fn blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.split('\n').collect();
    let heading = |l: &str| {
        l.strip_prefix("## Items")
            .is_some_and(|rest| rest.chars().all(char::is_whitespace))
    };
    let Some(first) = lines.iter().position(|l| heading(l)) else {
        return Vec::new();
    };
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut taking = false;
    for (at, line) in lines.iter().enumerate().skip(first + 1) {
        if line.starts_with("## ") {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        if punch::box_state(line).is_some() {
            taking = true;
            out.push((at, at + 1));
        } else if line.starts_with(char::is_whitespace) {
            if let Some(last) = out.last_mut().filter(|_| taking) {
                last.1 = at + 1;
            }
        } else {
            taking = false;
        }
    }
    out.into_iter()
        .filter_map(|(start, end)| {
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

/// The list `text` with `reference` as the last line under the item `block`, every other line as
/// it was.
#[must_use]
pub fn with_reference(text: &str, block: &Block, reference: &str) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let ending = if block.text.contains('\r') { "\r" } else { "" };
    lines.insert(
        block.end.min(lines.len()),
        format!("  - {reference}{ending}"),
    );
    let out = lines.join("\n");
    // The item was the last line of a list that ends without a line end.
    if block.end == lines.len() - 1 && !out.ends_with('\n') {
        return out + "\n";
    }
    out
}

/// One open entry of a snag log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snag {
    /// The entry as written, without the blank lines after it.
    pub text: String,
    pub identity: String,
    /// The finding in a few words, for a reference.
    pub title: String,
}

/// The entries of the log `text` with none of `dispositions`, each with its own identity: two
/// with the same words are told apart by their place among the entries and references that share
/// them, so carrying the first does not rename the second.
#[must_use]
pub fn open_snags(shift: &str, text: &str, dispositions: &str) -> Vec<Snag> {
    let read = inbox::read(text);
    let gone = carried_snags(&read);
    let mut out: Vec<Snag> = Vec::new();
    for piece in &read.pieces {
        let Piece::Entry { text, .. } = piece else {
            continue;
        };
        if inbox::handled(text, dispositions) {
            continue;
        }
        let words = text.trim_end();
        let identity = (1..=read.pieces.len() + 1)
            .map(|nth| identity(shift, Kind::Snag, &format!("{words}\n{nth}")))
            .find(|id| !gone.contains(id) && !out.iter().any(|s| s.identity == *id));
        out.extend(identity.map(|identity| Snag {
            text: words.to_owned(),
            identity,
            title: inbox::key(words),
        }));
    }
    out
}

/// The identities the references in a log name.
fn carried_snags(read: &Inbox) -> Vec<String> {
    read.pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Kept(line) if line.starts_with(REFERENCE) => named_snag(line),
            _ => None,
        })
        .collect()
}

/// The snag identity the links of `line` name.
fn named_snag(line: &str) -> Option<String> {
    let (_, rest) = line.split_once(&format!("#{ANCHOR}"))?;
    let id: String = rest
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    (!id.is_empty()).then_some(id)
}

/// Whether the log `text` holds the carried snag `identity`.
#[must_use]
pub fn holds_snag(text: &str, identity: &str) -> bool {
    text.lines().any(|l| {
        l.trim_start().starts_with("From: [") && named_snag(l).as_deref() == Some(identity)
    })
}

/// The log `text` with its first open entry that reads as `snag` replaced by `reference`; `None`
/// when no entry does.
#[must_use]
pub fn retire_snag(text: &str, snag: &Snag, dispositions: &str, reference: &str) -> Option<String> {
    let mut done = false;
    let mut out = String::new();
    for piece in inbox::read(text).pieces {
        let words = match piece {
            Piece::Entry { text, .. }
                if !done
                    && text.trim_end() == snag.text
                    && !inbox::handled(&text, dispositions) =>
            {
                done = true;
                let after = &text[text.trim_end().len()..];
                format!("{reference}{after}")
            }
            Piece::Entry { text, .. } | Piece::Kept(text) => text,
        };
        out.push_str(&words);
        out.push('\n');
    }
    done.then_some(out)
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

    #[test]
    fn two_snags_with_the_same_words_keep_their_own_identities_as_they_are_carried() {
        let before = open_snags("s1", LOG, DISPOSITIONS);
        assert_eq!(before.len(), 3);
        assert_ne!(before[0].identity, before[1].identity);
        let line = reference(
            "same",
            &format!("../snag-log.md#{}", anchor(&before[0].identity)),
            "open",
            "2026-12-12",
        );
        let now = retire_snag(LOG, &before[0], DISPOSITIONS, &line).unwrap();
        assert_eq!(open_snags("s1", &now, DISPOSITIONS), before[1..]);
        assert!(now.contains("- done · fixed in abc\n- same · seen\n\n- other\n  wrapped\n"));
    }

    #[test]
    fn an_item_is_unfinished_until_its_reference_is_under_it() {
        let list = "# P\n\n## Items\n\n- [x] **1. A.** <!-- id: aa11 -->\n- [-] **2. B.** <!-- id: bb22 -->\n  - Do it.\n\n  - Verify: it.\n\n- [ ] **3. B.** <!-- id: cc33 -->\n\n## After\n\n- [ ] not an item\n";
        let all = blocks(list);
        assert_eq!(all.len(), 3);
        assert_eq!(all[1].text.lines().count(), 4);
        let now = with_reference(list, &all[1], &reference("B", "x.md", all[1].status(), "d"));
        assert!(now.contains(
            "  - Verify: it.\n  - Carried forward: [B](x.md) · stopped at its budget when filed on d\n\n- [ ]"
        ));
        let open: Vec<String> = blocks(&now)
            .into_iter()
            .filter(Block::is_unfinished)
            .map(|b| b.id)
            .collect();
        assert_eq!(open, ["cc33"]);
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
