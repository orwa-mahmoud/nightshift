//! The punch list: the contract above `## Items`, and the items below it, each a checkbox line with
//! a label and, once Start has given it one, a permanent id in a trailing `<!-- id: … -->`.

use std::fmt;

use crate::budget;
use crate::item_closing;
use crate::line_ends::bare;
use crate::words::is_space;
use sha2::{Digest, Sha256};

use crate::fits;

/// Where an item stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemState {
    Open,
    Ticked,
    /// Closed at its hard budget: `- [-]`.
    Stopped,
}

impl ItemState {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Ticked => "ticked",
            Self::Stopped => "stopped",
        }
    }
}

/// One top-level item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub state: ItemState,
    pub label: String,
    pub id: String,
}

/// The item as a list of items names it: its id, and its label cut to one short line. An item
/// without an id goes by its label.
impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.id.is_empty() {
            return f.write_str(&self.label);
        }
        f.write_str(&fits::titled(&self.id, &self.label))
    }
}

/// The checkbox at the start of an item line, `- [ ]`, `- [x]`, `- [X]` or `- [-]`.
pub(crate) fn checkbox(line: &str) -> Option<ItemState> {
    let rest = line.strip_prefix("- [")?;
    let mut chars = rest.chars();
    let state = match chars.next()? {
        ' ' => ItemState::Open,
        'x' | 'X' => ItemState::Ticked,
        '-' => ItemState::Stopped,
        _ => return None,
    };
    (chars.next()? == ']').then_some(state)
}

/// The trailing `<!-- id: … -->` of a line: the byte where it starts (its leading spaces
/// included) and the id.
fn id_comment(line: &str) -> Option<(usize, String)> {
    let body = line.trim_end_matches(is_space);
    let body = body.strip_suffix("-->")?;
    let body = body.trim_end_matches(is_space);
    let id_start = body.rfind(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))? + 1;
    let id = &body[id_start..];
    if id.is_empty() {
        return None;
    }
    let before = body[..id_start].trim_end_matches(is_space);
    let before = before.strip_suffix("id:")?;
    let before = before.trim_end_matches(is_space);
    let open = before.strip_suffix("<!--")?;
    let start = open.trim_end_matches(is_space).len();
    Some((start, id.to_owned()))
}

/// The state an item line's checkbox gives it, when the line opens with one.
#[must_use]
pub fn box_state(line: &str) -> Option<ItemState> {
    checkbox(line)
}

/// The line without its trailing `<!-- id: … -->` and the spaces before it.
#[must_use]
pub fn without_id(line: &str) -> &str {
    id_comment(line).map_or(line, |(start, _)| &line[..start])
}

/// The id an item line carries, or empty.
#[must_use]
pub fn item_id(line: &str) -> String {
    id_comment(bare(line)).map_or_default(|(_, id)| id)
}

/// An item line's state, id and title: the text after its checkbox, without the id comment or
/// the bold around a whole title. A staged item carries no id yet.
#[must_use]
pub fn item_line(line: &str) -> Option<(ItemState, Option<String>, String)> {
    let state = box_state(line)?;
    let body = line[5..].trim_start_matches([' ', '\t']);
    let id = Some(item_id(body)).filter(|i| !i.is_empty());
    let raw = without_id(body).trim();
    let title = raw
        .strip_prefix("**")
        .and_then(|t| t.strip_suffix("**"))
        .map_or(raw, str::trim);
    Some((state, id, title.to_owned()))
}

/// Whether `id` has an item id's shape: lowercase letters and digits, at least one.
#[must_use]
pub fn is_item_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// The index just past a whitespace run starting at `at`, when there is at least one.
fn after_spaces(s: &str, at: usize) -> usize {
    at + s[at..]
        .chars()
        .take_while(|c| is_space(*c))
        .map(char::len_utf8)
        .sum::<usize>()
}

/// The leading number that numbers an item, as in `1 — Fix it` or `1 - Fix it`, with its dash.
fn numbering(line: &str) -> usize {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return 0;
    }
    let spaced = after_spaces(line, digits);
    let rest = &line[spaced..];
    for dash in ['—', '–'] {
        if let Some(tail) = rest.strip_prefix(dash) {
            let at = line.len() - tail.len();
            return after_spaces(line, at);
        }
    }
    if spaced > digits {
        if let Some(tail) = rest.strip_prefix('-') {
            let at = line.len() - tail.len();
            let end = after_spaces(line, at);
            if end > at {
                return end;
            }
        }
    }
    0
}

/// Cut `line` at the first whitespace run that `follows` matches right after.
fn cut_before(line: &str, follows: impl Fn(&str) -> bool) -> &str {
    let mut i = 0;
    while i < line.len() {
        let c = line[i..].chars().next().unwrap_or(' ');
        if is_space(c) {
            let end = after_spaces(line, i);
            if follows(&line[end..]) {
                return &line[..i];
            }
            i = end;
        } else {
            i += c.len_utf8();
        }
    }
    line
}

/// Where the bold `text` is in ends: at the first `**` that is no part of a name in code.
fn bold_end(text: &str) -> Option<usize> {
    let ends_words = |at: &usize| text[..*at].matches('`').count().is_multiple_of(2);
    text.match_indices("**")
        .map(|(at, _)| at)
        .find(ends_words)
        .or_else(|| text.find("**"))
}

