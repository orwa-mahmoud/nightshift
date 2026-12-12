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

/// The best pasteable item the shift rule has found so far.
#[derive(Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Pasteable {
    #[default]
    None,
    NoVerify,
    Ready,
}

#[derive(Default)]
struct Scan {
    seen_h1: bool,
    seen_fence: bool,
    match_seen: bool,
    inside: Inside,
    item: Pasteable,
    keys: Vec<String>,
    out: Vec<String>,
}

fn fence_line(l: &str, lang: &str) -> bool {
    l.strip_prefix("```")
        .and_then(|r| r.strip_prefix(lang))
        .is_some_and(|r| r.chars().all(char::is_whitespace))
}

impl Scan {
    fn fail(&mut self, why: &str) {
        self.out.push(why.to_owned());
    }

    fn fence(&mut self, line: &str, fence: &str) {
        if !fence.is_empty() && fence_line(line, fence) {
            self.inside = Inside::Check;
            self.seen_fence = true;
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
                self.item = self.item.max(if verify {
                    Pasteable::Ready
                } else {
                    Pasteable::NoVerify
                });
                Inside::Prose
            }
            _ => Inside::Prose,
        };
    }

    fn line(&mut self, line: &str, rule: &str, fence: &str) {
        if rule == "shift" && !self.seen_h1 && line.starts_with("# ") {
            self.seen_h1 = true;
            let parts: Vec<&str> = line[2..].split(" — ").collect();
            if parts.len() < 2 || (parts[1] != "finite" && parts[1] != "open-ended") {
                self.fail("H1 must name the ending: finite or open-ended");
            }
            return;
        }
        match self.inside {
            Inside::Check if fence_line(line, "") => {
                for k in ["files", "min", "type"] {
                    if !self.keys.iter().any(|s| s == k) {
                        self.fail("missing key");
                    }
                }
                self.inside = Inside::Prose;
            }
            Inside::Check => check_line(line, &mut self.keys, &mut self.out),
            _ if line.starts_with("```") => self.fence(line, fence),
            Inside::Text { boxed, verify } => {
                self.inside = Inside::Text {
                    boxed: boxed || line.starts_with("- [ ] **"),
                    verify: verify || line.contains("Verify:"),
                };
            }
            Inside::Block => {}
            Inside::Prose => {
                if rule == "match" {
                    self.matched(line);
                }
            }
        }
    }

    fn matched(&mut self, line: &str) {
        let Some(v) = line.strip_prefix("Match:") else {
            return;
        };
        let v = v.trim_matches([' ', '\t']);
        if !matches!(v, "stack" | "plugin" | "fallback") {
            self.fail("invalid match");
        }
        if self.match_seen {
            self.fail("duplicate match");
        }
        self.match_seen = true;
    }

    fn close(mut self, rule: &str, fence: &str, notes: bool) -> Vec<String> {
        if rule == "shift" {
            if !self.seen_h1 {
                self.fail("H1 must name the ending: finite or open-ended");
            }
            match self.item {
                Pasteable::None => self.fail("no pasteable item: a text block with a box"),
                Pasteable::NoVerify => self.fail("the item has no Verify line"),
                Pasteable::Ready => {}
            }
        }
        if rule == "match" && !self.match_seen {
            self.fail("missing match");
        }
        if self.inside != Inside::Prose {
            self.fail("unclosed fence");
        }
        if notes && !fence.is_empty() && !self.seen_fence {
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

fn check_line(line: &str, keys: &mut Vec<String>, out: &mut Vec<String>) {
    let Some((key, rest)) = line.split_once(':') else {
        out.push("unknown key".to_owned());
        return;
    };
    let value = rest.trim_start();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_lowercase()) || value.is_empty() {
        out.push("unknown key".to_owned());
        return;
    }
    if !matches!(key, "files" | "min" | "type") {
        out.push("unknown key".to_owned());
        return;
    }
    if keys.iter().any(|k| k == key) {
        out.push("duplicate key".to_owned());
        return;
    }
    if key == "min"
        && !(value.starts_with(|c: char| ('1'..='9').contains(&c))
            && value.bytes().all(|b| b.is_ascii_digit()))
    {
        out.push("invalid min".to_owned());
    }
    if key == "type" && !matches!(value, "image" | "text" | "json" | "any") {
        out.push("invalid type".to_owned());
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
