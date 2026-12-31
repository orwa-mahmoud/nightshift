//! A punch list kept as files: `contract.md` with the person's own words, `gates.md` with the gates,
//! `rules.json` with who works it, and one file for each item in `items/`. A list written earlier has
//! its gates and who works it in `contract.md`. Every reader works on the list as one text, the
//! contract, then `## Shift` and `## Gates`, then `## Items`, then the items; the two ways between that text and the files are here, so nothing
//! else knows how the files are written.
//!
//! An item's file opens with its title, then one box that is its state and carries its permanent id,
//! then everything the item says. The number its file's name opens with is its place in the order.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::archive::{has_scheme, links};
use crate::fence::Fences;
use crate::naming::{slug, title};
use crate::own_parts::{put_together, taken_apart, OwnParts};
use crate::path_text::is_absolute;
use crate::punch::{self, ItemState};
use crate::{line_ends, nav};

/// The file with the contract.
pub const CONTRACT_FILE: &str = "contract.md";
/// The file an earlier layout kept the whole list in.
pub const ONE_FILE_LIST: &str = "punch-list.md";
/// The folder with a file for each item.
pub const ITEMS_FOLDER: &str = "items";
/// The page a person starts from, built from the other files.
pub const HOME_FILE: &str = "README.md";
/// The heading the items stand under in the list read as one text.
const ITEMS_HEADING: &str = "## Items";
/// How far an item's own lines stand in under it in the list read as one text.
const INDENT: &str = "  ";
/// The words beside the box that is an item's state.
const DONE: &str = "Done";
const STOPPED: &str = "Stopped";

/// One item's file: its name and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemFile {
    pub name: String,
    pub text: String,
}

/// The files of one list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListFiles {
    pub contract: String,
    /// The gates and who works the list; `None` for a list that has both in its contract.
    pub own: Option<OwnParts>,
    pub items: Vec<ItemFile>,
}

fn blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// Whether `line` is the heading the items stand under.
fn opens_items(line: &str) -> bool {
    line.strip_prefix("##")
        .is_some_and(|rest| rest.trim() == "Items")
}

/// Whether `text` is a whole list: it has the heading the items stand under.
#[must_use]
pub fn has_items_heading(text: &str) -> bool {
    text.lines().any(opens_items)
}

/// The lines without the blank ones at either end.
fn trimmed<'a>(lines: &'a [&'a str]) -> &'a [&'a str] {
    let from = lines.iter().position(|l| !blank(l)).unwrap_or(lines.len());
    let to = lines
        .iter()
        .rposition(|l| !blank(l))
        .map_or(from, |at| at + 1);
    &lines[from..to]
}

/// The text of the file at hand as every reader of the list takes it: its navigation left out, its
/// lines ended by a line feed alone.
fn plain(text: &str) -> String {
    nav::without(line_ends::without_mark(text)).replace("\r\n", "\n")
}

/// The place in the order that the name of an item's file gives it; a name with no number goes last.
#[must_use]
pub fn place(name: &str) -> u64 {
    let digits = name.bytes().take_while(u8::is_ascii_digit).count();
    name[..digits].parse().unwrap_or(u64::MAX)
}

/// The order of two items' files, by the names they have.
#[must_use]
pub fn by_place(a: &str, b: &str) -> Ordering {
    place(a).cmp(&place(b)).then_with(|| a.cmp(b))
}

/// The box that is an item's state: its state and its id. Its words say nothing else, so a box among
/// the item's own lines is never taken for it.
fn state_line(line: &str) -> Option<(ItemState, String)> {
    let state = punch::box_state(line)?;
    let words = punch::without_id(&line[5..]).trim();
    let id = punch::item_id(line);
    let says_state = [DONE, STOPPED]
        .iter()
        .any(|word| words.eq_ignore_ascii_case(word))
        || words.is_empty() && !id.is_empty();
    says_state.then_some((state, id))
}

/// What an item's file says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// `None` in a file whose box is gone or cannot be read: such an item is not done.
    pub state: Option<ItemState>,
    pub id: String,
    pub title: String,
    pub body: Vec<String>,
}

