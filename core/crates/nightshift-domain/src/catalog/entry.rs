//! An entry's Markdown: what it says with its comments taken out, and what is wrong with it.

use super::{colour_valid, evidence_block, named_line, shift_line, CHECK_KEYS, COLOR};

/// Lines with HTML comments taken out, a comment that spans lines included. A line that ends
/// inside a comment is `None`.
pub struct Text {
    in_comment: bool,
}

impl Text {
    #[must_use]
    pub fn new() -> Self {
        Self { in_comment: false }
    }

    /// The line with its comments removed, or `None` while a comment is still open after it.
    pub fn line(&mut self, raw: &str) -> Option<String> {
        let mut rest = raw.strip_suffix('\r').unwrap_or(raw);
        let mut line = String::new();
        while !rest.is_empty() {
            if self.in_comment {
                let Some(i) = rest.find("-->") else { break };
                rest = &rest[i + 3..];
                self.in_comment = false;
                continue;
            }
            let Some(i) = rest.find("<!--") else {
                line.push_str(rest);
                break;
            };
            line.push_str(&rest[..i]);
            rest = &rest[i + 4..];
            self.in_comment = true;
        }
        (!self.in_comment).then_some(line)
    }
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

/// An entry's title and description, from its first H1 split at the em dash.
#[must_use]
pub fn heading(text: &str) -> Option<(String, String)> {
    let mut t = Text::new();
    for raw in text.split_terminator('\n') {
        let Some(line) = t.line(raw) else { continue };
        if let Some(h) = line.strip_prefix("# ") {
            let mut parts = h.split(" — ");
            let title = parts.next().unwrap_or("").replace('\t', " ");
            let description = parts.collect::<Vec<_>>().join(" — ").replace('\t', " ");
            return Some((title, description));
        }
    }
    None
}

/// The state of one pass over an entry.
/// Where the pass stands: in prose, in the rule's check fence, or in another fenced block
/// (a text block tracks whether it held a box and a Verify line).
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Inside {
    #[default]
    Prose,
    Check,
    Block,
    Text {
        boxed: bool,
        verify: bool,
    },
}

const BOX_PREFIX: &str = "- [ ] **";

/// The first boxed block is the one copied into the plan.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Pasteable {
    #[default]
    None,
    NoVerify,
    Ready,
}

#[derive(Default)]
struct Scan {
    /// Each catalog has one metadata rule (ending, match, color or check block).
    metadata_seen: bool,
    body: bool,
    inside: Inside,
    item: Pasteable,
    pub(super) keys: Vec<String>,
    /// A profile's prose lines, which its rule reads whole when the pass ends.
    pub(super) prose: Vec<String>,
    pub(super) out: Vec<String>,
}

pub(super) fn fence_line(l: &str, lang: &str) -> bool {
    l.strip_prefix("```")
        .and_then(|r| r.strip_prefix(lang))
        .is_some_and(|r| r.chars().all(char::is_whitespace))
}

fn is_heading(text: &str) -> bool {
    let rest = text.trim_start_matches('#');
    matches!(text.len() - rest.len(), 1..=6)
        && (rest.is_empty() || rest.starts_with(char::is_whitespace))
}

impl Scan {
    fn fail(&mut self, why: &str) {
        self.out.push(why.to_owned());
    }

    fn fence(&mut self, line: &str, fence: &str) {
        if self.inside == Inside::Prose && !fence.is_empty() && fence_line(line, fence) {
            self.inside = Inside::Check;
            self.metadata_seen = true;
            self.keys.clear();
            return;
        }
        self.inside = match self.inside {
            Inside::Prose if fence_line(line, "text") => Inside::Text {
                boxed: false,
                verify: false,
            },
            Inside::Prose => Inside::Block,
            Inside::Text {
                boxed: true,
                verify,
            } => {
                if self.item == Pasteable::None {
                    self.item = if verify {
                        Pasteable::Ready
                    } else {
                        Pasteable::NoVerify
                    };
                }
                Inside::Prose
            }
            _ => Inside::Prose,
        };
    }

    pub(super) fn line(&mut self, line: &str, rule: &str, fence: &str) {
        if rule == "shift"
            && self.inside == Inside::Prose
            && !self.metadata_seen
            && line.starts_with("# ")
        {
            self.heading(line);
            return;
        }
        self.note_body(line, rule);
        match self.inside {
            Inside::Check if fence_line(line, "") => self.close_check(),
            Inside::Check => check_line(line, &mut self.keys, &mut self.out),
            _ if line.starts_with("```") => self.fence(line, fence),
            Inside::Text { boxed, verify } => {
                self.inside = Inside::Text {
                    boxed: boxed || line.starts_with(BOX_PREFIX),
                    verify: verify || (boxed && crate::plan_edit::names_a_check(line)),
                };
            }
            Inside::Block => {}
            Inside::Prose => {
                if rule == "match" {
                    self.matched(line);
                } else if rule == "label" {
                    self.coloured(line);
                } else if rule == crate::profile::RULE {
                    self.prose.push(line.trim().to_owned());
                }
            }
        }
    }

