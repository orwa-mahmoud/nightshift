//! Carrying a shift's unfinished work forward when the shift is filed: the stable identity each
//! open decision, item and snag keeps at its new place, the reference left where it was, and which
//! items of a list are still to carry.

use crate::archive::{links, resolve};
use crate::fence::Fences;
use crate::item_closing::{self, Closing};
use crate::punch::{self, ItemState};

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
    crate::digest::sha256_hex(text.as_bytes())
        .chars()
        .take(DIGITS)
        .collect()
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

/// The list `text` without the owner's mark under the item `block`, every other line as it was.
#[must_use]
pub fn without_owner_mark(text: &str, block: &Block) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let start = block.end.saturating_sub(block.text.lines().count());
    if let Some(at) = (start..block.end.min(lines.len()))
        .rev()
        .find(|&i| item_closing::is_owner_mark(&lines[i]))
    {
        lines.remove(at);
    }
    lines.join("\n")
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

/// The identity the links of `line` name.
fn named(line: &str) -> Option<String> {
    let (_, rest) = line.split_once(&format!("#{ANCHOR}"))?;
    let id: String = rest
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    (!id.is_empty()).then_some(id)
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
            let mut link = crate::path_text::relative(new, &named);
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
