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
/// A part that only names the item a bullet is about, as in `Item 25 · <question> · …`.
static ITEM_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^item [0-9]+:?$").expect("compiles"));
static JOIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]*\r?\n[ \t]*").expect("compiles"));

static ANSWERED_AT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^([0-9]{4}-[0-9]{2}-[0-9]{2}[ T][0-9]{2}:[0-9]{2}(?::[0-9]{2})?(?: ?(?:\(UTC[+-][0-9]{2}:[0-9]{2}\)|[+-][0-9]{2}:[0-9]{2}|Z))?)[ \t]*(?:[—–·:;,-]+[ \t]*)?(.*)$",
    )
    .expect("compiles")
});

/// How a decision stands, as the `status` of its record says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    Open,
    /// Answered with a status this version has no word for, or the older plain `answered`.
    Answered,
    Approved,
    Rejected,
    FollowUp,
    Ignored,
}

impl State {
    /// The state a `status` field names. No status is an open decision; a status this version
    /// does not know is still an answer.
    #[must_use]
    pub fn of(status: &str) -> Self {
        match status.trim() {
            "" | "open" => Self::Open,
            "approved" => Self::Approved,
            "rejected" => Self::Rejected,
            "follow-up" => Self::FollowUp,
            "ignored" => Self::Ignored,
            _ => Self::Answered,
        }
    }

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Answered => "answered",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::FollowUp => "follow-up",
            Self::Ignored => "ignored",
        }
    }

    #[must_use]
    pub fn is_open(self) -> bool {
        self == Self::Open
    }
}

/// Whether a record with this `kind` and title is a notice, in either form it has been written:
/// `kind: notice`, or the older `[notice]` title, whatever kind and status that record carries.
/// A notice is information: it is never a question, open or answered.
#[must_use]
pub fn is_notice_record(kind: &str, title: &str) -> bool {
    kind.trim() == "notice" || title.trim_start().starts_with("[notice]")
}

/// The `answered` field read: when the answer was given, as written, and what was said after it.
/// A field with no time at its start gives no time and keeps all of its text as the answer.
#[must_use]
pub fn answered_parts(field: &str) -> (String, String) {
    let field = field.trim();
    ANSWERED_AT.captures(field).map_or_else(
        || (String::new(), field.to_owned()),
        |found| (found[1].to_owned(), found[2].trim().to_owned()),
    )
}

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
    let (mut title, mut rest) = match prose.find(SEPARATOR) {
        Some(at) => (&prose[..at], &prose[at + SEPARATOR.len()..]),
        None => (prose, ""),
    };
    // The decision's record already names its item; the question is the title.
    if is_item_only(title) && !rest.is_empty() {
        (title, rest) = match rest.find(SEPARATOR) {
            Some(at) => (&rest[..at], &rest[at + SEPARATOR.len()..]),
            None => (rest, ""),
        };
    }
    let mut parsed = Bullet {
        title: title.trim_matches(' ').to_owned(),
        status: "open".to_owned(),
        by: String::new(),
        rest: rest.trim_matches(' ').to_owned(),
        markers,
    };
    if let Some((at, name, status)) = last_disposition(&prose.to_ascii_lowercase()) {
        status.clone_into(&mut parsed.status);
        if name == "answered" {
            parsed.by = answered_by(&prose[at + SEPARATOR.len() + name.len()..]);
        }
    }
    parsed
}

/// The last disposition the lowercased prose names: where, its name and the status it sets.
fn last_disposition(low: &str) -> Option<(usize, &'static str, &'static str)> {
    let mut best: Option<(usize, &str, &str)> = None;
    for (name, status) in DISPOSITIONS {
        let needle = format!("{SEPARATOR}{name}");
        for (at, _) in low.match_indices(&needle) {
            if best.is_none_or(|(b, _, _)| at > b) {
                best = Some((at, name, status));
            }
        }
    }
    best
}