/// An item's label: its number and title, without checkbox, emphasis, id or the explanation after
/// a dash.
#[must_use]
pub fn item_label(line: &str) -> String {
    let mut line = bare(line).to_owned();
    if let Some((start, _)) = id_comment(&line) {
        line.truncate(start);
    }
    if checkbox(&line).is_some() {
        let after = after_spaces(&line, 5);
        let rest = line[after..]
            .strip_prefix("**")
            .unwrap_or(&line[after..])
            .to_owned();
        line = rest;
    }
    let lead_end = numbering(&line);
    let lead = line[..lead_end].to_owned();
    let mut rest = line[lead_end..].to_owned();
    rest = cut_before(&rest, |tail| tail.starts_with('—')).to_owned();
    rest = cut_before(&rest, |tail| {
        tail.strip_prefix('-')
            .is_some_and(|t| t.starts_with(is_space))
    })
    .to_owned();
    if let Some(at) = bold_end(&rest) {
        rest.truncate(at);
    }
    let rest = rest.trim_end_matches(is_space);
    format!("{lead}{rest}")
}

/// Whether `line` is the `## Items` heading the items section opens with.
fn opens_items(line: &str) -> bool {
    line.strip_prefix("## Items")
        .is_some_and(|t| t.chars().all(is_space))
}

/// The lines from the `## Items` heading to the end, as Nightshift reads its items.
/// The lines from `## Items` to the end of the file.
pub fn items_section(text: &str) -> impl Iterator<Item = &str> {
    let mut on = false;
    text.lines().filter(move |line| {
        if !on {
            on = opens_items(line);
        }
        on
    })
}

/// Whether an item of the list goes on until the time is up, so the shift needs an end.
#[must_use]
pub fn is_open_ended(text: &str) -> bool {
    items_section(text).any(|line| line.contains("Ending: open-ended"))
}

/// Whether a line of the items section is an item [`items`] lists: a checkbox and a label.
fn is_item(line: &str) -> bool {
    checkbox(line).is_some() && !item_label(line).is_empty()
}

/// Whether the item with `label` and `id` is the one `want` names: by its whole label, its id or
/// its number.
#[must_use]
pub fn names(label: &str, id: &str, want: &str) -> bool {
    label == want || id == want || item_number(label) == want
}

/// Every item `want` names by its whole label, its id or its number, each with its place among
/// the items [`items`] lists, in list order.
#[must_use]
pub fn items_named(text: &str, want: &str) -> Vec<(usize, Item)> {
    items(text)
        .into_iter()
        .enumerate()
        .filter(|(_, item)| names(&item.label, &item.id, want))
        .collect()
}

/// The list with its `nth` item, as [`items`] counts them, ticked: that box becomes `x` and every
/// other byte stays as it was, line endings and trailing spaces included.
#[must_use]
pub fn with_item_ticked(text: &str, nth: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut on, mut seen) = (false, 0);
    for line in text.split_inclusive('\n') {
        // The line as `str::lines` gives it, which is how `items` reads the list.
        let bare = line.strip_suffix('\n').map_or(line, bare);
        on = on || opens_items(bare);
        let item = on && is_item(bare);
        if item && seen == nth {
            out.push_str("- [x]");
            out.push_str(&line[5..]);
        } else {
            out.push_str(line);
        }
        if item {
            seen += 1;
        }
    }
    out
}

/// Every top-level item with a label, in list order.
#[must_use]
pub fn items(text: &str) -> Vec<Item> {
    with_bodies(text)
        .into_iter()
        .map(|(item, _)| item)
        .collect()
}

/// Every item [`items`] lists, each with the lines under it up to the next box or section.
pub(crate) fn with_bodies(text: &str) -> Vec<(Item, Vec<&str>)> {
    let mut out: Vec<(Item, Vec<&str>)> = Vec::new();
    let mut inside = false;
    for line in items_section(text) {
        if let Some(state) = checkbox(line) {
            let label = item_label(line);
            inside = !label.is_empty();
            if inside {
                let id = item_id(line);
                out.push((Item { state, label, id }, Vec::new()));
            }
        } else if line.starts_with("## ") {
            inside = false;
        } else if let Some((_, body)) = out.last_mut().filter(|_| inside) {
            body.push(bare(line));
        }
    }
    out
}

/// Every id the list's items carry.
#[must_use]
pub fn item_ids(text: &str) -> Vec<String> {
    items_section(text)
        .filter(|line| checkbox(line).is_some())
        .map(item_id)
        .filter(|id| !id.is_empty())
        .collect()
}

/// That no item of the list has the id `said`, and the items it has.
#[must_use]
pub fn no_item(text: &str, said: &str) -> String {
    let named = items(text).into_iter().filter(|i| !i.id.is_empty());
    fits::ITEM.refusal(said, named)
}

/// That no open item of the list has the id `said`, and the open items it has.
#[must_use]
pub fn no_open_item(text: &str, said: &str) -> String {
    let open = items(text)
        .into_iter()
        .enumerate()
        .filter(|(nth, i)| !i.id.is_empty() && item_is_open_work(text, *nth, i))
        .map(|(_, i)| i);
    fits::OPEN_ITEM.refusal(said, open)
}

/// Whether the item `nth` of [`items`] was closed without being worked.
#[must_use]
pub fn item_is_closed(text: &str, nth: usize) -> bool {
    let lines: Vec<&str> = items_section(text).map(bare).collect();
    let mut seen = 0;
    for (at, line) in lines.iter().enumerate() {
        if !is_item(line) {
            continue;
        }
        if seen == nth {
            return closed_below(&lines, at);
        }
        seen += 1;
    }
    false
}

/// Whether `item`, at place `nth` of [`items`] of `text`, is still work to do: its box is open
/// and nobody closed it without working it.
#[must_use]
pub fn item_is_open_work(text: &str, nth: usize, item: &Item) -> bool {
    item.state == ItemState::Open && !item_is_closed(text, nth)
}

/// Whether the item whose line is at `at` in `lines` was closed without being worked.
fn closed_below(lines: &[&str], at: usize) -> bool {
    let body: Vec<&str> = lines[at + 1..]
        .iter()
        .copied()
        .take_while(|line| is_inside(line))
        .collect();
    item_closing::in_body(&body).is_some()
}