    /// Note whether `line` is content beyond headings and catalog metadata.
    fn note_body(&mut self, line: &str, rule: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() || line.starts_with("```") {
            return;
        }
        self.body |= match self.inside {
            Inside::Check => false,
            Inside::Text { .. } | Inside::Block => true,
            Inside::Prose => {
                !(is_heading(trimmed)
                    || (rule == "match" && line.starts_with("Match:"))
                    || (rule == "label" && line.starts_with(COLOR)))
            }
        };
    }

    /// A shift entry's H1, which must name its ending.
    fn heading(&mut self, line: &str) {
        self.metadata_seen = true;
        let parts: Vec<&str> = line[2..].split(" — ").collect();
        if parts.len() < 2 || (parts[1] != "finite" && parts[1] != "open-ended") {
            self.fail("H1 must name the ending: finite or open-ended");
        }
    }

    /// The end of a check block, which must name every key.
    fn close_check(&mut self) {
        for k in CHECK_KEYS {
            if !self.keys.iter().any(|s| s == k) {
                self.fail(&format!("missing key: {k}"));
            }
        }
        self.inside = Inside::Prose;
    }

    fn matched(&mut self, line: &str) {
        let Some(v) = line.strip_prefix("Match:") else {
            return;
        };
        let v = v.trim_matches([' ', '\t']);
        if !matches!(v, "stack" | "plugin" | "fallback") {
            self.fail("invalid match: it is stack, plugin or fallback");
        }
        if self.metadata_seen {
            self.fail("duplicate match");
        }
        self.metadata_seen = true;
    }

    /// A label's `Color:` line, which a label may leave out.
    fn coloured(&mut self, line: &str) {
        let Some(v) = line.strip_prefix(COLOR) else {
            return;
        };
        if !colour_valid(v.trim()) {
            self.fail("invalid color: a colour name such as orange, or #rrggbb");
        }
        if self.metadata_seen {
            self.fail("duplicate color");
        }
        self.metadata_seen = true;
    }

    fn close(mut self, rule: &str, fence: &str, notes: bool) -> Vec<String> {
        if rule == "shift" {
            if !self.metadata_seen {
                self.fail("H1 must name the ending: finite or open-ended");
            }
            match self.item {
                Pasteable::None => self.fail("no pasteable item: a text block with a box"),
                Pasteable::NoVerify => {
                    self.fail("add a Verify: instruction after the item checkbox");
                }
                Pasteable::Ready => {}
            }
        }
        if rule == "match" && !self.metadata_seen {
            self.fail("missing match");
        }
        if rule == crate::profile::RULE {
            let found = crate::profile::problems(&self.prose);
            self.out.extend(found);
        }
        if self.inside != Inside::Prose {
            self.fail("unclosed fence");
        }
        // A profile may leave everything to the project.
        if !self.body && self.out.is_empty() && rule != crate::profile::RULE {
            self.fail("add content beyond headings and catalog metadata");
        }
        if notes && !fence.is_empty() && !self.metadata_seen {
            self.out.push(format!(
                "note: no {fence} block, so check: block holds only the files an item names"
            ));
        }
        self.out
    }
}

/// What an entry gets wrong against its catalog's rule, one reason each; with `notes`, lines that
/// say what the entry leaves to the owner, starting `note: `, which are never problems.
#[must_use]
pub fn problems(text: &str, rule: &str, notes: bool) -> Vec<String> {
    let fence = rule.strip_prefix("fence:").unwrap_or("");
    let mut scan = Scan::default();
    let mut t = Text::new();
    for raw in text.split_terminator('\n') {
        if let Some(line) = t.line(raw) {
            scan.line(&line, rule, fence);
        }
    }
    scan.close(rule, fence, notes)
}

/// What an entry gets wrong against its catalog's rule, each with the line it is on, counted
/// from 1; a problem of the entry as a whole (a part it lacks) has no line.
#[must_use]
pub fn problems_at(text: &str, rule: &str) -> Vec<(Option<usize>, String)> {
    let fence = rule.strip_prefix("fence:").unwrap_or("");
    let mut scan = Scan::default();
    let mut t = Text::new();
    let mut lines: Vec<Option<usize>> = Vec::new();
    for (n, raw) in text.split_terminator('\n').enumerate() {
        if let Some(line) = t.line(raw) {
            scan.line(&line, rule, fence);
        }
        lines.resize(scan.out.len(), Some(n + 1));
    }
    let out = scan.close(rule, fence, false);
    lines.resize(out.len(), None);
    lines.into_iter().zip(out).collect()
}

