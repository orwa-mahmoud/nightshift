//! A parked decision: one parking-lot bullet read into its title, status, who answered, the rest
//! of its prose and its `Default:` and `Rollback:` lines, and the file it is written as.

use std::sync::LazyLock;

use regex::Regex;

use crate::record;

/// The separator between the parts of a parking-lot bullet.
pub const SEPARATOR: &str = " · ";

/// The dispositions a bullet may end with, and the status each settles.
const DISPOSITIONS: &[(&str, &str)] = &[
    ("fixed", "approved"),
    ("ignored", "ignored"),
    ("answered", "approved"),
    ("rejected-because", "rejected"),
    ("accepted-tradeoff", "approved"),
];

static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ *(- )?(\*\*)?(Default|Rollback):").expect("compiles"));
static JOIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]*\r?\n[ \t]*").expect("compiles"));

/// A bullet read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bullet {
    pub title: String,
    pub status: String,
    pub by: String,
    pub rest: String,
    pub markers: Vec<String>,
}

/// Whether a line is a `Default:` or `Rollback:` line.
#[must_use]
pub fn is_marker(line: &str) -> bool {
    MARKER.is_match(line)
}

/// Read a bullet. A line break and the indentation after it read as one space; the last
/// disposition is the one that counts; with none the decision is open.
#[must_use]
pub fn parse(bullet: &str) -> Bullet {
    let (mut markers, mut prose_lines) = (Vec::new(), Vec::new());
    for line in bullet.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if is_marker(line) {
            markers.push(line.to_owned());
        } else {
            prose_lines.push(line);
        }
    }
    let prose = prose_lines.join("\n");
    let prose = JOIN.replace_all(&prose, " ");
    let prose = prose.strip_prefix("- ").unwrap_or(&prose);
    let prose = prose.trim_start_matches(' ').trim_end_matches(' ');
    let (title, rest) = match prose.find(SEPARATOR) {
        Some(at) => (&prose[..at], &prose[at + SEPARATOR.len()..]),
        None => (prose, ""),
    };
    let low = prose.to_ascii_lowercase();
    let mut best: Option<(usize, &str, &str)> = None;
    for (name, status) in DISPOSITIONS {
        let needle = format!("{SEPARATOR}{name}");
        for (at, _) in low.match_indices(&needle) {
            if best.is_none_or(|(b, _, _)| at > b) {
                best = Some((at, name, status));
            }
        }
    }
    let mut parsed = Bullet {
        title: title.trim_matches(' ').to_owned(),
        status: "open".to_owned(),
        by: String::new(),
        rest: rest.trim_matches(' ').to_owned(),
        markers,
    };
    if let Some((at, name, status)) = best {
        status.clone_into(&mut parsed.status);
        if name == "answered" {
            let after = &prose[at + SEPARATOR.len() + name.len()..];
            if after.to_ascii_lowercase().starts_with(" by ") {
                let who = &after[4..];
                let who = match who.find(':') {
                    Some(colon) if colon > 0 => &who[..colon],
                    _ => who,
                };
                who.trim_matches(' ').clone_into(&mut parsed.by);
            }
        }
    }
    parsed
}

/// Whether a title is a watchman revival or a stop at a usage limit: information, not a question.
#[must_use]
pub fn is_notice_title(title: &str) -> bool {
    title.starts_with("[notice]") && (title.contains("revived") || title.contains("usage limit"))
}

fn body(title: &str, rest: &str, markers: &[String]) -> String {
    let mut out = format!("# {title}\n");
    if !rest.is_empty() || !markers.is_empty() {
        out.push('\n');
    }
    if !rest.is_empty() {
        out.push_str(rest);
        out.push('\n');
    }
    if !rest.is_empty() && !markers.is_empty() {
        out.push('\n');
    }
    if !markers.is_empty() {
        out.push_str(&markers.join("\n"));
        out.push('\n');
    }
    out
}

/// What a new decision file records about where it was parked.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub run: String,
    /// The item as a person reads it, or empty.
    pub item: String,
    pub created: String,
}

/// A new decision file's text.
#[must_use]
pub fn decision_file(bullet: &Bullet, context: &Context) -> String {
    let open = bullet.status == "open";
    let mut fields: Vec<(&str, &str)> = vec![("kind", "decision"), ("run", &context.run)];
    if !context.item.is_empty() {
        fields.push(("item", &context.item));
    }
    fields.push(("status", &bullet.status));
    if !open && !bullet.by.is_empty() {
        fields.push(("by", &bullet.by));
    }
    fields.push(("created", &context.created));
    if !open {
        fields.push(("answered", &context.created));
    }
    record::write(&fields, &body(&bullet.title, &bullet.rest, &bullet.markers))
}