fn is_items_heading(line: &str) -> bool {
    line.strip_prefix("##")
        .map(|t| t.trim_start_matches(is_space))
        .and_then(|t| t.strip_prefix("Items"))
        .is_some_and(|t| t.chars().all(is_space))
}

/// The item lines and their sub-bullets: everything between the `## Items` heading and the next
/// `## ` heading, line endings flattened.
#[must_use]
pub fn item_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut on = false;
    for line in text.lines() {
        let line = bare(line);
        if !on {
            on = is_items_heading(line);
            continue;
        }
        if line.starts_with("## ") {
            break;
        }
        out.push(line.to_owned());
    }
    out
}

/// Everything above `## Items` except the gates block: the contract nobody edits while a shift is
/// armed.
#[must_use]
pub fn contract_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for line in text.lines() {
        let line = bare(line);
        let heading_rest = |name: &str| {
            line.strip_prefix("## ")
                .and_then(|t| t.strip_prefix(name))
                .is_some_and(|t| t.chars().all(is_space))
        };
        if heading_rest("Items") {
            break;
        }
        if heading_rest("Gates") {
            skip = true;
            continue;
        }
        if skip && line.starts_with("## ") {
            skip = false;
        }
        if !skip {
            out.push(line.to_owned());
        }
    }
    out
}

/// The items with every checkbox flattened to open and stopped items' `Stopped:` notes left out,
/// so a tick or a stop changes nothing and any other edit changes everything.
#[must_use]
pub fn items_normalised(text: &str) -> Vec<String> {
    item_lines(text)
        .into_iter()
        .filter(|line| {
            let indent = line.len() - line.trim_start_matches(is_space).len();
            let rest = line.trim_start_matches(is_space);
            !(indent > 0
                && rest.strip_prefix('-').is_some_and(|t| {
                    t.starts_with(is_space)
                        && t.trim_start_matches(is_space).starts_with("Stopped:")
                }))
        })
        .map(|line| match checkbox(&line) {
            Some(ItemState::Ticked | ItemState::Stopped) => format!("- [ ]{}", &line[5..]),
            _ => line,
        })
        .collect()
}

/// The `## Gates` block as written, its heading through the line before the next `## ` heading,
/// each line ended by a newline.
#[must_use]
pub fn gates_block(text: &str) -> String {
    let mut out = String::new();
    let mut on = false;
    for line in text.split_terminator('\n') {
        if !on {
            on = line
                .strip_prefix("## Gates")
                .is_some_and(|t| t.chars().all(is_space));
            if !on {
                continue;
            }
        } else if line.starts_with("## ") {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The item numbered `number` among `items`: the one its label numbers so, else the one at that place.
#[must_use]
pub fn numbered(items: &[Item], number: usize) -> Option<&Item> {
    items
        .iter()
        .find(|item| item_number(&item.label).parse() == Ok(number))
        .or_else(|| items.get(number.checked_sub(1)?))
}

/// The number an item is called by: its leading digits, or a code such as `P03`.
#[must_use]
pub fn item_number(label: &str) -> &str {
    let digits = label.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        return &label[..digits];
    }
    let letters = label.bytes().take_while(u8::is_ascii_alphabetic).count();
    let numbers = label[letters..]
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    if letters > 0 && numbers > 0 {
        return &label[..letters + numbers];
    }
    ""
}

/// One item with its indented lines, as written: the first still-open item when `want` is `None`,
/// else the first item whose label, id or number is `want`. Once every item is closed, `None` gives
/// the one that still holds an open box. Trailing blank lines are left out.
#[must_use]
pub fn item_text(text: &str, want: Option<&str>) -> Option<String> {
    // To the end of the file, as the clock-out gate counts its open items.
    let lines: Vec<&str> = text
        .lines()
        .map(bare)
        .skip_while(|line| !is_items_heading(line))
        .collect();
    let wanted = |at: usize, line: &str| {
        checkbox(line).is_some_and(|state| match want {
            None => state == ItemState::Open && !is_blank_box(line) && !closed_below(&lines, at),
            Some(want) => names(&item_label(line), &item_id(line), want),
        })
    };
    let at = lines
        .iter()
        .enumerate()
        .find_map(|(at, line)| wanted(at, line).then_some(at));
    let at = at.or_else(|| {
        want.is_none()
            .then(|| holds_an_open_box(&lines))
            .flatten()
            .filter(|&at| !closed_below(&lines, at) || checkbox(lines[at]).is_none())
    })?;
    let below = lines[at + 1..].iter().take_while(|line| is_inside(line));
    let block: Vec<&str> = std::iter::once(&lines[at]).chain(below).copied().collect();
    Some(block.join("\n").trim_end_matches('\n').to_owned())
}

/// Whether a line belongs to the item above it: it is indented or empty.
fn is_inside(line: &str) -> bool {
    line.is_empty() || line.starts_with(is_space)
}

/// Where the item stands that holds the first open box of `lines`: the box's own line when it
/// stands in no item.
fn holds_an_open_box(lines: &[&str]) -> Option<usize> {
    let boxed = lines
        .iter()
        .position(|line| open_box(line) && !is_blank_box(line))?;
    let above = lines[..=boxed].iter().rposition(|line| !is_inside(line));
    Some(
        above
            .filter(|&at| checkbox(lines[at]).is_some())
            .unwrap_or(boxed),
    )
}

/// The whole title of the item carrying `id`: its bold text, or the line after its checkbox, without
/// the id comment, trailing spaces trimmed.
#[must_use]
pub fn item_title_for(text: &str, id: &str) -> Option<String> {
    for line in text.lines() {
        let line = bare(line);
        if checkbox(line).is_none() {
            continue;
        }
        let Some((start, found)) = id_comment(line) else {
            continue;
        };
        if found != id {
            continue;
        }
        let head = &line[..start];
        let rest = &head[after_spaces(head, 5)..];
        let rest = match rest.strip_prefix("**") {
            Some(bold) => bold_end(bold).map_or(bold, |end| &bold[..end]),
            None => rest,
        };
        return Some(rest.trim_end_matches(is_space).to_owned());
    }
    None
}

/// The SHA-256 of lines, each ended by a newline, as 64 lowercase hex characters.
#[must_use]
pub fn digest(lines: &[String]) -> String {
    let mut hasher = Sha256::new();
    for line in lines {
        hasher.update(line.as_bytes());
        hasher.update(b"\n");
    }
    crate::digest::hex(&hasher.finalize())
}

/// Whether each item under `## Items` needs an id, in list order: it has none, or it is a copy of
/// another item's line, id and all. Of the items with one id the ticked one keeps it, since its
/// receipt goes by it, else the first. A blank box needs none.
fn needing_id(text: &str) -> Vec<bool> {
    let lines = item_lines(text);
    let boxes: Vec<_> = lines
        .iter()
        .filter_map(|line| Some((checkbox(line)?, line)))
        .collect();
    let found: Vec<(ItemState, String)> = boxes
        .iter()
        .map(|(state, line)| (*state, item_id(line)))
        .collect();
    let keeper = |id: &str| {
        let ticked =
            |(state, other): &(ItemState, String)| *state == ItemState::Ticked && other == id;
        found
            .iter()
            .position(ticked)
            .or_else(|| found.iter().position(|(_, other)| other == id))
    };
    found
        .iter()
        .enumerate()
        .map(|(n, (_, id))| {
            let is_named = !id.is_empty() && keeper(id) == Some(n);
            !is_named && !is_blank_box(boxes[n].1)
        })
        .collect()
}

/// How many items under `## Items` still need an id of their own.
#[must_use]
pub fn items_without_id(text: &str) -> usize {
    needing_id(text).into_iter().filter(|needs| *needs).count()
}

/// The list with each item that needs an id of its own given the next of `ids`, in order; every
/// other line as it was, line endings included.
#[must_use]
pub fn assign_ids(text: &str, ids: &[String]) -> String {
    let mut out = String::with_capacity(text.len() + ids.len() * 16);
    let mut pool = ids.iter();
    let mut needs = needing_id(text).into_iter();
    let (mut on, mut done) = (false, false);
    for raw in text.split_inclusive('\n') {
        let (body, newline) = raw.strip_suffix('\n').map_or((raw, ""), |b| (b, "\n"));
        let (line, cr) = body.strip_suffix('\r').map_or((body, ""), |l| (l, "\r"));
        if !on {
            on = is_items_heading(line);
            out.push_str(raw);
            continue;
        }
        if line.starts_with("## ") {
            on = false;
            done = true;
        }
        if !done && checkbox(line).is_some() && needs.next() == Some(true) {
            if let Some(id) = pool.next() {
                use std::fmt::Write as _;
                let words = without_id(line);
                put!(out, "{words} <!-- id: {id} -->{cr}{newline}");
                continue;
            }
        }
        out.push_str(raw);
    }
    out
}

/// A fresh id from four random bytes: a letter, then three letters or digits.
#[must_use]
pub fn id_from_bytes(bytes: [u8; 4]) -> String {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
    const BOTH: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut id = String::with_capacity(4);
    id.push(char::from(LETTERS[usize::from(bytes[0]) % 26]));
    for b in &bytes[1..] {
        id.push(char::from(BOTH[usize::from(*b) % 36]));
    }
    id
}

/// The id that `words` give, the same one every time they are read.
#[must_use]
pub fn id_from_words(words: &str) -> String {
    let digest = Sha256::digest(words.as_bytes());
    id_from_bytes([digest[0], digest[1], digest[2], digest[3]])
}

static TITLE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"^#\s+Punch\s+List\s*(—|–|-|:)\s*(.*\S)\s*$").expect("compiles")
});