/// The item the file `name` holds.
#[must_use]
pub fn page(name: &str, text: &str) -> Page {
    let text = plain(text);
    let lines: Vec<&str> = text.lines().collect();
    let lines = trimmed(&lines);
    let own = |lines: &[&str]| -> Vec<String> {
        trimmed(lines).iter().map(|l| (*l).to_owned()).collect()
    };
    let Some((first, rest)) = lines.split_first() else {
        return Page {
            state: None,
            id: String::new(),
            title: named_by(name),
            body: Vec::new(),
        };
    };
    if let Some((state, id, _)) = punch::item_line(first).filter(|_| is_pasted(first)) {
        return Page {
            state: Some(state),
            id: id.unwrap_or_default(),
            title: bare(punch::without_id(&first[5..])),
            body: own(&dedented(rest)),
        };
    }
    let (title, rest) = first
        .strip_prefix("# ")
        .map_or((named_by(name), lines), |title| (bare(title), rest));
    let rest = trimmed(rest);
    let state = rest.first().and_then(|line| state_line(line));
    let body = if state.is_some() { &rest[1..] } else { rest };
    let (state, id) = state.map_or((None, String::new()), |(state, id)| (Some(state), id));
    Page {
        state,
        id,
        title,
        body: own(body),
    }
}

/// Whether an item's file holds the item as the list read as one text has it, as somebody pastes it.
#[must_use]
pub fn is_pasted(text: &str) -> bool {
    let text = plain(text);
    text.lines()
        .find(|l| !blank(l))
        .is_some_and(|l| punch::item_line(l).is_some() && state_line(l).is_none())
}

/// The title a file with none goes by: the words of its name.
fn named_by(name: &str) -> String {
    name.strip_suffix(".md").unwrap_or(name).to_owned()
}

/// A title without the bold around all of it.
fn bare(title: &str) -> String {
    let title = title.trim();
    title
        .strip_prefix("**")
        .and_then(|t| t.strip_suffix("**"))
        .filter(|t| !t.contains("**"))
        .unwrap_or(title)
        .trim()
        .to_owned()
}

/// The lines under an item as its own file has them. A code block moves as a whole by what its fence
/// stands in, and what follows a point that does not stand in keeps its place under that one.
fn dedented<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let fences = Fences::of(lines);
    let mut flush = false;
    let mut out = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let fence = fences.around(at);
        flush = flush || fence.is_none() && points(line);
        let as_written = flush || fence.is_some_and(|from| !lines[from].starts_with([' ', '\t']));
        out.push(if as_written { line } else { outdented(line) });
    }
    out
}

/// Whether `line` is a point of a list at the very start of the line.
fn points(line: &str) -> bool {
    ["- ", "* ", "+ "].iter().any(|mark| line.starts_with(mark))
}

fn outdented(line: &str) -> &str {
    line.strip_prefix(INDENT)
        .or_else(|| line.strip_prefix('\t'))
        .or_else(|| line.strip_prefix(' '))
        .unwrap_or(line)
}

/// `text` with the target of each link that names a file from its folder written by `to`.
fn relinked(text: &str, to: impl Fn(&str) -> String) -> String {
    let now = links(text, |target| {
        let elsewhere = target.is_empty()
            || target.starts_with('#')
            || is_absolute(target)
            || has_scheme(target);
        if elsewhere {
            target.to_owned()
        } else {
            to(target.strip_prefix("./").unwrap_or(target))
        }
    });
    // One line comes back as one line.
    now.strip_suffix('\n')
        .filter(|_| !text.ends_with('\n'))
        .map_or(now.clone(), str::to_owned)
}

