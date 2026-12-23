//! Catalogs: trees of Markdown entries (shift recipes, evidence kinds, gate stacks, edge-case
//! packs) that the plugin ships and the owner extends. The registry says where each one lives and
//! the one check its entries must pass; entries are read with HTML comments taken out.
//!
//! A catalog folder holds entries and folders of entries, to any depth. An entry is `<name>.md`,
//! or a folder `<name>/` holding its general file with one more file per concern beside it. A
//! folder's `README.md` names its group. An entry's key is its path below the catalog folder,
//! segments joined by `/`, whatever the platform.

use std::cmp::Ordering;

/// The file name, without `.md`, of the entry a folder itself is.
pub const GENERAL: &str = "general";

/// The file name, without `.md`, of the file that names a folder's group.
pub const GROUP: &str = "README";

/// What the line that gives a label its colour opens with.
const COLOR: &str = "Color:";

/// The keys an evidence entry's check block holds, all of them or no block at all.
const CHECK_KEYS: [&str; 3] = ["files", "min", "type"];

/// Whether `text` is a colour a label can have: a name, or six hexadecimal digits after `#`.
fn colour_valid(text: &str) -> bool {
    match text.strip_prefix('#') {
        Some(hex) => hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        None => !text.is_empty() && text.bytes().all(|b| b.is_ascii_lowercase()),
    }
}

/// The first line of `text` that opens with `name`, without it.
fn named_line(text: &str, name: &str) -> Option<String> {
    let mut t = Text::new();
    text.split_terminator('\n').find_map(|raw| {
        let line = t.line(raw)?;
        line.strip_prefix(name)
            .map(|v| v.trim_matches([' ', '\t']).to_owned())
    })
}

/// One registry row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub name: String,
    pub shipped: String,
    pub template: String,
    pub order: String,
    pub rule: String,
    pub legacy_project: String,
    pub legacy_user: String,
    pub legacy_paths: String,
    pub legacy_template: String,
}

/// The registry's rows, in its order.
#[must_use]
pub fn registry(text: &str) -> Vec<Catalog> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() < 9 {
                return None;
            }
            let cell = |i: usize| {
                if c[i] == "-" {
                    String::new()
                } else {
                    c[i].to_owned()
                }
            };
            Some(Catalog {
                name: c[0].to_owned(),
                shipped: c[1].to_owned(),
                template: c[2].to_owned(),
                order: c[3].to_owned(),
                rule: cell(4),
                legacy_project: cell(5),
                legacy_user: cell(6),
                legacy_paths: cell(7),
                legacy_template: cell(8),
            })
        })
        .collect()
}

/// Whether one segment of a key is well formed: lowercase letters, digits and single inner
/// hyphens, and not a name the tree keeps for itself.
#[must_use]
pub fn segment_valid(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !segment.starts_with('-')
        && !segment.ends_with('-')
        && !segment.contains("--")
        && segment != GENERAL
        && !is_group_name(segment)
}

/// Whether a file name, without `.md`, is the one that names a folder's group, in any case.
#[must_use]
pub fn is_group_name(stem: &str) -> bool {
    stem.eq_ignore_ascii_case(GROUP)
}

/// Whether a key can name an entry: well-formed segments joined by `/`.
#[must_use]
pub fn key_valid(key: &str) -> bool {
    key.split('/').all(segment_valid)
}

/// Keys in tree order: segment by segment, so a folder's entries follow it and stay together.
#[must_use]
pub fn key_order(a: &str, b: &str) -> Ordering {
    a.split('/').cmp(b.split('/'))
}

/// The last segment of a key.
#[must_use]
pub fn leaf(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
}

/// The key of the folder above `key`; `None` at the top level.
#[must_use]
pub fn parent(key: &str) -> Option<&str> {
    key.rsplit_once('/').map(|(above, _)| above)
}

/// What a catalog holds for a key someone names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Located {
    /// The key in force.
    Key(String),
    /// Several keys end with the name, so none is chosen.
    Among(Vec<String>),
    Missing,
}