/// The shift's name from the list's title, `# Punch List — <name>`: the first line that is not
/// blank, a quote or a comment.
#[must_use]
pub fn shift_name(text: &str) -> String {
    first_words(text)
        .and_then(|line| TITLE.captures(line))
        .map_or_default(|c| c[2].to_owned())
}

/// The shift's name from the list's title, or `otherwise` when the list names none.
#[must_use]
pub fn shift_name_or(text: &str, otherwise: &str) -> String {
    let name = shift_name(text);
    if name.is_empty() {
        otherwise.to_owned()
    } else {
        name
    }
}

/// The list under another title: its own title line replaced, or one put above a list with none.
#[must_use]
pub fn titled(text: &str, name: &str) -> String {
    let title = format!("# Punch List — {name}");
    match first_words(text).filter(|line| TITLE.is_match(line)) {
        Some(line) => text.replacen(line, &title, 1),
        None => format!("{title}\n\n{text}"),
    }
}

/// The first line of a list that is not blank, a quote or a comment.
fn first_words(text: &str) -> Option<&str> {
    let mut in_comment = false;
    for line in crate::line_ends::without_mark(text).split('\n') {
        let line = crate::line_ends::bare(line);
        if in_comment {
            in_comment = !line.contains("-->");
            continue;
        }
        let lead = line.trim_start();
        if lead.is_empty() || lead.starts_with('>') {
            continue;
        }
        if lead.starts_with("<!--") {
            in_comment = !line.contains("-->");
            continue;
        }
        return Some(line);
    }
    None
}

/// The id of the item called `label`, or empty.
#[must_use]
pub fn item_id_for(text: &str, label: &str) -> String {
    items(text)
        .into_iter()
        .find(|i| i.label == label)
        .map_or_default(|i| i.id)
}

/// The budget an item states for itself on an indented `- Budget:` line, or empty.
#[must_use]
pub fn item_budget(text: &str, label: &str) -> String {
    item_field(text, label, budget::LINE_NAME)
}

/// What opens and closes a code block.
pub(crate) const FENCES: [&str; 2] = ["```", "~~~"];

