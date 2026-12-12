//! Catalogs: folders of Markdown entries (shift recipes, evidence kinds, gate stacks, edge-case
//! packs) that the plugin ships and the owner extends. The registry says where each one lives and
//! the one check its entries must pass; entries are read with HTML comments taken out.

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

/// Whether a key can name an entry: lowercase letters, digits and single inner hyphens.
#[must_use]
pub fn key_valid(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !key.starts_with('-')
        && !key.ends_with('-')
        && !key.contains("--")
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