/// `text` of an item's file as the contract's folder reads it: its links go from there.
fn from_contract(text: &str) -> String {
    relinked(text, |target| {
        target
            .strip_prefix("../")
            .map_or_else(|| format!("{ITEMS_FOLDER}/{target}"), str::to_owned)
    })
}

/// `text` written beside the contract as an item's file has it.
fn from_items(text: &str) -> String {
    relinked(text, |target| {
        target
            .strip_prefix(ITEMS_FOLDER)
            .and_then(|rest| rest.strip_prefix('/'))
            .map_or_else(|| format!("../{target}"), str::to_owned)
    })
}

fn mark(state: ItemState) -> char {
    match state {
        ItemState::Open => ' ',
        ItemState::Ticked => 'x',
        ItemState::Stopped => '-',
    }
}

fn id_comment(id: &str) -> String {
    if id.is_empty() {
        String::new()
    } else {
        format!(" <!-- id: {id} -->")
    }
}

impl Page {
    /// The item with each of its links going from the folder `write` writes them for.
    fn moved(&self, write: fn(&str) -> String) -> Self {
        let body = if self.body.is_empty() {
            Vec::new()
        } else {
            let text = write(&self.body.join("\n"));
            text.split('\n').map(str::to_owned).collect()
        };
        Self {
            state: self.state,
            id: self.id.clone(),
            title: write(&self.title),
            body,
        }
    }

    /// The item as the list read as one text has it.
    #[must_use]
    pub fn block(&self) -> String {
        let title = if self.title.contains("**") {
            self.title.clone()
        } else {
            format!("**{}**", self.title)
        };
        let state = self.state.unwrap_or(ItemState::Open);
        let mut out = format!("- [{}] {title}{}\n", mark(state), id_comment(&self.id));
        for line in &self.body {
            if !blank(line) {
                out.push_str(INDENT);
                out.push_str(line);
            }
            out.push('\n');
        }
        out
    }

    /// The text of the item's file.
    #[must_use]
    pub fn text(&self) -> String {
        let state = self.state.unwrap_or(ItemState::Open);
        let word = if state == ItemState::Stopped {
            STOPPED
        } else {
            DONE
        };
        let mut out = format!(
            "# {}\n\n- [{}] {word}{}\n",
            self.title,
            mark(state),
            id_comment(&self.id)
        );
        if !self.body.is_empty() {
            out.push('\n');
        }
        for line in &self.body {
            out.push_str(line);
            out.push('\n');
        }
        out
    }

    /// The name of the item's file at the place `place`, counted from 1: the place, the words of its
    /// title and its id, as a receipt is named.
    #[must_use]
    pub fn file_name(&self, place: usize) -> String {
        // The label as the item's line in the list gives it.
        let label = punch::item_label(&format!("- [ ] {}", self.title));
        let words = slug(&title(&label));
        let parts = [format!("{place:02}"), words, self.id.clone()];
        let named: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        format!("{}.md", named.join("-"))
    }
}

/// What keeps the item in the file `name` from being read, in words that say how to mend it.
#[must_use]
pub fn damage(name: &str, text: &str) -> Option<(String, &'static str)> {
    page(name, text).state.is_none().then(|| {
        (
            format!("{ITEMS_FOLDER}/{name} has no box that says whether the item is done"),
            "write `- [ ] Done` on a line of its own under the title, with the item's id after it, and leave every other line as it is",
        )
    })
}

/// The list as one text: the contract, the heading, then every item in the order of its file's name.
#[must_use]
pub fn composed(files: &ListFiles) -> String {
    let contract = plain(&files.contract);
    let mut out = match &files.own {
        Some(own) => put_together(&contract, own),
        None => contract.trim_end().to_owned() + "\n",
    };
    if !has_items_heading(&out) {
        put!(out, "\n{ITEMS_HEADING}\n");
    }
    let mut items: Vec<&ItemFile> = files.items.iter().collect();
    items.sort_by(|a, b| by_place(&a.name, &b.name));
    for item in items {
        out.push('\n');
        out.push_str(&page(&item.name, &item.text).moved(from_contract).block());
    }
    out
}