/// The `lines` outside every code block, the marks that open and close one left out too.
fn outside_code<'a>(lines: impl Iterator<Item = &'a str>) -> impl Iterator<Item = &'a str> {
    let mut fence: Option<&str> = None;
    lines.filter(move |line| {
        let mark = FENCES.into_iter().find(|f| line.trim().starts_with(f));
        let inside = fence.is_some();
        if !inside {
            fence = mark;
        } else if fence == mark {
            fence = None;
        }
        !inside && mark.is_none()
    })
}

/// All the evidence an item asks for, a line each, or empty: the words beside every indented
/// `- Evidence:`, and the lines under it up to the next bullet that is no deeper. A code block shows
/// something and asks for nothing, so its lines are left out.
#[must_use]
pub fn item_evidence(text: &str, label: &str) -> String {
    let under_the_item = items_section(text)
        .skip_while(|line| checkbox(line).is_none() || item_label(line) != label)
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with(is_space));
    let mut asked: Vec<String> = Vec::new();
    // How deep the `- Evidence:` bullet stands whose lines are being read.
    let mut field: Option<usize> = None;
    for line in outside_code(under_the_item) {
        let words = line.trim();
        let depth = line.len() - line.trim_start().len();
        if let Some(value) = bullet_value(line, "Evidence:") {
            field = Some(field.map_or(depth, |outer| outer.min(depth)));
            asked.push(value);
            continue;
        }
        let opens_bullet = words.starts_with("- ") || words.starts_with("* ");
        if opens_bullet && field.is_some_and(|outer| depth <= outer) {
            field = None;
        }
        if field.is_some() {
            asked.push(words.to_owned());
        }
    }
    asked.retain(|line| !line.is_empty());
    asked.join("\n")
}

/// The value of an item's first indented `- <name>:` line, or empty.
#[must_use]
pub fn item_field(text: &str, label: &str, name: &str) -> String {
    let tag = format!("{name}:");
    let mut inside = false;
    for line in items_section(text) {
        if checkbox(line).is_some() {
            inside = item_label(line) == label;
            continue;
        }
        if line.chars().next().is_some_and(|c| !c.is_whitespace()) {
            inside = false;
        }
        if !inside {
            continue;
        }
        if let Some(value) = bullet_value(line, &tag) {
            return value;
        }
    }
    String::new()
}

/// The value of a `- <tag>` bullet line, at any indent.
fn bullet_value(line: &str, tag: &str) -> Option<String> {
    let plain = crate::line_ends::bare(line);
    let rest = plain.trim_start().strip_prefix('-')?;
    if !rest.starts_with(|c: char| c.is_whitespace()) {
        return None;
    }
    let value = rest.trim_start().strip_prefix(tag)?;
    Some(value.trim_start().to_owned())
}

/// The list with the box of the item called `label` set to `mark` (` `, `x` or `-`).
#[must_use]
pub fn set_box(text: &str, label: &str, mark: char) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            if checkbox(line).is_some() && item_label(line) == label {
                format!("- [{mark}]{}", &line[5..])
            } else {
                line.to_owned()
            }
        })
        .collect()
}

/// Every top-level item in list order: whether it is closed (ticked or stopped), and its label,
/// empty when the label cannot be read.
#[must_use]
pub fn items_any(text: &str) -> Vec<(bool, String)> {
    items_section(text)
        .filter_map(|line| {
            let state = checkbox(line)?;
            Some((state != ItemState::Open, item_label(line)))
        })
        .collect()
}

/// Whether `line` is a box with nothing after it, not even an id: what an editor leaves below a list
/// when its last line was ended.
#[must_use]
pub fn is_blank_box(line: &str) -> bool {
    line.trim_start()
        .strip_prefix('-')
        .and_then(|rest| rest.trim_start().strip_prefix('['))
        .and_then(|rest| rest.split_once(']'))
        .is_some_and(|(_, words)| words.trim().is_empty())
}

/// How many lines of the items section are boxes in a state: `' '` open, `'x'` ticked (either
/// case), `'-'` stopped. Indented sub-boxes count, as the shell's count does; a blank one is no item.
/// An item closed without being worked is left out of the open count: its box stays as it was.
#[must_use]
pub fn count_boxes(text: &str, state: char) -> usize {
    let lines: Vec<&str> = items_section(text).collect();
    let mut n = 0;
    let mut at = 0;
    while at < lines.len() {
        if is_item(lines[at]) {
            let closed = closed_below(&lines, at);
            let end = at
                + 1
                + lines[at + 1..]
                    .iter()
                    .take_while(|line| is_inside(line))
                    .count();
            if !(closed && state == ' ') {
                n += lines[at..end]
                    .iter()
                    .filter(|line| box_in_state(line, state))
                    .count();
            }
            at = end;
            continue;
        }
        if box_in_state(lines[at], state) {
            n += 1;
        }
        at += 1;
    }
    n
}

/// Whether `line` is a box in `state`: `' '` open, `'x'` ticked, `'-'` stopped. A blank one is no
/// item.
fn box_in_state(line: &str, state: char) -> bool {
    if is_blank_box(line) {
        return false;
    }
    let rest = line.trim_start();
    let Some(rest) = rest.strip_prefix('-') else {
        return false;
    };
    let rest = rest.trim_start();
    let mut c = rest.chars();
    if c.next() != Some('[') {
        return false;
    }
    let mark = c.next();
    let close = c.next() == Some(']');
    close
        && match state {
            ' ' => mark.is_some_and(char::is_whitespace),
            'x' => matches!(mark, Some('x' | 'X')),
            other => mark == Some(other),
        }
}

