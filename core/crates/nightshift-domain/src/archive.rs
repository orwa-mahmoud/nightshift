//! Filing a shift: the folder name a layout gives it, the links a filed record keeps pointing at
//! the right places, and which review entries a filed record does not hold yet.

use std::collections::HashSet;

use crate::fence::Fences;
use crate::naming::{is_device, short_name};

/// How a shift's folder is named when the settings name no layout: by the name on its plan's
/// title line, as `shifts/<name>/` and `archive/<name>/`.
pub const DEFAULT_FOLDER_LAYOUT: &str = "name";

/// Whether `id` is a shift's identity: a filing that could not learn one, and the index entry
/// written from it, say so in its place.
#[must_use]
pub fn is_known_id(id: &str) -> bool {
    !matches!(id, "" | "unknown" | "unavailable")
}

/// The folder layout a setting names, or the default when it names none or one there is not.
#[must_use]
pub fn folder_layout(setting: &str) -> &str {
    if matches!(setting, "date" | "shift" | "name" | "date-name") {
        setting
    } else {
        DEFAULT_FOLDER_LAYOUT
    }
}

/// The first folder name a layout gives a shift, before any `-shift-N`: `shift-<id>`, the name's
/// slug, `<date>-<slug>`, or the date for a shift whose name can name no folder.
#[must_use]
pub fn named_base(layout: &str, date: &str, id: &str, name: &str) -> String {
    if layout == "shift" && is_known_id(id) {
        return format!("shift-{id}");
    }
    let s = short_name(name);
    match layout {
        "name" if !s.is_empty() && !is_device(&s) => s,
        "date-name" if !s.is_empty() => format!("{date}-{s}"),
        _ => date.to_owned(),
    }
}

/// A path relative to `dir`, with `.` and inner `..` steps resolved.
#[must_use]
pub fn resolve(dir: &str, path: &str) -> String {
    let joined = if dir.is_empty() {
        path.to_owned()
    } else {
        format!("{dir}/{path}")
    };
    let mut out: Vec<&str> = Vec::new();
    for seg in joined.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." && out.last().is_some_and(|l| *l != "..") {
            out.pop();
            continue;
        }
        out.push(seg);
    }
    out.join("/")
}

/// Where a filed record's relative links point: `back` climbs from the filed copy to the state
/// folder, `dir` is the copy's folder inside the archive folder, `live` the folder the record
/// was kept in live (relative to the state folder), and `moved` holds every path filed there. A
/// link resolves from `live`; what it names that is filed is linked inside the archive folder,
/// and anything else where it is live.
pub struct Relocation<'a> {
    pub back: String,
    pub dir: String,
    pub live: String,
    pub moved: &'a HashSet<String>,
}

impl Relocation<'_> {
    fn repoint(&self, target: &str) -> String {
        let (path, frag) = target
            .find('#')
            .map_or((target, ""), |h| (&target[..h], &target[h..]));
        if path.is_empty() || crate::path_text::is_absolute(path) || self.moved.contains(path) {
            return target.to_owned();
        }
        if has_scheme(path) {
            return target.to_owned();
        }
        let rel = resolve(&self.live, path);
        if rel.is_empty() {
            return target.to_owned();
        }
        let filed = crate::layout::filed_rel(&rel);
        if self.moved.contains(filed) {
            let inside = crate::path_text::relative(&self.dir, filed);
            return if inside == path {
                target.to_owned()
            } else {
                format!("{inside}{frag}")
            };
        }
        format!("{}{rel}{frag}", self.back)
    }

    /// The record with its relative links repointed for where its copy sits.
    #[must_use]
    pub fn relocate(&self, text: &str) -> String {
        let back = if self.back.is_empty() || self.back.ends_with('/') {
            self.back.clone()
        } else {
            format!("{}/", self.back)
        };
        let dir = self.dir.strip_suffix('/').unwrap_or(&self.dir).to_owned();
        let live = self.live.strip_suffix('/').unwrap_or(&self.live).to_owned();
        let me = Relocation {
            back,
            dir,
            live,
            moved: self.moved,
        };
        links(text, |target| me.repoint(target))
    }
}