/// The key `wanted` names among `keys`: itself, else the one key whose last segments it spells,
/// so `php/laravel` names `languages/php/laravel` and a top-level entry answers to its own name
/// before a deeper one does.
#[must_use]
pub fn locate(keys: &[&str], wanted: &str) -> Located {
    if keys.contains(&wanted) {
        return Located::Key(wanted.to_owned());
    }
    let tail = format!("/{wanted}");
    let mut ending: Vec<String> = keys
        .iter()
        .filter(|k| k.ends_with(&tail))
        .map(|k| (*k).to_owned())
        .collect();
    ending.sort_by(|a, b| key_order(a, b));
    ending.dedup();
    match ending.len() {
        0 => Located::Missing,
        1 => Located::Key(ending.remove(0)),
        _ => Located::Among(ending),
    }
}

/// The key `wanted` names, else the nearest one above it: `php/laravel` falls back to `php`
/// where the catalog holds no `laravel` under it. A name several keys share stops the walk.
#[must_use]
pub fn nearest(keys: &[&str], wanted: &str) -> Located {
    let mut at = wanted;
    loop {
        match locate(keys, at) {
            Located::Missing => match parent(at) {
                Some(above) => at = above,
                None => return Located::Missing,
            },
            found => return found,
        }
    }
}

/// A title as a key segment would spell it: lowercase letters and digits, everything else one
/// hyphen.
#[must_use]
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// A folder of a catalog tree: its key and the title its group carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub key: String,
    pub title: String,
}

/// Where a top-level entry belongs in a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The key it takes.
    At(String),
    /// Several places match, so none is chosen.
    Among(Vec<String>),
    Nowhere,
}

fn one(mut found: Vec<String>) -> Place {
    found.sort_by(|a, b| key_order(a, b));
    found.dedup();
    match found.len() {
        0 => Place::Nowhere,
        1 => Place::At(found.remove(0)),
        _ => Place::Among(found),
    }
}

/// Where the top-level entry `key`, titled `title`, belongs among a tree's nested entry keys and
/// folders. An entry or folder of the same name takes it at that path, where it replaces the one
/// already there. Otherwise the folder its title names takes it as one more entry inside.
#[must_use]
pub fn place(key: &str, title: &str, nested: &[String], folders: &[Folder]) -> Place {
    let named = one(nested
        .iter()
        .map(String::as_str)
        .chain(folders.iter().map(|f| f.key.as_str()))
        .filter(|k| k.contains('/') && leaf(k) == key)
        .map(str::to_owned)
        .collect());
    if named != Place::Nowhere {
        return named;
    }
    let wanted = slug(title);
    if wanted.is_empty() {
        return Place::Nowhere;
    }
    match one(folders
        .iter()
        .filter(|f| leaf(&f.key) == wanted || slug(&f.title) == wanted)
        .map(|f| f.key.clone())
        .collect())
    {
        Place::At(folder) => Place::At(format!("{folder}/{key}")),
        other => other,
    }
}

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
    keys: Vec<String>,
    /// A profile's prose lines, which its rule reads whole when the pass ends.
    prose: Vec<String>,
    out: Vec<String>,
}