/// The list as the clock-out gate records it, so a later reading can name what moved:
/// `contract<TAB><digest>`, then `item<TAB><key><TAB><label><TAB><text>` per item. The key is the
/// item's id, or its label when it has none; the text is the item and its sub-bullets with ticks
/// flattened, lines joined by a unit separator, without the blank lines that trail it. A line that
/// closes the item is no part of what it asks for, so it is left out as its box's mark is.
#[must_use]
pub fn list_view(text: &str) -> Vec<String> {
    let mut out = vec![format!("contract\t{}", digest(&contract_lines(text)))];
    let mut current: Option<(String, String, String)> = None;
    let flush = |cur: &mut Option<(String, String, String)>, out: &mut Vec<String>| {
        if let Some((key, label, mut body)) = cur.take() {
            while let Some(at) = body
                .rfind('\u{1f}')
                .filter(|at| body[at + 1..].chars().all(char::is_whitespace))
            {
                body.truncate(at);
            }
            out.push(format!("item\t{key}\t{label}\t{body}"));
        }
    };
    let box_line = |l: &str| {
        let b = l.as_bytes();
        l.starts_with("- [")
            && b.len() >= 5
            && matches!(b[3], b' ' | b'x' | b'X' | b'-')
            && b[4] == b']'
    };
    for line in items_normalised(text) {
        if box_line(&line) {
            flush(&mut current, &mut out);
            let label = item_label(&line).replace('\t', " ");
            let id = item_id(&line);
            let key = if id.is_empty() { label.clone() } else { id };
            let body = ID_TAIL.replace(&line, "").replace('\t', " ");
            current = Some((key, label, body));
        } else if let Some((_, _, body)) = current
            .as_mut()
            .filter(|_| !item_closing::is_closing(&line))
        {
            body.push('\u{1f}');
            body.push_str(&line.replace('\t', " "));
        }
    }
    flush(&mut current, &mut out);
    out
}

/// An item as a view of the list holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewItem {
    /// Its id, or its label when it has none.
    pub key: String,
    pub label: String,
    /// Its own line and the lines under it.
    pub text: String,
}

/// The items of a view [`list_view`] wrote, in the list's order.
#[must_use]
pub fn view_items(view: &[String]) -> Vec<ViewItem> {
    view.iter()
        .filter_map(|row| {
            let mut fields = row.split('\t');
            (fields.next() == Some("item")).then(|| {
                let mut next = || fields.next().unwrap_or_default().to_owned();
                ViewItem {
                    key: next(),
                    label: next(),
                    text: next().replace('\u{1f}', "\n"),
                }
            })
        })
        .collect()
}

/// `view`, a list as [`list_view`] recorded it, once Nightshift wrote the contract `was` as `is`: no change
/// of what the list asks for. `None` when the view is of another contract, whose change is still to be told.
#[must_use]
pub fn view_rewritten(view: &[String], was: &str, is: &str) -> Option<Vec<String>> {
    let (was, is) = (list_view(was).swap_remove(0), list_view(is).swap_remove(0));
    let at = view.iter().position(|row| *row == was)?;
    let mut view = view.to_vec();
    view[at] = is;
    Some(view)
}

static ID_TAIL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"[[:space:]]*<!--[[:space:]]*id:[[:space:]]*[a-z0-9]+[[:space:]]*-->[[:space:]]*$",
    )
    .expect("the id comment pattern compiles")
});

/// One change between two views of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListChange {
    /// `contract`, `added`, `removed`, `reworded` or `moved`.
    pub kind: String,
    /// The item's id, or its label when it has none; empty for the contract.
    pub key: String,
    /// The item's label; empty for the contract.
    pub label: String,
}

/// The items in both views whose place among those the two share is another one now.
fn moved(
    items: &[(String, String, String)],
    after_keys: &[String],
    seen: &[String],
) -> Vec<ListChange> {
    let before_shared: Vec<&String> = items
        .iter()
        .map(|(key, _, _)| key)
        .filter(|key| after_keys.contains(key))
        .collect();
    let after_shared: Vec<&String> = after_keys
        .iter()
        .filter(|key| items.iter().any(|(was, _, _)| was == *key))
        .collect();
    let place = |keys: &[&String], key: &String| keys.iter().position(|k| *k == key);
    items
        .iter()
        .filter(|(key, _, _)| seen.contains(key))
        .filter(|(key, _, _)| place(&before_shared, key) != place(&after_shared, key))
        .map(|(key, label, _)| ListChange {
            kind: "moved".to_owned(),
            key: key.clone(),
            label: label.clone(),
        })
        .collect()
}