/// The text with the target of every link replaced by what `repoint` gives for it, code spans and
/// fenced blocks left as written.
pub fn links(text: &str, mut repoint: impl FnMut(&str) -> String) -> String {
    let mut out = String::new();
    let lines: Vec<&str> = text.split_terminator('\n').collect();
    let code = Fences::of(&lines);
    for (at, &line) in lines.iter().enumerate() {
        if code.covers(at) {
            out.push_str(line);
        } else if let Some(def) = reference(line) {
            for part in [def.0.as_str(), &repoint(def.1), def.2] {
                out.push_str(part);
            }
        } else {
            out.push_str(&line_links(line, &mut repoint));
        }
        out.push('\n');
    }
    out
}

/// Stands where the target of a link that goes stood, until the link becomes its words. No page a
/// person or an agent writes holds it.
const GONE: &str = "\u{0}";

/// `line` with each link that ends in `mark` turned into its own words.
fn without_marked(line: &str, mark: &str) -> String {
    let mut line = line.to_owned();
    while let Some(close) = line.find(mark) {
        line.replace_range(close..close + mark.len(), "");
        if let Some(open) = opening(&line[..close]) {
            let from = open - usize::from(line[..open].ends_with('!'));
            line.replace_range(from..=open, "");
        }
    }
    line
}

/// The text with every link whose target is `gone` turned into its own words, and every other one as
/// written. `None` when it has no such link.
#[must_use]
pub fn unlinked(text: &str, mut gone: impl FnMut(&str) -> bool) -> Option<String> {
    let mut any = false;
    let marked = links(text, |target| {
        let goes = gone(target);
        any |= goes;
        if goes { GONE } else { target }.to_owned()
    });
    if !any {
        return None;
    }
    let mark = format!("]({GONE})");
    let mut out = String::new();
    for line in marked.lines() {
        // A definition's own line is the link; nothing is left of it.
        if reference(line).is_some_and(|(_, target, _)| target == GONE) {
            continue;
        }
        out.push_str(&without_marked(line, &mark));
        out.push('\n');
    }
    if !text.ends_with('\n') {
        out.pop();
    }
    Some(out)
}

/// Where the words of the link that ends `before` open, brackets within them paired.
fn opening(before: &str) -> Option<usize> {
    let mut within = 0_usize;
    for (at, c) in before.char_indices().rev() {
        match c {
            ']' => within += 1,
            '[' if within == 0 => return Some(at),
            '[' => within -= 1,
            _ => {}
        }
    }
    None
}