/// What a line below the items' heading is, outside a code block.
enum Below {
    /// The box that opens an item.
    Item,
    /// The heading of a section after the items.
    Section,
    /// The items' heading once more, or a box with nothing in it.
    Nothing,
    /// Words of what stands above it.
    Words,
}

impl Below {
    fn of(line: &str) -> Self {
        let blank_box = punch::is_blank_box(line);
        if opens_items(line) || (blank_box && !line.starts_with(char::is_whitespace)) {
            Self::Nothing
        } else if line.starts_with("## ") {
            Self::Section
        } else if punch::box_state(line).is_some() && !blank_box {
            Self::Item
        } else {
            Self::Words
        }
    }
}

/// The parts of a list written as one text: its contract, and each item as its own file has it. What
/// stands under `## Items` before the first item, and the words of a section after the items, belong to the
/// contract; a box is an item wherever below that heading it stands, but for the lines of a code block,
/// which are the words of the item they stand in.
#[must_use]
pub fn parts(text: &str) -> (String, Vec<Page>) {
    let text = plain(text);
    let lines: Vec<&str> = text.lines().collect();
    let heading = lines.iter().position(|l| opens_items(l));
    let (above, below) = heading.map_or((&lines[..], &lines[..0]), |at| {
        (&lines[..at], &lines[at + 1..])
    });
    let mut items: Vec<Vec<&str>> = Vec::new();
    let mut in_item = false;
    let mut kept: Vec<&str> = Vec::new();
    let below = without_guidance(below);
    let fences = Fences::of(&below);
    for (at, line) in below.iter().copied().enumerate() {
        let line_is = if fences.covers(at) {
            Below::Words
        } else {
            Below::of(line)
        };
        match line_is {
            Below::Words => match items.last_mut().filter(|_| in_item) {
                Some(item) => item.push(line),
                None => kept.push(line),
            },
            Below::Item => {
                in_item = true;
                items.push(vec![line]);
            }
            Below::Section => {
                in_item = false;
                kept.push(line);
            }
            Below::Nothing => in_item = false,
        }
    }
    let mut contract = above.join("\n").trim_end().to_owned();
    contract.push('\n');
    let kept = trimmed(&kept);
    if !kept.is_empty() {
        contract.push('\n');
        contract.push_str(&kept.join("\n"));
        contract.push('\n');
    }
    let items = items
        .iter()
        .map(|lines| page("", &(lines.join("\n") + "\n")).moved(from_items))
        .collect();
    (contract, items)
}

/// The lines of the list `text`, as they are written in it, that `kept`, a list read from its files,
/// does not hold: how somebody knows that nothing goes with the file `text` was read from. What a
/// list is written with and says nothing itself, such as the items' heading, is none.
#[must_use]
pub fn lost(text: &str, kept: &str) -> Vec<String> {
    let key = |line: &str| {
        relinked(line.trim(), str::to_owned)
            .replace("**", "")
            .replace("- [X]", "- [x]")
    };
    let mut have: BTreeMap<String, usize> = BTreeMap::new();
    for line in plain(kept).lines() {
        *have.entry(key(line)).or_default() += 1;
    }
    let text = plain(text);
    let lines: Vec<&str> = text.lines().collect();
    without_guidance(&lines)
        .into_iter()
        .filter(|line| !blank(line) && !opens_items(line) && !punch::is_blank_box(line))
        .filter(|line| match have.get_mut(&key(line)) {
            Some(left) if *left > 0 => {
                *left -= 1;
                false
            }
            _ => true,
        })
        .map(str::to_owned)
        .collect()
}