/// What moved between two views: `contract`, or `added`, `removed`, `reworded` or `moved` with
/// the item, items in the later list's order, then the removed ones. An item is the same item by
/// its key, or by its label when its id was added or dropped. A reorder of items whose bodies
/// stay is `moved`.
#[must_use]
pub fn list_changes(before: &[String], after: &[String]) -> Vec<ListChange> {
    let fields = |l: &str| l.split('\t').map(str::to_owned).collect::<Vec<_>>();
    let mut before_contract = String::new();
    let mut items: Vec<(String, String, String)> = Vec::new();
    for l in before {
        let f = fields(l);
        match f.first().map(String::as_str) {
            Some("contract") => before_contract = f.get(1).cloned().unwrap_or_default(),
            Some("item") => items.push(view_item(&f)),
            _ => {}
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut after_keys: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for l in after {
        let f = fields(l);
        match f.first().map(String::as_str) {
            Some("contract") => {
                let now = f.get(1).cloned().unwrap_or_default();
                if !before_contract.is_empty() && now != before_contract {
                    out.push(ListChange {
                        kind: "contract".to_owned(),
                        key: String::new(),
                        label: String::new(),
                    });
                }
            }
            Some("item") => {
                let (matched, change) = item_change(&items, &mut seen, view_item(&f));
                after_keys.push(matched);
                out.extend(change);
            }
            _ => {}
        }
    }
    out.extend(moved(&items, &after_keys, &seen));
    for (key, label, _) in &items {
        if !seen.contains(key) {
            out.push(ListChange {
                kind: "removed".to_owned(),
                key: key.clone(),
                label: label.clone(),
            });
        }
    }
    out
}

/// A view's item line as `(key, label, text)`.
fn view_item(f: &[String]) -> (String, String, String) {
    (
        f.get(1).cloned().unwrap_or_default(),
        f.get(2).cloned().unwrap_or_default(),
        f.get(3).cloned().unwrap_or_default(),
    )
}

/// The key the later item is, and what moved for it against the earlier `items`: added or
/// reworded. An item whose key the earlier view lacks is matched by label; `seen` gathers the
/// keys found.
fn item_change(
    items: &[(String, String, String)],
    seen: &mut Vec<String>,
    (mut key, label, body): (String, String, String),
) -> (String, Option<ListChange>) {
    if !items.iter().any(|i| i.0 == key) {
        if let Some(k) = items
            .iter()
            .find(|i| i.1 == label)
            .map(|i| i.0.clone())
            .filter(|k| !seen.contains(k))
        {
            key = k;
        }
    }
    let Some(earlier) = items.iter().rev().find(|i| i.0 == key) else {
        return (
            key.clone(),
            Some(ListChange {
                kind: "added".to_owned(),
                key,
                label,
            }),
        );
    };
    seen.push(key.clone());
    let change = (earlier.2 != body).then(|| ListChange {
        kind: "reworded".to_owned(),
        key: key.clone(),
        label,
    });
    (key, change)
}

/// Whether a line is an open box, `- [ ]`, at any indent.
fn open_box(line: &str) -> bool {
    let rest = line.trim_start();
    let Some(rest) = rest.strip_prefix('-') else {
        return false;
    };
    let mut c = rest.trim_start().chars();
    c.next() == Some('[') && c.next().is_some_and(char::is_whitespace) && c.next() == Some(']')
}

/// Whether a line at the margin was meant as an open item, and no reader takes it for one: its
/// bullet is `*`, `+` or a number, or its box or the space before it is not written as `- [ ]`.
fn misses_the_item_shape(line: &str) -> bool {
    let after_bullet = line.strip_prefix(['-', '*', '+']).or_else(|| {
        line.trim_start_matches(|c: char| c.is_ascii_digit())
            .strip_prefix(['.', ')'])
    });
    let boxed = after_bullet
        .and_then(|rest| rest.trim_start().strip_prefix('['))
        .and_then(|rest| rest.trim_start().strip_prefix(']'));
    // `[](…)` is a link.
    checkbox(line).is_none() && boxed.is_some_and(|rest| !rest.starts_with('('))
}

/// The lines under `## Items` a person meant as open items and no reader takes for one, in order.
#[must_use]
pub fn unread_items(text: &str) -> Vec<&str> {
    items_section(text)
        .filter(|line| misses_the_item_shape(line))
        .map(str::trim_end)
        .collect()
}

/// What a list's first open box is called: the item's label, or, once only boxes inside items are
/// open, the words of the first of those. Empty when none is open.
#[must_use]
pub fn first_open(text: &str) -> String {
    items(text)
        .into_iter()
        .enumerate()
        .find(|(nth, i)| item_is_open_work(text, *nth, i))
        .map_or_else(|| first_open_inside(text), |(_, i)| i.label)
}

/// The words of the first open box below an item that is not closed, or in no item. Empty when none is
/// open.
fn first_open_inside(text: &str) -> String {
    let lines: Vec<&str> = items_section(text).collect();
    let mut at = 0;
    while at < lines.len() {
        let is_own = is_item(lines[at]);
        let below = lines[at + 1..].iter().take_while(|line| is_inside(line));
        let end = at + 1 + if is_own { below.count() } else { 0 };
        let first = lines[at..end]
            .iter()
            .find(|line| open_box(line) && !is_blank_box(line))
            .filter(|_| !is_own || !closed_below(&lines, at))
            .and_then(|line| line.split_once(']'));
        if let Some((_, words)) = first {
            return without_id(words).trim().to_owned();
        }
        at = end;
    }
    String::new()
}

/// The open boxes of a list whose `## Items` heading is missing or written another way, so that none
/// of them is an item.
#[must_use]
pub fn boxes_without_heading(text: &str) -> usize {
    if text.lines().any(opens_items) {
        return 0;
    }
    open_boxes_anywhere(text)
}

/// Every open box in a file with no `## Items` heading: a work order.
#[must_use]
pub fn open_boxes_anywhere(text: &str) -> usize {
    text.lines().filter(|l| open_box(l)).count()
}

/// The open drafts on a drafting table: the boxes below its first `---` rule, since the fenced
/// item-shape example sits above it.
#[must_use]
pub fn open_drafts(text: &str) -> usize {
    text.lines()
        .skip_while(|l| l.trim_end() != "---")
        .skip(1)
        .filter(|l| open_box(l))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_the_number_and_title_without_its_explanation() {
        assert_eq!(
            item_label("- [ ] **1. Fix the resolver.** <!-- id: ab12 -->"),
            "1. Fix the resolver."
        );
        assert_eq!(
            item_label("- [x] 3 — Ship it — after review"),
            "3 — Ship it"
        );
        assert_eq!(item_label("- [-] P03 - Trim the log - later"), "P03");
        assert_eq!(
            item_label("- [ ] **4. Pass `**kwargs` on.** Later."),
            "4. Pass `**kwargs` on."
        );
        assert_eq!(item_id("- [ ] x <!--  id:  k7q2  -->  \r"), "k7q2");
        assert_eq!(item_id("- [ ] x <!-- id: K7 -->"), "");
    }

    #[test]
    fn the_next_item_is_one_the_gate_holds_for_under_a_later_heading_too() {
        let list = "## Items\n\n- [x] **1. A.**\n\n## Phase 2\n\n- [ ] **2. B.**\n  - Do it.\n\n## Phase 3\n";
        assert_eq!(count_boxes(list, ' '), 1);
        let item = Some("- [ ] **2. B.**\n  - Do it.".to_owned());
        assert_eq!(item_text(list, None), item);
        assert_eq!(item_text(list, Some("2")), item);
    }

    #[test]
    fn boxes_under_a_heading_written_another_way_are_told() {
        assert_eq!(
            boxes_without_heading("# P\n\n## items:\n\n- [ ] A\n- [ ] B\n"),
            2
        );
        assert_eq!(boxes_without_heading("# P\n\n## Items\n\n- [ ] A\n"), 0);
    }

    #[test]
    fn a_box_left_open_inside_a_ticked_item_is_named() {
        let list = "## Items\n\n- [x] **1. A.**\n  - [ ] Its last part\n";
        assert_eq!(count_boxes(list, ' '), 1);
        assert_eq!(first_open(list), "Its last part");
        let item = "- [x] **1. A.**\n  - [ ] Its last part";
        assert_eq!(item_text(list, None).as_deref(), Some(item));
    }

    #[test]
    fn a_blank_box_an_editor_left_is_no_item() {
        let list = "## Items\n\n- [x] **1. A.** <!-- id: aa11 -->\n- [ ] \n";
        assert_eq!(count_boxes(list, ' '), 0);
        assert_eq!(item_text(list, None), None);
        assert_eq!(items_without_id(list), 0);
        // An item whose words were taken out is still one.
        let emptied = "## Items\n\n- [ ] <!-- id: aa11 -->\n";
        assert_eq!(count_boxes(emptied, ' '), 1);
    }

    #[test]
    fn ids_go_only_to_items_without_one() {
        let list = "# T\n\n## Items\n\n- [ ] **1. A.**\r\n- [x] **2. B.** <!-- id: bb22 -->\n  - sub\n## Later\n- [ ] C\n";
        assert_eq!(items_without_id(list), 1);
        let next = assign_ids(list, &["aa11".to_owned()]);
        assert!(next.contains("- [ ] **1. A.** <!-- id: aa11 -->\r\n"));
        assert!(next.ends_with("## Later\n- [ ] C\n"));
        assert_eq!(
            items(&next)
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["aa11", "bb22", ""]
        );
    }

    #[test]
    fn an_open_item_written_another_way_is_told_apart_from_one_that_reads() {
        let list = "* [ ] above\n## Items\n- [ ] A\n* [ ] B\n1. [ ] C\n- [] D\n-[ ] E\n- [x] F\n  - [ ] part of F\n- [](link)\n- plain\n";
        assert_eq!(
            unread_items(list),
            ["* [ ] B", "1. [ ] C", "- [] D", "-[ ] E"]
        );
    }

    #[test]
    fn a_copied_item_gets_an_id_of_its_own() {
        let list = "## Items\n\n- [ ] A <!-- id: aa11 -->\n- [ ] B <!-- id: aa11 -->\n- [ ] C <!-- id: cc33 -->\n- [x] D <!-- id: cc33 -->\n";
        assert_eq!(items_without_id(list), 2);
        let next = assign_ids(list, &["bb22".to_owned(), "ee55".to_owned()]);
        assert_eq!(item_ids(&next), ["aa11", "bb22", "ee55", "cc33"]);
        assert_eq!(items_without_id(&next), 0);
    }

    #[test]
    fn a_tick_does_not_move_the_items_digest() {
        let open = "## Items\n- [ ] A <!-- id: aa11 -->\n";
        let ticked = "## Items\n- [x] A <!-- id: aa11 -->\n";
        assert_eq!(
            digest(&items_normalised(open)),
            digest(&items_normalised(ticked))
        );
        assert_eq!(
            digest(&[]),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn closing_an_item_or_taking_it_back_is_no_change_of_what_it_asks() {
        let open = "## Items\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Do it.\n";
        let closed = format!("{open}  - Closed as already done by the owner on 2026-12-29\n");
        assert_eq!(list_view(open), list_view(&closed));
        let reworded = closed.replace("Do it.", "Do it twice.");
        assert_eq!(
            list_changes(&list_view(&closed), &list_view(&reworded)).len(),
            1
        );
    }

    #[test]
    fn a_closed_item_is_not_open_work() {
        let text = "## Items\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Closed as already done by the owner on 2026-12-29\n- [ ] **2. Two.** <!-- id: bb22 -->\n";
        assert!(item_is_closed(text, 0));
        assert!(!item_is_closed(text, 1));
        let listed = items(text);
        assert!(!item_is_open_work(text, 0, &listed[0]));
        assert!(item_is_open_work(text, 1, &listed[1]));
        assert_eq!(first_open(text), "2. Two.");
        assert_eq!(count_boxes(text, ' '), 1);
        assert!(item_text(text, None).is_some_and(|t| t.contains("2. Two.")));
        let done = "## Items\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Closed as already done by the owner on 2026-12-29\n";
        assert_eq!(first_open(done), "");
        assert_eq!(count_boxes(done, ' '), 0);
        assert_eq!(item_text(done, None), None);
    }

    #[test]
    fn a_reorder_with_the_same_bodies_is_moved() {
        let first = list_view(
            "## Items\n- [ ] **1. A.** <!-- id: aa11 -->\n- [ ] **2. B.** <!-- id: bb22 -->\n",
        );
        let swapped = list_view(
            "## Items\n- [ ] **1. B.** <!-- id: bb22 -->\n- [ ] **2. A.** <!-- id: aa11 -->\n",
        );
        let moved: Vec<_> = list_changes(&first, &swapped)
            .into_iter()
            .filter(|c| c.kind == "moved")
            .map(|c| c.key)
            .collect();
        assert_eq!(moved, ["aa11", "bb22"]);
        assert_eq!(list_changes(&first, &first), []);
    }
}