/// The words under an entry's first section heading, up to the first blank line: when the entry
/// is for, as every shipped template opens. Empty when the entry has no section.
#[must_use]
pub fn opening(text: &str) -> String {
    let (mut under, mut words) = (false, Vec::new());
    for line in unfenced(text) {
        if line.starts_with("## ") {
            if under {
                break;
            }
            under = true;
        } else if under && line.is_empty() {
            if !words.is_empty() {
                break;
            }
        } else if under {
            words.push(line);
        }
    }
    words.join(" ")
}

/// An entry's lines, trimmed, outside its comments, its fenced blocks and the fences themselves.
#[must_use]
pub fn prose_lines(text: &str) -> Vec<String> {
    unfenced(text)
}

/// An entry's lines, trimmed, outside its fenced blocks and the fences themselves.
fn unfenced(text: &str) -> Vec<String> {
    let mut t = Text::new();
    let mut fenced = false;
    let mut out = Vec::new();
    for raw in text.split_terminator('\n') {
        let Some(line) = t.line(raw) else { continue };
        let line = line.trim();
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            out.push(line.to_owned());
        }
    }
    out
}

/// What the code reads from an entry beyond its heading, by name: a shift's `ending`, an evidence
/// entry's `files`, `min` and `type`, a gate stack's `match`, a label's `color`.
#[must_use]
pub fn facts(text: &str, rule: &str) -> Vec<(&'static str, String)> {
    let filled = |v: &String| !v.is_empty();
    let found = match rule {
        "shift" => {
            let ending = shift_line("", text).split('\t').nth(1).map(str::to_owned);
            vec![("ending", ending.filter(filled))]
        }
        "match" => vec![("match", named_line(text, "Match:"))],
        "label" => vec![("color", named_line(text, COLOR))],
        crate::profile::RULE => return crate::profile::facts(text),
        r if r.starts_with("fence:") => {
            let (files, min, kind) = evidence_block(text).unwrap_or_default();
            [("files", files), ("min", min), ("type", kind)]
                .map(|(name, v)| (name, Some(v).filter(filled)))
                .into()
        }
        _ => Vec::new(),
    };
    found
        .into_iter()
        .filter_map(|(name, v)| Some((name, v?)))
        .collect()
}

/// A shift entry's ready item: the first `text` block that holds a box, as written, given `id`
/// on its box line so a plan can hold it.
#[must_use]
pub fn shift_item(text: &str, id: &str) -> Option<String> {
    let mut t = Text::new();
    let mut block: Option<Vec<String>> = None;
    for raw in text.split_terminator('\n') {
        let Some(line) = t.line(raw) else { continue };
        match &mut block {
            None if fence_line(&line, "text") => block = Some(Vec::new()),
            None => {}
            Some(held) if line.starts_with("```") => {
                if let Some(at) = held.iter().position(|l| l.starts_with(BOX_PREFIX)) {
                    held[at] = format!("{} <!-- id: {id} -->", held[at].trim_end());
                    return Some(held[at..].join("\n") + "\n");
                }
                block = None;
            }
            Some(held) => held.push(line),
        }
    }
    None
}

/// The names of the facts a rule reads, in the order an entry writes them.
#[must_use]
pub fn fact_names(rule: &str) -> &'static [&'static str] {
    match rule {
        "shift" => &["ending"],
        "match" => &["match"],
        "label" => &["color"],
        crate::profile::RULE => &crate::profile::FACTS,
        r if r.starts_with("fence:") => &CHECK_KEYS,
        _ => &[],
    }
}

fn check_line(line: &str, keys: &mut Vec<String>, out: &mut Vec<String>) {
    let held = line
        .split_once(':')
        .map(|(key, rest)| (key, rest.trim_start()))
        .filter(|(key, value)| CHECK_KEYS.contains(key) && !value.is_empty());
    let Some((key, value)) = held else {
        out.push(format!(
            "unknown key: each line is one of {}, with its value",
            CHECK_KEYS.join(", ")
        ));
        return;
    };
    if keys.iter().any(|k| k == key) {
        out.push(format!("duplicate key: {key}"));
        return;
    }
    if key == "min"
        && !(value.starts_with(|c: char| ('1'..='9').contains(&c))
            && value.bytes().all(|b| b.is_ascii_digit()))
    {
        out.push("invalid min: it is a whole number, 1 or more".to_owned());
    }
    if key == "type" && !matches!(value, "image" | "text" | "json" | "any") {
        out.push("invalid type: it is image, text, json or any".to_owned());
    }
    keys.push(key.to_owned());
}