fn fence_line(l: &str, lang: &str) -> bool {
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

    fn line(&mut self, line: &str, rule: &str, fence: &str) {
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
                    || (rule == "label" && line.starts_with(COLOR))
                    || (rule == crate::profile::RULE && crate::profile::holds(trimmed)))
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
        if !self.body && self.out.is_empty() {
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

/// The index of each line of `text` with its comments removed; a line inside a comment is left
/// out.
fn read_lines(text: &str) -> Vec<(usize, String)> {
    let mut t = Text::new();
    text.split('\n')
        .enumerate()
        .filter_map(|(n, raw)| t.line(raw).map(|line| (n, line)))
        .collect()
}

/// Set the line that `opens` with a fact's name to `given`: written over the one `headed` holds, or
/// added below the heading. With nothing given it stays, and goes when `goes` says so.
fn set_line(lines: &mut Vec<String>, headed: &str, opens: &str, given: Option<String>, goes: bool) {
    let held = read_lines(headed)
        .iter()
        .find(|(_, l)| l.starts_with(opens))
        .map(|(n, _)| *n);
    match (given, held) {
        (Some(v), Some(n)) => lines[n] = format!("{opens} {v}"),
        (Some(v), None) => lines
            .splice(1..1, [String::new(), format!("{opens} {v}")])
            .for_each(drop),
        (None, Some(n)) if goes => drop(lines.remove(n)),
        (None, _) => {}
    }
}

/// `text` with its heading and the facts its rule reads set from a form: the title and the
/// description go into the first H1 (with a shift's `ending` between them), a gate stack's
/// `match` into its `Match:` line, a label's `color` into its `Color:` line, and an evidence entry's `files`, `min` and `type` into its
/// check block. A part the text lacks is added; a fact left empty is left as the text has it. What
/// an entry may go without is taken out when the form empties it: a label's colour, and a check
/// block whose three keys are all empty.
#[must_use]
pub fn revised(
    text: &str,
    rule: &str,
    title: &str,
    description: &str,
    given: &[(String, String)],
) -> String {
    let fact = |name: &str| {
        given
            .iter()
            .find(|(n, v)| n == name && !v.trim().is_empty())
            .map(|(_, v)| v.trim().to_owned())
    };
    let emptied = |name: &str| given.iter().any(|(n, v)| n == name && v.trim().is_empty());
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let ending = fact("ending").or_else(|| {
        facts(text, rule)
            .into_iter()
            .find(|(n, _)| *n == "ending")
            .map(|(_, v)| v)
    });
    let mut parts = vec![title.trim().to_owned()];
    if rule == "shift" {
        parts.push(ending.unwrap_or_default());
    }
    if !description.trim().is_empty() || rule == "shift" {
        parts.push(description.trim().to_owned());
    }
    let h1 = format!("# {}", parts.join(" — "));
    match read_lines(text).iter().find(|(_, l)| l.starts_with("# ")) {
        Some((n, _)) => lines[*n] = h1,
        None => lines.splice(0..0, [h1, String::new()]).for_each(drop),
    }
    let headed = lines.join("\n");
    match rule {
        "match" => set_line(&mut lines, &headed, "Match:", fact("match"), false),
        "label" => set_line(&mut lines, &headed, COLOR, fact("color"), emptied("color")),
        _ => {}
    }
    if let Some(lang) = rule.strip_prefix("fence:") {
        if CHECK_KEYS.iter().all(|name| emptied(name)) {
            drop_block(&mut lines, &headed, lang);
        } else {
            set_block(&mut lines, &headed, lang, &fact);
        }
    }
    if rule == crate::profile::RULE {
        let read = read_lines(&lines.join("\n"));
        crate::profile::set_lines(&mut lines, &read, &fact);
    }
    lines.join("\n")
}

/// Take an entry's check block out, with its fence lines, when it has one.
fn drop_block(lines: &mut Vec<String>, text: &str, lang: &str) {
    let read = read_lines(text);
    let Some(at) = read.iter().position(|(_, l)| fence_line(l, lang)) else {
        return;
    };
    let past = read[at + 1..]
        .iter()
        .find(|(_, l)| fence_line(l, ""))
        .map_or(lines.len(), |(n, _)| n + 1);
    lines.drain(read[at].0..past);
}

/// Set the keys of an entry's check block from a form, adding the block at the end when the text
/// has none and a key is given.
fn set_block(
    lines: &mut Vec<String>,
    text: &str,
    lang: &str,
    fact: &dyn Fn(&str) -> Option<String>,
) {
    let names = CHECK_KEYS;
    if names.iter().all(|n| fact(n).is_none()) {
        return;
    }
    let read = read_lines(text);
    let Some(open) = read.iter().position(|(_, l)| fence_line(l, lang)) else {
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines.push(String::new());
        lines.push(format!("```{lang}"));
        lines.extend(
            names
                .iter()
                .filter_map(|n| fact(n).map(|v| format!("{n}: {v}"))),
        );
        lines.push("```".to_owned());
        lines.push(String::new());
        return;
    };
    let close = read[open + 1..]
        .iter()
        .find(|(_, l)| fence_line(l, ""))
        .map_or(lines.len(), |(n, _)| *n);
    let mut at = close;
    for name in names {
        let Some(v) = fact(name) else { continue };
        let line = format!("{name}: {v}");
        let held = read[open + 1..]
            .iter()
            .take_while(|(n, _)| *n < close)
            .find(|(_, l)| l.split_once(':').is_some_and(|(k, _)| k == name));
        if let Some((n, _)) = held {
            lines[*n] = line;
        } else {
            lines.insert(at, line);
            at += 1;
        }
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

/// Where a gates entry sorts: stack (or none) first, then plugin, then fallback.
#[must_use]
pub fn rank(text: &str) -> u8 {
    match text
        .lines()
        .find_map(|l| l.strip_prefix("Match:"))
        .map(|v| v.trim_start_matches([' ', '\t']))
    {
        Some("plugin") => 1,
        Some("fallback") => 2,
        _ => 0,
    }
}

/// An evidence kind's check block: the file pattern, the minimum count and the type.
#[must_use]
pub fn evidence_block(text: &str) -> Option<(String, String, String)> {
    let mut t = Text::new();
    let (mut on, mut files, mut min, mut kind) = (false, None, None, None);
    let value = |line: &str| {
        line.split_once(':')
            .map(|(_, v)| v.trim_start_matches([' ', '\t']).to_owned())
    };
    for raw in text.split_terminator('\n') {
        let Some(line) = t.line(raw) else { continue };
        if line
            .strip_prefix("```evidence-check")
            .is_some_and(|r| r.chars().all(char::is_whitespace))
        {
            on = true;
            continue;
        }
        if on
            && line
                .strip_prefix("```")
                .is_some_and(|r| r.chars().all(char::is_whitespace))
        {
            break;
        }
        if on && line.starts_with("files:") {
            files = value(&line);
        } else if on && line.starts_with("min:") {
            min = value(&line);
        } else if on && line.starts_with("type:") {
            kind = value(&line);
        }
    }
    (files.is_some() || min.is_some() || kind.is_some()).then(|| {
        (
            files.unwrap_or_default(),
            min.unwrap_or_default(),
            kind.unwrap_or_default(),
        )
    })
}

/// A shift recipe as the index lists it: `slug<TAB>ending<TAB>title<TAB>summary`. The H1 is
/// `title — ending — summary`; with no summary there, the first line of prose stands in.
#[must_use]
pub fn shift_line(slug: &str, text: &str) -> String {
    let mut reader = Text::new();
    let (mut seen, mut title, mut ending, mut summary) =
        (false, String::new(), String::new(), String::new());
    for raw in text.lines() {
        let Some(line) = reader.line(raw) else {
            continue;
        };
        if !seen {
            if let Some(head) = line.strip_prefix("# ") {
                seen = true;
                let parts: Vec<&str> = head.split(" — ").collect();
                (*parts.first().unwrap_or(&"")).clone_into(&mut title);
                (*parts.get(1).unwrap_or(&"")).clone_into(&mut ending);
                summary = parts
                    .iter()
                    .skip(2)
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" - ");
            }
            continue;
        }
        let prose = line
            .chars()
            .next()
            .is_some_and(|c| c != '#' && !c.is_whitespace());
        if summary.is_empty() && prose {
            summary = line;
        }
    }
    let flat = |s: &str| s.replace('\t', " ");
    format!(
        "{slug}\t{}\t{}\t{}",
        flat(&ending),
        flat(&title),
        flat(&summary)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_alone_cannot_supply_an_entry() {
        for rule in ["shift", "match", "label", "fence:evidence-check", "-"] {
            for draft in [
                "",
                " \t\r\n",
                "# Title\n",
                "# Title\n## Cases\n<!-- notes -->",
            ] {
                assert_ne!(problems_at(draft, rule), Vec::new(), "{rule}: {draft:?}");
            }
        }
        for (rule, draft) in [
            ("match", "# Go\nMatch: stack"),
            ("label", "# Urgent\nColor: red"),
            (
                "fence:evidence-check",
                "# UI\n```evidence-check\nfiles: *.png\nmin: 1\ntype: image\n```",
            ),
        ] {
            assert_ne!(problems_at(draft, rule), Vec::new());
            assert_eq!(
                problems_at(&format!("{draft}\nCheck for overflow."), rule),
                Vec::new()
            );
        }
        assert_eq!(problems_at("Check for overflow.", "-"), Vec::new());
        assert_eq!(
            problems_at("```sh\nmake test\n```\nMatch: stack", "match"),
            Vec::new()
        );
    }

    #[test]
    fn the_item_copied_into_the_plan_needs_its_own_verification() {
        let shift = "# Run — finite\n```text\nVerify: discarded\n- [ ] **Run.**\n  - Verify: <!-- empty -->\n```";
        let later = "```text\n- [ ] **Later.**\n  - Verify: run tests\n```";
        assert_ne!(
            problems_at(&format!("{shift}\n{later}"), "shift"),
            Vec::new()
        );
        assert_eq!(
            problems_at(&shift.replace("<!-- empty -->", "run tests"), "shift"),
            Vec::new()
        );
    }

    #[test]
    fn a_problem_names_its_line_and_a_missing_part_names_none() {
        let entry =
            "# Screens — pages\n\n```evidence-check\nfiles: *.png\nmin: zero\ntype: image\n```\n";
        assert_eq!(
            problems_at(entry, "fence:evidence-check"),
            vec![(
                Some(5),
                "invalid min: it is a whole number, 1 or more".to_owned()
            )]
        );
        assert_eq!(
            problems_at("# Go — go.mod\n\nprose\n", "match"),
            vec![(None, "missing match".to_owned())]
        );
        assert_eq!(
            problems_at(
                "# Go — go.mod\n\nMatch: stack\nRun go test ./...\n",
                "match"
            ),
            Vec::new()
        );
    }

    #[test]
    fn the_opening_is_the_first_sections_first_paragraph() {
        let entry = "# Name — finite — sum\n\nintro\n\n## When to use\n\nWhen the build\nis slow.\n\nMore.\n\n## Item\n\nx\n";
        assert_eq!(opening(entry), "When the build is slow.");
        assert_eq!(opening("# Name\n\nprose only\n"), "");
    }

    #[test]
    fn a_form_sets_the_heading_and_the_facts_and_leaves_the_rest() {
        let shift = "# Old — finite — was\n\n## When to use\n\nAlways.\n";
        assert_eq!(
            revised(shift, "shift", "New", "now", &[]),
            "# New — finite — now\n\n## When to use\n\nAlways.\n"
        );
        let open = [("ending".to_owned(), "open-ended".to_owned())];
        assert!(
            revised(shift, "shift", "New", "now", &open).starts_with("# New — open-ended — now\n")
        );
        let gate = "# Go — go.mod\n\n## Detect\n\nMatch: stack\n";
        let plugin = [("match".to_owned(), "plugin".to_owned())];
        assert_eq!(
            revised(gate, "match", "Go", "", &plugin),
            "# Go\n\n## Detect\n\nMatch: plugin\n"
        );
        let kind = "# S — p\n\n```evidence-check\nfiles: *.png\nmin: 1\ntype: image\n```\n";
        let two = [("min".to_owned(), "2".to_owned())];
        assert_eq!(
            revised(kind, "fence:evidence-check", "S", "p", &two),
            "# S — p\n\n```evidence-check\nfiles: *.png\nmin: 2\ntype: image\n```\n"
        );
        let bare = "# S — p\n\nprose\n";
        let all = [
            ("files".to_owned(), "*.txt".to_owned()),
            ("min".to_owned(), "1".to_owned()),
            ("type".to_owned(), "text".to_owned()),
        ];
        let added = revised(bare, "fence:evidence-check", "S", "p", &all);
        assert!(
            problems_at(&added, "fence:evidence-check").is_empty(),
            "{added}"
        );
        assert_eq!(
            facts(&added, "fence:evidence-check"),
            vec![
                ("files", "*.txt".to_owned()),
                ("min", "1".to_owned()),
                ("type", "text".to_owned())
            ]
        );
    }

    #[test]
    fn a_form_takes_out_only_what_an_entry_may_go_without() {
        let empty = |names: &[&str]| -> Vec<(String, String)> {
            names
                .iter()
                .map(|n| ((*n).to_owned(), String::new()))
                .collect()
        };
        let label = "# Urgent\n\nColor: red\nNow.\n";
        assert_eq!(
            revised(label, "label", "Urgent", "", &empty(&["color"])),
            "# Urgent\n\nNow.\n"
        );
        let kind =
            "# S — p\n\nLook.\n```evidence-check\nfiles: *.png\nmin: 1\ntype: image\n```\nAgain.\n";
        let rule = "fence:evidence-check";
        assert_eq!(
            revised(kind, rule, "S", "p", &empty(&CHECK_KEYS)),
            "# S — p\n\nLook.\nAgain.\n"
        );
        // Half a check is none: what is left stays whole.
        assert_eq!(revised(kind, rule, "S", "p", &empty(&["min"])), kind);
        let gate = "# Go\n\nMatch: stack\n";
        assert_eq!(
            revised(gate, "match", "Go", "", &empty(&["match"])),
            gate,
            "a gate cannot go without its match"
        );
    }

    #[test]
    fn a_shift_entrys_ready_item_is_its_boxed_text_block() {
        let entry = "# N — finite — s\n\n```text\nnotes\n```\n\n## Item\n\n```text\n- [ ] **Do it.**\n  - Verify: `make test`\n```\n";
        assert_eq!(
            shift_item(entry, "ab12").as_deref(),
            Some("- [ ] **Do it.** <!-- id: ab12 -->\n  - Verify: `make test`\n")
        );
        assert_eq!(shift_item("# N — finite — s\n", "ab12"), None);
    }

    #[test]
    fn the_facts_are_what_each_rule_reads() {
        assert_eq!(
            facts("# Name — open-ended — sum\n", "shift"),
            vec![("ending", "open-ended".to_owned())]
        );
        assert_eq!(
            facts("# Go — go.mod\n\nMatch: plugin\n", "match"),
            vec![("match", "plugin".to_owned())]
        );
        assert_eq!(
            facts(
                "# S — p\n\n```evidence-check\nfiles: *.png\nmin: 2\ntype: image\n```\n",
                "fence:evidence-check"
            ),
            vec![
                ("files", "*.png".to_owned()),
                ("min", "2".to_owned()),
                ("type", "image".to_owned())
            ]
        );
        assert_eq!(facts("# Pack — items\n", "-"), Vec::new());
    }

    #[test]
    fn a_key_is_a_path_of_well_formed_segments() {
        for key in ["php", "languages/php/laravel", "product/ui-2"] {
            assert!(key_valid(key), "{key}");
        }
        for key in [
            "",
            "Php",
            "languages//php",
            "/php",
            "php/",
            "languages/general",
            "languages/readme",
            "a--b",
            "../php",
            "languages\\php",
        ] {
            assert!(!key_valid(key), "{key}");
        }
    }

    #[test]
    fn a_folders_entries_sort_after_it_and_together() {
        let mut keys = vec!["php-tools", "php/laravel", "php", "go"];
        keys.sort_by(|a, b| key_order(a, b));
        assert_eq!(keys, ["go", "php", "php/laravel", "php-tools"]);
    }

    #[test]
    fn a_name_finds_its_key_by_its_last_segments() {
        let keys = ["ui", "product/ui", "languages/php", "a/rails", "b/rails"];
        assert_eq!(locate(&keys, "ui"), Located::Key("ui".into()));
        assert_eq!(locate(&keys, "php"), Located::Key("languages/php".into()));
        assert_eq!(
            locate(&keys, "rails"),
            Located::Among(vec!["a/rails".into(), "b/rails".into()])
        );
        assert_eq!(locate(&keys, "hp"), Located::Missing);
    }

    #[test]
    fn a_missing_key_falls_back_to_the_nearest_one_above() {
        let with = ["languages/php", "languages/php/laravel"];
        assert_eq!(
            nearest(&with, "php/laravel"),
            Located::Key("languages/php/laravel".into())
        );
        let without = ["languages/php"];
        assert_eq!(
            nearest(&without, "php/laravel"),
            Located::Key("languages/php".into())
        );
        assert_eq!(nearest(&without, "ruby/rails"), Located::Missing);
    }

    #[test]
    fn a_top_level_entry_is_placed_by_its_name_then_by_its_title() {
        let nested = vec!["languages/php".to_owned(), "product/ui/motion".to_owned()];
        let folders = vec![
            Folder {
                key: "languages".into(),
                title: "Languages".into(),
            },
            Folder {
                key: "languages/php".into(),
                title: "PHP".into(),
            },
            Folder {
                key: "product/ui".into(),
                title: "User interface".into(),
            },
            Folder {
                key: "legacy/php".into(),
                title: "Old PHP".into(),
            },
        ];
        assert_eq!(
            place("motion", "Motion", &nested, &folders),
            Place::At("product/ui/motion".into())
        );
        assert_eq!(
            place("screens", "User interface", &nested, &folders),
            Place::At("product/ui/screens".into())
        );
        assert_eq!(
            place("php", "PHP", &nested, &folders),
            Place::Among(vec!["languages/php".into(), "legacy/php".into()])
        );
        assert_eq!(
            place("oddball", "Oddball", &nested, &folders),
            Place::Nowhere
        );
        assert_eq!(place("untitled", "", &nested, &folders), Place::Nowhere);
    }
}