/// What of the list `text` a program cannot place by reading its lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unclear {
    /// The headings that items stand under, other than the items' own. The files keep no such
    /// groups, so what a heading says of its items is not for a program to write.
    pub groups: Vec<String>,
    /// The boxes no reader takes for an item: another mark in the box, or another sign before it.
    pub boxes: Vec<String>,
    /// The boxes of a list that has no heading for its items.
    pub loose: Vec<String>,
}

/// How deep a heading at the very start of `line` is; `None` for any other line.
fn heading_level(line: &str) -> Option<usize> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    ((1..=6).contains(&level) && line[level..].starts_with(' ')).then_some(level)
}

/// Whether `line` opens with a box as an item does and is none: `- [~] …`, `* [ ] …` or `1. [ ] …`.
fn is_unclear_box(line: &str) -> bool {
    let numbered = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let sign = if numbered.len() < line.len() {
        numbered.strip_prefix(['.', ')'])
    } else {
        line.strip_prefix(['-', '*', '+'])
    };
    let boxed = sign
        .and_then(|rest| rest.trim_start().strip_prefix('['))
        .and_then(|rest| rest.split_once(']'));
    boxed.is_some_and(|(mark, words)| {
        // `- [1] …` names a source, and `- [a](b)` is a link.
        let is_mark = mark.chars().count() <= 1 && !mark.starts_with(|c: char| c.is_ascii_digit());
        is_mark && words.starts_with([' ', '\t']) && !blank(words)
    }) && punch::box_state(line).is_none()
}

/// What of the list `text` is for somebody to place by its meaning.
#[must_use]
pub fn unclear(text: &str) -> Unclear {
    let text = plain(text);
    let lines: Vec<&str> = text.lines().collect();
    let fences = Fences::of(&lines);
    let is_item = |line: &str| punch::box_state(line).is_some() && !punch::is_blank_box(line);
    let mut found = Unclear::default();
    let mut below = false;
    let mut headings: Vec<(usize, &str)> = Vec::new();
    for (at, line) in lines.iter().copied().enumerate() {
        if fences.covers(at) {
            continue;
        }
        if opens_items(line) {
            below = true;
            headings.clear();
        } else if !below {
            if is_item(line) {
                found.loose.push(line.to_owned());
            }
        } else if let Some(level) = heading_level(line) {
            headings.retain(|(above, _)| *above < level);
            headings.push((level, line));
        } else if is_item(line) {
            let groups = headings.drain(..).map(|(_, heading)| heading.to_owned());
            found.groups.extend(groups);
        } else if is_unclear_box(line) {
            found.boxes.push(line.to_owned());
        }
    }
    // With a heading, a box above it is a line of the contract.
    if below {
        found.loose.clear();
    }
    found
}

/// The comment an earlier template put under the heading, which told how to write an item there.
const GUIDANCE: &str = "<!-- Empty until you put work here";

/// `lines` without that comment.
fn without_guidance<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let mut inside = false;
    lines
        .iter()
        .copied()
        .filter(|line| {
            inside = inside || line.trim_start().starts_with(GUIDANCE);
            let of_it = inside;
            if inside && line.contains("-->") {
                inside = false;
            }
            !of_it
        })
        .collect()
}

/// The files a list written as one text is kept in.
#[must_use]
pub fn split(text: &str) -> ListFiles {
    let mut files = split_whole(text);
    let (contract, own) = taken_apart(&files.contract);
    files.contract = contract;
    files.own = Some(own);
    files
}