fn line_links(line: &str, repoint: &mut impl FnMut(&str) -> String) -> String {
    let b = line.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'`' {
            let close = code_span_end(b, i);
            out.push_str(&line[i..close]);
            i = close;
            continue;
        }
        if let Some(stop) = link_target_end(b, i) {
            out.push_str("](");
            out.push_str(&repoint(&line[i + 2..stop]));
            out.push(')');
            i = stop + 1;
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// A reference definition `[label]: target rest` split into its head, target and tail.
fn reference(line: &str) -> Option<(String, &str, &str)> {
    let lead = line.len() - line.trim_start().len();
    let rest = line[lead..].strip_prefix('[')?;
    let close = rest.find(']')?;
    let after = rest[close + 1..].strip_prefix(':')?;
    let target_and_tail = after.trim_start();
    if target_and_tail.is_empty() {
        return None;
    }
    let head = format!("{}]: ", &line[..lead + 1 + close]);
    let (target, tail) = target_and_tail
        .find(char::is_whitespace)
        .map_or((target_and_tail, ""), |w| {
            (&target_and_tail[..w], &target_and_tail[w..])
        });
    Some((head, target, tail))
}

/// The entries of `chunk` that `filed` does not already hold, whole: a top-level `- ` line with
/// the lines under it, its Default and Rollback lines included.
#[must_use]
pub fn missing_blocks(filed: &str, chunk: &str) -> String {
    let have = filed
        .split_terminator('\n')
        .fold("\n".to_owned(), |h, l| h + crate::line_ends::bare(l) + "\n");
    let mut out = String::new();
    let mut buf = String::new();
    let flush = |buf: &mut String, out: &mut String| {
        if buf.is_empty() {
            return;
        }
        let b = buf.trim_end_matches('\n');
        if !have.contains(&format!("\n{b}\n")) {
            out.push_str(b);
            out.push('\n');
        }
        buf.clear();
    };
    for raw in chunk.split_terminator('\n') {
        let l = crate::line_ends::bare(raw);
        if !buf.is_empty() && crate::decision::is_marker(l) {
            buf.push_str(l);
            buf.push('\n');
        } else if l.starts_with("- ") {
            flush(&mut buf, &mut out);
            buf.push_str(l);
            buf.push('\n');
        } else if !buf.is_empty() {
            buf.push_str(l);
            buf.push('\n');
        }
    }
    flush(&mut buf, &mut out);
    out
}

/// The live list once its ticked items are filed: the contract, the open and stopped items with
/// the lines under them, and whatever follows the items.
#[must_use]
pub fn drop_ticked(text: &str) -> String {
    let (mut out, mut blanks) = (String::new(), String::new());
    let (mut items, mut done, mut drop) = (false, false, false);
    for raw in text.split_terminator('\n') {
        let line = crate::line_ends::bare(raw);
        let push = |out: &mut String, s: &str| {
            out.push_str(s);
            out.push('\n');
        };
        if !items {
            push(&mut out, raw);
            items = line
                .strip_prefix("## Items")
                .is_some_and(|r| r.chars().all(char::is_whitespace));
        } else if done {
            push(&mut out, raw);
        } else if line.starts_with("## ") {
            out.push_str(&std::mem::take(&mut blanks));
            done = true;
            push(&mut out, raw);
        } else if line.is_empty() {
            blanks.push_str(raw);
            blanks.push('\n');
        } else if line.starts_with("- [x]") || line.starts_with("- [X]") {
            drop = true;
            blanks.clear();
        } else if line.starts_with(|c: char| c.is_whitespace()) {
            if !drop {
                out.push_str(&blanks);
                push(&mut out, raw);
            }
            blanks.clear();
        } else {
            drop = false;
            out.push_str(&std::mem::take(&mut blanks));
            push(&mut out, raw);
        }
    }
    if !drop {
        out.push_str(&blanks);
    }
    out
}

/// A review file's heading down to its `---` rule, which a first filing carries above the
/// entries; the whole text above the first entry when there is no rule.
#[must_use]
pub fn review_head(text: &str) -> String {
    let (mut head, mut blanks) = (String::new(), String::new());
    for raw in text.split_terminator('\n') {
        let l = crate::line_ends::bare(raw);
        if l.starts_with("---") && l[3..].chars().all(|c| c == ' ') {
            return format!("{head}{blanks}{raw}\n");
        }
        if l.starts_with("- ") {
            break;
        }
        if l.is_empty() {
            blanks.push_str(raw);
            blanks.push('\n');
            continue;
        }
        head.push_str(&blanks);
        head.push_str(raw);
        head.push('\n');
        blanks.clear();
    }
    head
}

/// A path with `.` and `..` steps resolved, as written.
#[must_use]
pub fn normalize_path(path: &str) -> String {
    let lead = if path.starts_with('/') { "/" } else { "" };
    let mut out: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." if out.last().is_none_or(|l| *l == "..") => out.push(".."),
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    format!("{lead}{}", out.join("/"))
}

/// What a Filed pointer is labelled: the shift id in the shift layout, the folder's name otherwise.
#[must_use]
pub fn review_label(folder: &str, id: &str, layout: &str) -> String {
    if layout == "shift" && is_known_id(id) {
        id.to_owned()
    } else {
        folder.to_owned()
    }
}

/// The pointer a live review file keeps to its filed copy.
#[must_use]
pub fn pointer_line(label: &str, rel: &str) -> String {
    format!("Filed: [{label}]({rel})")
}

/// The filed list with `add` placed at the end of its `## Items` section.
#[must_use]
pub fn insert_items_text(filed: &str, add: &str) -> String {
    crate::plan::insert_items(filed, add)
}

/// The relative paths a Markdown text links to, in the order written: inline links and reference
/// definitions, nothing inside a fenced block or a code span, each without its anchor. A scheme
/// and a leading slash are not relative; a path that climbs with `../` is kept as written.
#[must_use]
pub fn relative_links(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.split_terminator('\n').collect();
    let code = Fences::of(&lines);
    for (at, &line) in lines.iter().enumerate() {
        if code.covers(at) {
            continue;
        }
        if let Some(target) = definition(line.trim_start()) {
            out.extend(link_path(target));
            continue;
        }
        out.extend(inline_targets(line).into_iter().filter_map(link_path));
    }
    out
}

/// A link target as a relative path, without its anchor or angle brackets; `None` for a scheme
/// or a leading slash.
fn link_path(target: &str) -> Option<&str> {
    let path = target.split('#').next().unwrap_or("").trim();
    let path = if let Some(rest) = path.strip_prefix('<') {
        match rest.find('>') {
            Some(end) if end > 0 => &rest[..end],
            _ => path,
        }
    } else {
        path.split(char::is_whitespace).next().unwrap_or("")
    };
    if path.is_empty() || crate::path_text::is_absolute(path) || has_scheme(path) {
        return None;
    }
    let mut path = path;
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    (!path.is_empty() && !crate::path_text::is_absolute(path)).then_some(path)
}

/// The folders a receipt's relative links point into, once each, in the order first linked: inline
/// links and reference definitions, nothing inside a fenced block or a code span. A scheme, a
/// leading slash and a path that climbs with `../` are not beside the receipt.
#[must_use]
pub fn evidence_folders(text: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for path in relative_links(text) {
        if path.split('/').any(|s| s == "..") {
            continue;
        }
        let folder = path.split('/').next().unwrap_or("");
        if folder.is_empty() || folder.starts_with('.') || seen.iter().any(|f| f == folder) {
            continue;
        }
        seen.push(folder.to_owned());
    }
    seen
}

/// Whether a link's target opens with a scheme, as `https:` does.
#[must_use]
pub fn has_scheme(path: &str) -> bool {
    let Some((scheme, _)) = path.split_once(':') else {
        return false;
    };
    let mut b = scheme.bytes();
    b.next().is_some_and(|c| c.is_ascii_alphabetic())
        && b.all(|c| c.is_ascii_alphanumeric() || b"+.-".contains(&c))
}

/// The target of a reference definition `[label]: target`.
fn definition(lead: &str) -> Option<&str> {
    let rest = lead.strip_prefix('[')?;
    let close = rest.find(']')?;
    let after = rest[close + 1..].strip_prefix(':')?;
    let target = after.trim_start();
    let end = target.find(char::is_whitespace).unwrap_or(target.len());
    (end > 0).then(|| &target[..end])
}

/// Each `](target)` outside a code span, with nested brackets balanced.
fn inline_targets(line: &str) -> Vec<&str> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'`' {
            i = code_span_end(b, i);
        } else if let Some(stop) = link_target_end(b, i) {
            out.push(&line[i + 2..stop]);
            i = stop + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// Where the code span a backtick at `i` opens ends: past its closing backtick, or the end of
/// the line.
fn code_span_end(b: &[u8], i: usize) -> usize {
    b[i + 1..]
        .iter()
        .position(|c| *c == b'`')
        .map_or(b.len(), |p| i + 1 + p + 1)
}

/// The closing parenthesis of the link target a `](` at `i` opens, nested parentheses
/// balanced; `None` when `i` opens none or it never closes.
fn link_target_end(b: &[u8], i: usize) -> Option<usize> {
    if b[i] != b']' || b.get(i + 1) != Some(&b'(') {
        return None;
    }
    let mut depth = 1;
    for (stop, c) in b.iter().enumerate().skip(i + 2) {
        match c {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some(stop);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{links, relative_links, unlinked};

    #[test]
    fn a_link_to_what_goes_becomes_its_words_and_nothing_else_changes() {
        let gone = |to: &str| to == "gone.md";
        for (text, now) in [
            ("See [the night](gone.md).\n", "See the night.\n"),
            (
                "[a [nested] word](gone.md) and [b](kept.md)",
                "a [nested] word and [b](kept.md)",
            ),
            ("[![shot](shot.png)](gone.md)\n", "![shot](shot.png)\n"),
            ("![shot](gone.md)\n", "shot\n"),
            (
                "- a\n[n]: gone.md\n- `call[0]()` and call[0]() [c](gone.md)\n",
                "- a\n- `call[0]()` and call[0]() c\n",
            ),
        ] {
            assert_eq!(unlinked(text, gone).as_deref(), Some(now), "{text}");
        }
        for text in ["call[0]()", "[b](kept.md)", "```\n[a](gone.md)\n```\n"] {
            assert_eq!(unlinked(text, gone), None, "{text}");
        }
    }

    #[test]
    fn a_link_quoted_in_a_code_block_is_text_whatever_the_block_holds() {
        let text = "[a](one.md)\n````md\n```sh\nls\n```\n[quoted](lost.md)\n````\n[b](two.md)\n";
        assert_eq!(relative_links(text), ["one.md", "two.md"]);
        assert_eq!(
            links(text, |to| format!("../{to}")),
            text.replace("one.md", "../one.md")
                .replace("two.md", "../two.md")
        );
    }
}