/// A new notice file's text: no status, who or answer, since a notice asks nothing.
#[must_use]
pub fn notice_file(bullet: &Bullet, context: &Context) -> String {
    let mut fields: Vec<(&str, &str)> = vec![("kind", "notice"), ("run", &context.run)];
    if !context.item.is_empty() {
        fields.push(("during", &context.item));
    }
    fields.push(("created", &context.created));
    record::write(&fields, &body(&bullet.title, &bullet.rest, &bullet.markers))
}

/// A decision file's prose below its title, markers left out, as one line.
#[must_use]
pub fn prose(text: &str) -> String {
    record::body(text)
        .lines()
        .skip(1)
        .filter(|line| !is_marker(line))
        .map(|line| line.trim_end_matches('\r').trim_matches([' ', '\t']))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A decision file's title: the first line of its body without `# `.
#[must_use]
pub fn title(text: &str) -> String {
    let body = record::body(text);
    let first = body.split('\n').next().unwrap_or_default();
    first.strip_prefix("# ").unwrap_or(first).to_owned()
}

/// The id at the end of a decision file's name: a letter then three letters or digits.
#[must_use]
pub fn file_id(name: &str) -> Option<String> {
    let base = name.strip_suffix(".md").unwrap_or(name);
    let id = base.rsplit_once('-').map_or(base, |(_, id)| id);
    let b = id.as_bytes();
    (b.len() == 4
        && b[0].is_ascii_lowercase()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
    .then(|| id.to_owned())
}

/// Whether a decision file is a notice: `kind: notice`, or an older notice written as a decision.
#[must_use]
pub fn is_notice(text: &str) -> bool {
    if record::get(text, "kind") == "notice" {
        return true;
    }
    let body = record::body(text);
    let first = body.split('\n').next().unwrap_or_default();
    let first = first.strip_suffix('\r').unwrap_or(first);
    is_notice_title(first.strip_prefix("# ").unwrap_or(first))
}

/// A decision file as the parking-lot bullet a reader expects, with its markers after it; empty
/// for a notice or a file with no title. An answered decision ends with its disposition unless its
/// prose already carries one.
#[must_use]
pub fn bullet(text: &str) -> String {
    if is_notice(text) {
        return String::new();
    }
    let body = record::body(text);
    if body.is_empty() {
        return String::new();
    }
    let (mut title, mut prose, mut markers) = (String::new(), String::new(), Vec::new());
    for (index, line) in body.split_terminator('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if index == 0 {
            line.strip_prefix("# ")
                .unwrap_or(line)
                .trim_matches(' ')
                .clone_into(&mut title);
            continue;
        }
        if is_marker(line) {
            markers.push(line.to_owned());
        } else if !line.is_empty() {
            if !prose.is_empty() {
                prose.push(' ');
            }
            prose.push_str(line);
        }
    }
    if title.is_empty() {
        return String::new();
    }
    let status = record::get(text, "status");
    let (by, answered) = (record::get(text, "by"), record::get(text, "answered"));
    let low = prose.to_lowercase();
    let disposed = DISPOSITIONS
        .iter()
        .any(|(name, _)| low.contains(&format!("{SEPARATOR}{name}")));
    let suffix = match status.as_str() {
        _ if disposed => String::new(),
        "approved" | "follow-up" => {
            let mut s = format!("{SEPARATOR}answered by");
            if !by.is_empty() {
                s.push(' ');
                s.push_str(&by);
            }
            s.push(':');
            if !answered.is_empty() {
                s.push(' ');
                s.push_str(&answered);
            }
            s
        }
        "rejected" => {
            let mut s = format!("{SEPARATOR}rejected-because");
            if !answered.is_empty() {
                s.push(' ');
                s.push_str(&answered);
            }
            s
        }
        "ignored" => format!("{SEPARATOR}ignored"),
        _ => String::new(),
    };
    let mut out = format!("- {title}");
    if !prose.is_empty() {
        out.push_str(SEPARATOR);
        out.push_str(&prose);
    }
    out.push_str(&suffix);
    out.push('\n');
    for marker in markers {
        out.push_str(&marker);
        out.push('\n');
    }
    out
}