/// As [`split`], with everything above the items left in the contract, as it is written.
#[must_use]
pub fn split_whole(text: &str) -> ListFiles {
    let (contract, items) = parts(text);
    ListFiles {
        contract,
        own: None,
        items: items
            .iter()
            .enumerate()
            .map(|(n, item)| ItemFile {
                name: item.file_name(n + 1),
                text: item.text(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "# Punch List — Night\n\nRules.\n\n## Gates\n\n- lint\n\n## Items\n\n\
        - [x] **1. Read the bank file.** <!-- id: k7ly -->\n  - Reads both formats.\n\n    ```text\n    a\n    ```\n  - Verify: `npm test`\n\n\
        - [ ] **2. Say what is missing.** <!-- id: m4tz -->\n  - [ ] A first step\n\n\
        - [-] **3. Wait** for the rate — if there is one <!-- id: q2w3 -->\n  - Stopped: 2026-01-01\n";

    #[test]
    fn a_list_reads_the_same_from_its_files() {
        let files = split_whole(LIST);
        assert_eq!(composed(&files), LIST);
        let names: Vec<&str> = files.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "01-read-the-bank-file-k7ly.md",
                "02-say-what-is-missing-m4tz.md",
                "03-wait-q2w3.md"
            ]
        );
        assert_eq!(
            files.contract,
            "# Punch List — Night\n\nRules.\n\n## Gates\n\n- lint\n"
        );
        assert_eq!(
            files.items[0].text,
            "# 1. Read the bank file.\n\n- [x] Done <!-- id: k7ly -->\n\n- Reads both formats.\n\n  ```text\n  a\n  ```\n- Verify: `npm test`\n"
        );
        assert_eq!(punch::items(&composed(&files)), punch::items(LIST));
    }

    #[test]
    fn the_box_of_a_step_is_never_taken_for_the_state_of_its_item() {
        let text = "# 1. One\n\n- [x] A first step\n- [ ] Another\n";
        let page = page("01-one.md", text);
        assert_eq!(page.state, None);
        assert_eq!(page.body, ["- [x] A first step", "- [ ] Another"]);
        assert!(page.block().starts_with("- [ ] **1. One**\n"));
        assert!(damage("01-one.md", text).is_some());
        assert!(damage("01-one.md", "").is_some());
        assert_eq!(damage("01-one.md", "# 1. One\n\n- [ ] Done\n"), None);
    }

    #[test]
    fn navigation_line_ends_and_an_item_written_the_other_way_change_nothing() {
        let written = "# 1. One\r\n\r\n- [ ] Done <!-- id: a1b2 -->\r\n\r\n- Words.\r\n";
        let shown = nav::set(written, "[Home](../README.md)");
        let block = "- [ ] **1. One** <!-- id: a1b2 -->\n  - Words.\n";
        for text in [written, &shown, block] {
            assert_eq!(page("01-one-a1b2.md", text).block(), block);
        }
    }

    #[test]
    fn what_stands_around_the_items_stays_with_the_contract() {
        let text = "# Punch List — Night\n\n## Items\n\n<!-- Empty until you put work here,\n  so -->\n\nIn this order.\n\n- [ ] One\n\n## Notes\n\nKept.\n\n- [ ] Two\n";
        let (contract, items) = parts(text);
        assert_eq!(
            contract,
            "# Punch List — Night\n\nIn this order.\n\n## Notes\n\nKept.\n"
        );
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["One", "Two"]);
    }

    #[test]
    fn a_code_block_and_a_point_that_does_not_stand_in_keep_their_shape() {
        let list = "# Night\n\n## Items\n\n- [ ] **1. Run.** <!-- id: a1b2 -->\n  - Run:\n\n```yaml\n## steps\n- tags: one\n  after.\n- [ ] nor this\n```\n\n- Verify: it runs.\n  - Twice.\n\n- [ ] **2. Paint.** <!-- id: c3d4 -->\n";
        let files = split_whole(list);
        assert_eq!(files.items.len(), 2);
        assert_eq!(files.contract, "# Night\n");
        assert_eq!(
            files.items[0].text,
            "# 1. Run.\n\n- [ ] Done <!-- id: a1b2 -->\n\n- Run:\n\n```yaml\n## steps\n- tags: one\n  after.\n- [ ] nor this\n```\n\n- Verify: it runs.\n  - Twice.\n"
        );
        assert_eq!(lost(list, &composed(&files)), Vec::<String>::new());
        assert_eq!(punch::items(&composed(&files)).len(), 2);
    }

    #[test]
    fn a_link_reaches_the_same_file_from_the_list_and_from_the_file_of_its_item() {
        let list = "# Night\n\n## Items\n\n- [ ] **1. As [asked](inbox/a.md).** <!-- id: a1b2 -->\n  - From [a draft](../../staging/drafts/b.md#top), after [this](items/02-c.md).\n\n  - See [the site](https://a.b/c) and `[x](y.md)`.\n";
        let files = split_whole(list);
        assert_eq!(
            files.items[0].text,
            "# 1. As [asked](../inbox/a.md).\n\n- [ ] Done <!-- id: a1b2 -->\n\n- From [a draft](../../../staging/drafts/b.md#top), after [this](02-c.md).\n\n- See [the site](https://a.b/c) and `[x](y.md)`.\n"
        );
        assert_eq!(composed(&files), list);
    }

    #[test]
    fn items_stand_in_the_order_of_their_numbers() {
        let file = |name: &str| ItemFile {
            name: name.to_owned(),
            text: format!("# {name}\n\n- [ ] Done\n"),
        };
        let files = ListFiles {
            contract: "# Night\n".to_owned(),
            own: None,
            items: ["100-c.md", "02-a.md", "note.md", "11-b.md"]
                .map(file)
                .to_vec(),
        };
        let labels: Vec<String> = punch::items(&composed(&files))
            .into_iter()
            .map(|i| i.label)
            .collect();
        assert_eq!(labels, ["02-a.md", "11-b.md", "100-c.md", "note.md"]);
    }

    #[test]
    fn what_only_somebody_can_place_is_told_from_what_reads() {
        let text = "# A\n\n- [x] agreed\n\n## Items\n\n### Before\n\n- [x] **1. One**\n  - [~] a step\n- [1] a source\n- [a](b.md)\n\n### After\n\n- [ ] **2. Two**\n- [~] **3. Three**\n* [ ] **4. Four**\n1. [ ] a step\n\n```text\n- [~] shown\n```\n\n## Notes\n\n### Of the day\n\nWords.\n";
        let found = unclear(text);
        assert_eq!(found.groups, ["### Before", "### After"]);
        assert_eq!(
            found.boxes,
            ["- [~] **3. Three**", "* [ ] **4. Four**", "1. [ ] a step"]
        );
        assert_eq!(found.loose, Vec::<String>::new());
        let filed = "# A\n\n- [x] **1. One**\n";
        assert_eq!(unclear(filed).loose, ["- [x] **1. One**"]);
    }

    #[test]
    fn no_line_of_a_list_is_lost_in_its_files() {
        let text = "# Punch List — A\n\n> Rules.\n\n## Items\n\nA word first.\n\n- [X] **1. One** <!-- id: ab12 -->\n  - Verify: [it](./x.md)\n    - [ ] a nested box\n\n  ```\n  code\n  ```\nText between.\n- [-] Two\n\n## Notes\n\nLast words.\n";
        let files = split_whole(text);
        assert_eq!(files.items.len(), 2);
        assert_eq!(lost(text, &composed(&files)), Vec::<String>::new());
        let mut short = files.clone();
        short.items.pop();
        assert_eq!(lost(text, &composed(&short)), ["- [-] Two"]);
        // A line that is there once in the files and twice in the list is lost once.
        let twice = text.replace("Last words.", "Last words.\nLast words.");
        assert_eq!(lost(&twice, &composed(&files)), ["Last words."]);
        assert_eq!(unclear(text), Unclear::default());
        let grouped = format!("{text}\n## Later\n\n- [ ] Three\n");
        assert_eq!(unclear(&grouped).groups, ["## Later"]);
    }
}