/// Who answered, from the text after `answered`: ` by <who>`, up to a colon; empty for none.
fn answered_by(after: &str) -> String {
    if !after.to_ascii_lowercase().starts_with(" by ") {
        return String::new();
    }
    let who = &after[4..];
    let who = match who.find(':') {
        Some(colon) if colon > 0 => &who[..colon],
        _ => who,
    };
    who.trim_matches(' ').to_owned()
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

/// A title that only names the item its decision is about, as in `Item 25`.
#[must_use]
pub fn is_item_only(title: &str) -> bool {
    ITEM_ONLY.is_match(title.trim_matches(' '))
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
    let (title, prose, markers) = split_body(&body);
    if title.is_empty() {
        return String::new();
    }
    let low = prose.to_lowercase();
    let disposed = DISPOSITIONS
        .iter()
        .any(|(name, _)| low.contains(&format!("{SEPARATOR}{name}")));
    let suffix = if disposed {
        String::new()
    } else {
        disposition_suffix(
            &record::get(text, "status"),
            &record::get(text, "by"),
            &record::get(text, "answered"),
        )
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

/// A decision body's title, its prose as one line, and its marker lines.
fn split_body(body: &str) -> (String, String, Vec<String>) {
    let (mut title, mut prose, mut markers) = (String::new(), String::new(), Vec::new());
    for (index, line) in body.split_terminator('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if index == 0 {
            line.strip_prefix("# ")
                .unwrap_or(line)
                .trim_matches(' ')
                .clone_into(&mut title);
        } else if is_marker(line) {
            markers.push(line.to_owned());
        } else if !line.is_empty() {
            if !prose.is_empty() {
                prose.push(' ');
            }
            prose.push_str(line);
        }
    }
    (title, prose, markers)
}

/// The disposition an answered decision's bullet ends with, from its record's fields.
fn disposition_suffix(status: &str, by: &str, answered: &str) -> String {
    let with_answer = |mut s: String| {
        if !answered.is_empty() {
            s.push(' ');
            s.push_str(answered);
        }
        s
    };
    match status {
        "approved" | "follow-up" => {
            let mut s = format!("{SEPARATOR}answered by");
            if !by.is_empty() {
                s.push(' ');
                s.push_str(by);
            }
            s.push(':');
            with_answer(s)
        }
        "rejected" => with_answer(format!("{SEPARATOR}rejected-because")),
        "ignored" => format!("{SEPARATOR}ignored"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_names_one_state_and_an_unknown_one_is_still_an_answer() {
        for (status, state) in [
            ("", State::Open),
            ("open", State::Open),
            ("approved", State::Approved),
            ("rejected", State::Rejected),
            ("follow-up", State::FollowUp),
            ("ignored", State::Ignored),
            ("answered", State::Answered),
            ("settled-elsewhere", State::Answered),
        ] {
            assert_eq!(State::of(status), state, "{status}");
            assert_eq!(State::of(state.word()), state);
        }
    }

    #[test]
    fn a_notice_is_one_in_either_form_whatever_else_its_record_says() {
        assert!(is_notice_record("notice", "The shift was revived"));
        assert!(is_notice_record(
            "decision",
            "[notice] 2026-12-01 03:10 — stopped"
        ));
        assert!(!is_notice_record("decision", "Keep the column name"));
        assert!(!is_notice_record("", "A note about [notice] titles"));
    }

    #[test]
    fn a_bullet_that_opens_with_its_item_alone_is_titled_by_its_question() {
        let read = parse("- Item 25 · Where may a damaged record be recovered from? · default applied: only from Git");
        assert_eq!(read.title, "Where may a damaged record be recovered from?");
        assert_eq!(read.rest, "default applied: only from Git");
        assert_eq!(
            parse("- Item 25 — Which one? · default applied: a").title,
            "Item 25 — Which one?"
        );
    }

    #[test]
    fn an_answer_is_read_with_or_without_its_time_and_keeps_what_follows() {
        assert_eq!(
            answered_parts("2026-12-12 14:06 (UTC+04:00)"),
            ("2026-12-12 14:06 (UTC+04:00)".into(), String::new())
        );
        assert_eq!(
            answered_parts("2026-12-12 14:06 (UTC+04:00) — owner: do all eight in this run"),
            (
                "2026-12-12 14:06 (UTC+04:00)".into(),
                "owner: do all eight in this run".into()
            )
        );
        assert_eq!(
            answered_parts("2026-12-12T14:06:30+04:00 · yes"),
            ("2026-12-12T14:06:30+04:00".into(), "yes".into())
        );
        assert_eq!(
            answered_parts("by the owner, in chat"),
            (String::new(), "by the owner, in chat".into())
        );
        assert_eq!(answered_parts(""), (String::new(), String::new()));
    }
}
