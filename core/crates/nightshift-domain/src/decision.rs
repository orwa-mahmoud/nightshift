//! A parked decision: one parking-lot bullet read into its title, status, who answered, the rest
//! of its prose and its `Default:` and `Rollback:` lines, and the file it is written as.

use std::sync::LazyLock;

use regex::Regex;

use crate::person::{Actor, COMPUTER};
use crate::record;

/// The separator between the parts of a parking-lot bullet.
pub const SEPARATOR: &str = " · ";

/// The disposition of an answer a person gave.
const ANSWERED: (&str, &str) = ("answered", "approved");

/// The dispositions a bullet may end with, and the status each settles.
const DISPOSITIONS: &[(&str, &str)] = &[
    ("fixed", "approved"),
    ("ignored", "ignored"),
    ANSWERED,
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
/// A disposition as a person writes one: after a `·` anywhere in a line or at its start, in bold or
/// not, with nothing that makes it part of a longer word.
static DISPOSED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)(?:^|[ \t])·[ \t]*[*_`]{0,3}(fixed|ignored|answered|rejected-because|accepted-tradeoff)(?:$|[^\w-]|-(?:by|in|on)\b)")
        .expect("compiles")
});
/// A disposition by its date alone, on a line or after a `·`: `· decision 2026-09-07 — keep it`.
static DATED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)(?:^|[ \t])·[ \t]*[*_`]{0,3}(?:resolved|decision|decided) [0-9]{4}-[0-9]{2}-[0-9]{2}[*_`]{0,3}[ \t]*(?:$|[—–:.-])")
        .expect("compiles")
});
/// The word a settled entry opens with, in bold: `**Resolved 2026-09-07 — …**`, `**Superseded.**`.
static SETTLED_LEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:# |- )?(?:\*\*|__)(resolved|answered|accepted|approved|rejected|superseded|withdrawn|ignored)(?: (?:trade-?offs?|by [^*_—–:.]+|[0-9]{4}-[0-9]{2}-[0-9]{2}))?(?:\*\*|__| *[—–:.]| - )")
        .expect("compiles")
});
/// A code block, on lines of its own or joined into one, whose text is quoted and settles nothing.
static CODE_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)```.*?```").expect("compiles"));

/// The header field that holds a record's priority, and the one that holds its tags.
pub const PRIORITY: &str = "priority";
pub const TAGS: &str = "tags";

/// How many characters a title has before it is cut at a pause: what a card or a table row shows.
const TITLE_ROOM: usize = 100;
/// The least a title keeps when it is cut at a pause rather than between words.
const TITLE_LEAST: usize = 30;

/// A line or a part of a bullet that gives its priority or its tags.
static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^ *(?:- )?(?:\*\*)?(priority|tags):(?:\*\*)? *(.*?) *$").expect("compiles")
});
/// The item a heading opens with, when the question follows it.
static ITEM_LEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^item [0-9]+ *(?:[—–:·-]) *").expect("compiles"));
/// The end of a sentence that another one follows, in a script with capitals or without.
static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("[.?!؟۔।][\"”)`]* +[\"“(`*]*[\\p{Lu}\\p{Lo}]|[。！？]").expect("compiles")
});
/// Words that end in a full stop inside a sentence.
const SHORTENED: [&str; 8] = ["e.g", "i.e", "vs", "etc", "cf", "approx", "no", "incl"];
static DATE_ONLY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\[?[0-9]{4}-[0-9]{2}-[0-9]{2}(?:[ T][0-9]{2}:[0-9]{2}(?::[0-9]{2})?)?(?: ?\(UTC[+-][0-9]{2}:[0-9]{2}\))?\]?[ \t]*[—–:·-]*[ \t]*$")
        .expect("compiles")
});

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
    /// Put off into a draft, its default in force.
    Later,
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
            "later" => Self::Later,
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
            Self::Later => "later",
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
    kind.trim() == "notice" || is_notice_title(title)
}

/// How the decision file `text` stands: by its `status`, and while that is open, by the answer a
/// person wrote into its words instead, as an entry of the parking lot is answered.
#[must_use]
pub fn standing(text: &str) -> State {
    let state = State::of(&record::get(text, "status"));
    if !state.is_open() {
        return state;
    }
    let body = record::body(text);
    written_in(&body).map_or(state, |found| State::of(found.status))
}

/// Whether an entry's words say that it is settled.
#[must_use]
pub fn settled(entry: &str) -> bool {
    written_in(entry).is_some()
}

/// Who answered and what they said, from the answer a person wrote into the words of a decision
/// file whose header names none; both empty when there is none.
#[must_use]
pub fn answered_in(text: &str) -> (String, String) {
    if !State::of(&record::get(text, "status")).is_open() {
        return (String::new(), String::new());
    }
    let body = record::body(text);
    let Some(found) = written_in(&body).filter(|found| !found.name.is_empty()) else {
        return (String::new(), String::new());
    };
    let after = &body[found.end..];
    let after = after.lines().next().unwrap_or_default();
    let said = after
        .split_once(':')
        .map_or(after, |(_, said)| said)
        .trim_matches([' ', '*', '_', '—', '–', '-', '.', '\t']);
    (answered_by(after), said.to_owned())
}

/// The header field that names who answered.
const BY: &str = "by";

/// Who answered the decision file `text`, as its header says.
#[must_use]
pub fn answerer(text: &str) -> Actor {
    Actor::new(record::get(text, BY), record::get(text, COMPUTER))
}

/// The decision file `text` with `who` as the one who answered, in place of an earlier one. The
/// computer's field stands only in a record that has named one. `None` when it has no header.
#[must_use]
pub fn with_answerer(text: &str, who: &Actor) -> Option<String> {
    let text = record::set(text, BY, &who.person)?;
    if who.computer.is_empty() && record::get(&text, COMPUTER).is_empty() {
        return Some(text);
    }
    record::set(&text, COMPUTER, &who.computer)
}

/// An answer written into the words of an entry.
struct Written {
    /// Where its disposition ends.
    end: usize,
    /// The disposition; empty when only the opening says that the entry is settled.
    name: &'static str,
    status: &'static str,
}

/// The answer `text` holds: the last disposition outside a code block, else the word its bold
/// opening settles it with.
fn written_in(text: &str) -> Option<Written> {
    let quoted: Vec<(usize, usize)> = CODE_BLOCK
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .collect();
    let in_code = |at: usize| quoted.iter().any(|(from, to)| (*from..*to).contains(&at));
    DISPOSED
        .captures_iter(text)
        .filter_map(|found| found.get(1))
        .filter(|m| {
            let of_the_default = text[m.end()..].starts_with(" by default");
            !of_the_default && !in_code(m.start())
        })
        .filter_map(|m| {
            let (name, status) = DISPOSITIONS
                .iter()
                .find(|(name, _)| m.as_str().eq_ignore_ascii_case(name))?;
            Some(Written {
                end: m.end(),
                name,
                status,
            })
        })
        .last()
        .or_else(|| {
            let dated = DATED
                .find_iter(text)
                .filter(|m| !in_code(m.start()))
                .last()?;
            let (name, status) = ANSWERED;
            Some(Written {
                end: dated.end(),
                name,
                status,
            })
        })
        .or_else(|| {
            let word = SETTLED_LEAD.captures(text.trim_start())?.get(1)?;
            let status = match word.as_str().to_ascii_lowercase().as_str() {
                "rejected" => "rejected",
                "ignored" | "superseded" | "withdrawn" => "ignored",
                _ => "approved",
            };
            Some(Written {
                end: 0,
                name: "",
                status,
            })
        })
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

/// The heading an answer is written under.
pub const ANSWER_HEADING: &str = "\n## Answer\n";

/// What the runtime itself writes under an answer, beside the person's words: where the question
/// went, and that its default stays.
static ADDED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:\[(?:[^\]\\]|\\.)+\]\([^)]*\)|Put off into the draft \[.*|The default stays in force: .*|What the shift did stays in force\.|Nothing changes now\.|This answer came after the default was applied: a follow-up\.)$")
        .expect("compiles")
});

/// The person's own words in the last answer under a record's `text`; empty when there are none.
#[must_use]
pub fn said_in(text: &str) -> String {
    let Some((_, last)) = text.rsplit_once(ANSWER_HEADING) else {
        return String::new();
    };
    last.trim()
        .split("\n\n")
        .skip(1)
        .map(str::trim)
        .filter(|part| !part.is_empty() && !ADDED.is_match(part))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// A bullet read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bullet {
    pub title: String,
    pub status: String,
    pub by: String,
    pub rest: String,
    pub markers: Vec<String>,
    /// The priority and the tags it names, as written; empty when it names none.
    pub priority: String,
    pub tags: String,
}

/// The tags a `tags` field lists, separated by commas.
#[must_use]
pub fn tags_of(field: &str) -> Vec<String> {
    field
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `text` as a person starts a sentence with it.
pub(crate) fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_default(|first| first.to_uppercase().collect::<String>() + chars.as_str())
}

/// The short title `question` is shown under: its bold opening, else all of it when a row shows as
/// much, else its first sentence, cut at a pause when that is still too long.
fn short(question: &str) -> String {
    if let Some((lead, _)) = question
        .strip_prefix("**")
        .and_then(|rest| rest.split_once("**"))
    {
        return cut(lead.trim().trim_end_matches('.'));
    }
    if question.chars().count() <= TITLE_ROOM {
        return question.trim_end_matches('.').to_owned();
    }
    let sentence = SENTENCE_END
        .find_iter(question)
        .map(|m| m.start())
        // A mark inside code is part of a name, and one after a number alone counts an item.
        .find(|&at| {
            let before = &question[..at];
            let last = before.rsplit([' ', '(']).next().unwrap_or_default();
            before.matches('`').count().is_multiple_of(2)
                && !last.bytes().all(|b| b.is_ascii_digit())
                && !SHORTENED.iter().any(|w| last.eq_ignore_ascii_case(w))
        })
        .map_or(question, |at| {
            let mark = question[at..].chars().next().map_or(0, char::len_utf8);
            &question[..at + mark]
        });
    cut(sentence.trim_end_matches('.'))
}

/// The words that open a clause of their own: what stands before one is a whole phrase.
const CLAUSE_WORDS: [&str; 8] = [
    " so ",
    " because ",
    " but ",
    " which ",
    " while ",
    " until ",
    " unless ",
    " instead of ",
];

/// Whether a phrase closes every bracket and name in code it opens.
fn whole(phrase: &str) -> bool {
    phrase.matches('`').count().is_multiple_of(2)
        && phrase.matches('(').count() == phrase.matches(')').count()
}

/// `title` short enough to show: the whole phrase before its last pause, or before a clause it goes
/// on with, or the words that fit when it has neither, marked as cut.
fn cut(title: &str) -> String {
    let Some((room, _)) = title.char_indices().nth(TITLE_ROOM) else {
        return title.to_owned();
    };
    let head = &title[..room];
    let least = title
        .char_indices()
        .nth(TITLE_LEAST)
        .map_or(0, |(at, _)| at);
    let end_at = |pauses: &[&str]| {
        pauses
            .iter()
            .filter_map(|p| head.rfind(p))
            .max()
            .filter(|&at| at >= least)
    };
    // A comma may only part the words of a list, so a stronger pause goes before it.
    let phrase = end_at(&["; ", ": ", " — ", " – ", " ("])
        .filter(|&at| whole(&head[..at]))
        .or_else(|| end_at(&CLAUSE_WORDS).filter(|&at| whole(&head[..at])));
    if let Some(at) = phrase {
        return head[..at].trim_end_matches([' ', ',']).to_owned();
    }
    let at = end_at(&[", "]).or_else(|| head.rfind(' ')).unwrap_or(room);
    let mut kept = head[..at].trim_end().to_owned();
    // A name in code that the cut opened is closed again.
    if !kept.matches('`').count().is_multiple_of(2) {
        kept.push('`');
    }
    kept + "…"
}

/// The title a decision is shown under and the text below it, from its heading and its body.
///
/// A heading that only names the item gives way to the question its text opens with, and one that
/// only dates it to the text's first line. A heading that holds the whole question is shown short,
/// and the text then opens with all of it: nothing a record says is left out.
#[must_use]
pub fn headline(heading: &str, text: &str) -> (String, String) {
    let heading = heading.trim();
    if is_item_only(heading) {
        let question = text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .and_then(|l| l.split(SEPARATOR).next())
            .map(str::trim)
            .filter(|q| !q.is_empty());
        if let Some(question) = question {
            return (short(&capitalised(question)), text.to_owned());
        }
    }
    if DATE_ONLY.is_match(heading) {
        // The first line as words: a list mark, a quote mark and emphasis marks are not the title.
        let first = text
            .lines()
            .map(|l| {
                l.trim()
                    .trim_start_matches(['-', '#', '>', ' '])
                    .replace("**", "")
                    .replace("__", "")
                    .replace('`', "")
                    .trim()
                    .to_owned()
            })
            .find(|l| !l.is_empty());
        return (first.unwrap_or_else(|| heading.to_owned()), text.to_owned());
    }
    if heading.starts_with('[') {
        return (heading.to_owned(), text.to_owned());
    }
    let question = match ITEM_LEAD.find(heading) {
        Some(lead) if lead.end() < heading.len() => capitalised(&heading[lead.end()..]),
        _ => heading.to_owned(),
    };
    let title = short(&question);
    if title == question.trim_end_matches('.') || question == format!("**{title}**") {
        return (title, text.to_owned());
    }
    let text = if text.is_empty() {
        question
    } else {
        format!("{question}\n\n{text}")
    };
    (title, text)
}

/// The title the decision file `text` is shown under, from its first heading; empty when it has
/// none.
#[must_use]
pub fn shown_title(text: &str) -> String {
    let body = record::body(text).replace("\r\n", "\n");
    let Some(at) = body
        .starts_with("# ")
        .then_some(0)
        .or_else(|| body.find("\n# ").map(|at| at + 1))
    else {
        return String::new();
    };
    let (heading, after) = body[at + 2..]
        .split_once('\n')
        .unwrap_or((&body[at + 2..], ""));
    headline(heading, after.trim()).0
}

/// Whether a line is a `Default:` or `Rollback:` line.
#[must_use]
pub fn is_marker(line: &str) -> bool {
    MARKER.is_match(line)
}

/// Read a bullet, or an entry under a heading of its own, which titles it. A line break and the
/// indentation after it read as one space; the last disposition is the one that counts; with none
/// the decision is open.
#[must_use]
pub fn parse(bullet: &str) -> Bullet {
    let bullet = &*crate::inbox::as_bullet(bullet);
    let (mut markers, mut prose_lines) = (Vec::new(), Vec::new());
    let mut labels = Labels::default();
    for line in bullet.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if is_marker(line) {
            markers.push(line.to_owned());
        } else if !labels.takes(line) {
            prose_lines.push(line);
        }
    }
    let prose = prose_lines.join("\n");
    let prose = JOIN.replace_all(&prose, " ");
    let prose = prose.strip_prefix("- ").unwrap_or(&prose);
    let prose = prose.trim_start_matches(' ').trim_end_matches(' ');
    let kept = prose
        .split(SEPARATOR)
        .enumerate()
        .filter(|(at, part)| *at == 0 || !labels.takes(part))
        .map(|(_, part)| part)
        .collect::<Vec<_>>()
        .join(SEPARATOR);
    let prose = kept.as_str();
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
        priority: labels.priority,
        tags: labels.tags,
    };
    // An answer may stand at the end of the entry's `Default:` line as well.
    let markers = parsed.markers.join("\n");
    let found = written_in(prose)
        .map(|found| (found, prose))
        .or_else(|| written_in(&markers).map(|found| (found, markers.as_str())));
    if let Some((found, words)) = found {
        found.status.clone_into(&mut parsed.status);
        if found.name == "answered" {
            parsed.by = answered_by(&words[found.end..]);
        }
    }
    parsed
}

/// The labels taken out of a bullet as it is read; the last one named is the one that counts.
#[derive(Default)]
struct Labels {
    priority: String,
    tags: String,
}

impl Labels {
    /// Whether `part` gives a label and nothing else, in which case it is kept here.
    fn takes(&mut self, part: &str) -> bool {
        let Some(found) = LABEL.captures(part) else {
            return false;
        };
        let value = found[2].to_owned();
        if found[1].eq_ignore_ascii_case(PRIORITY) {
            self.priority = value;
        } else {
            self.tags = value;
        }
        true
    }
}

/// Who answered, from the text after `answered`: ` by <who>`, up to a colon; empty for none.
fn answered_by(after: &str) -> String {
    let after = after.trim_start_matches(['*', '_', '`']);
    if !after
        .get(..4)
        .is_some_and(|lead| lead.eq_ignore_ascii_case(" by "))
    {
        return String::new();
    }
    let who = after[4..].lines().next().unwrap_or_default();
    let who = match who.find(':') {
        Some(colon) if colon > 0 => &who[..colon],
        _ => who,
    };
    who.trim_matches(' ').to_owned()
}

/// Whether a title is a notice's: something the runtime tells the owner, whatever it is about.
#[must_use]
pub fn is_notice_title(title: &str) -> bool {
    title.trim_start().starts_with("[notice]")
}

/// Whether a notice's title says that the watchman brought the session back, in any words an
/// earlier version wrote it in.
#[must_use]
pub fn is_revival_title(title: &str) -> bool {
    is_notice_title(title)
        && ["revived", "started a fresh session"]
            .iter()
            .any(|words| title.contains(words))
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
    let mut fields: Vec<(&str, &str)> = vec![("kind", "decision"), ("shift", &context.run)];
    if !context.item.is_empty() {
        fields.push(("item", &context.item));
    }
    fields.push(("status", &bullet.status));
    for (name, value) in [(PRIORITY, &bullet.priority), (TAGS, &bullet.tags)] {
        if !value.is_empty() {
            fields.push((name, value));
        }
    }
    if !open && !bullet.by.is_empty() {
        fields.push((BY, &bullet.by));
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
    let mut fields: Vec<(&str, &str)> = vec![("kind", "notice"), ("shift", &context.run)];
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
    let suffix = if written_in(&prose).is_some() {
        String::new()
    } else {
        disposition_suffix(
            &record::get(text, "status"),
            &answerer(text).to_string(),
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
        "approved" | "follow-up" | "later" => {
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
    fn a_heading_that_holds_the_question_is_shown_short_and_loses_nothing() {
        let shown = |heading: &str, text: &str| headline(heading, text);
        // The item has a place of its own in the record.
        assert_eq!(
            shown(
                "Item 24: where a turned-off model is flagged",
                "Default: here."
            ),
            (
                "Where a turned-off model is flagged".to_owned(),
                "Default: here.".to_owned()
            )
        );
        let whole =
            "**Releases are now one pull request per component.** Release Please opens three.";
        let (title, text) = shown(whole, "Why not one?");
        assert_eq!(title, "Releases are now one pull request per component");
        assert_eq!(text, format!("{whole}\n\nWhy not one?"));
        let whole = "The health page reads `app.v2 A` twice for item 8. Drafts and once more for the rest. Should both share one read? Default applied: no.";
        let (title, text) = shown(whole, "");
        assert_eq!(
            title,
            "The health page reads `app.v2 A` twice for item 8. Drafts and once more for the rest"
        );
        assert_eq!(text, whole);
        let fits = "Evidence for 8. Park. could not be produced";
        assert_eq!(shown(fits, ""), (fits.to_owned(), String::new()));
        let long = format!(
            "Animation timings are written into each stylesheet: {} and more",
            "seven durations ".repeat(9)
        );
        let (title, text) = shown(&long, "");
        assert_eq!(title, "Animation timings are written into each stylesheet");
        assert_eq!(text, long);
        let joined = "Show how far a filing has come while it copies a large archive, so that nobody closes the window halfway through and has to begin again";
        assert_eq!(
            shown(joined, ""),
            (
                "Show how far a filing has come while it copies a large archive".to_owned(),
                joined.to_owned()
            )
        );
        let unbroken = "word ".repeat(40);
        assert!(shown(&unbroken, "").0.ends_with('…'));
        let shortened = "Keep the raw files, e.g. `x.log`, vs. The Other Way. Then ask the person who wrote them what else they read back.";
        assert_eq!(
            shown(shortened, "").0,
            "Keep the raw files, e.g. `x.log`, vs. The Other Way"
        );
    }

    #[test]
    fn a_record_is_titled_by_its_first_heading_wherever_it_stands() {
        let titled = |body: &str| shown_title(&format!("---\nstatus: open\n---\n{body}"));
        assert_eq!(titled("# Keep it\n\nWhy?\n"), "Keep it");
        assert_eq!(titled("\n\r\n# Keep it\r\n"), "Keep it");
        assert_eq!(titled("No heading here.\n"), "");
    }

    #[test]
    fn a_heading_that_names_only_its_item_gives_way_to_the_question() {
        let text = "does deleting a chat delete its files? · yes · nothing else can reach them";
        assert_eq!(
            headline("Item 25", text),
            (
                "Does deleting a chat delete its files?".to_owned(),
                text.to_owned()
            )
        );
    }

    #[test]
    fn a_bullet_gives_its_priority_and_tags_and_keeps_the_rest_as_written() {
        let read = parse("- Keep the name · priority: High · Rename it later? · tags: docs, design\n  Default: keep it");
        assert_eq!(read.title, "Keep the name");
        assert_eq!(read.rest, "Rename it later?");
        assert_eq!(
            (read.priority.as_str(), read.tags.as_str()),
            ("High", "docs, design")
        );
        assert_eq!(read.markers, ["  Default: keep it"]);
        let read = parse("- Set the priority: high or low · which one?\n  Priority: low");
        assert_eq!(read.title, "Set the priority: high or low");
        assert_eq!(read.priority, "low");
    }

    #[test]
    fn an_answer_counts_wherever_the_entry_holds_it() {
        for (entry, status, by) in [
            (
                "- Keep the name? · answered: yes · it stays as it is",
                "approved",
                "",
            ),
            (
                "- Keep the name?\n\n· answered by Ada: yes",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name?\n  Default: keep it · answered by Ada: yes",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name? · **answered** by Ada: yes",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name? · Rejected-because it breaks links",
                "rejected",
                "",
            ),
            (
                "- **Resolved 2026-09-07 — the name stays.** It is in use.",
                "approved",
                "",
            ),
            (
                "- **Superseded.** The new folder answers it.",
                "ignored",
                "",
            ),
            (
                "- **Accepted tradeoffs.** Two pages say it.",
                "approved",
                "",
            ),
            (
                "### Keep the name?\n\n- one way\n- another way\n\n· answered by Ada: yes",
                "approved",
                "Ada",
            ),
            (
                "- Move the `· answered` mark? · it is a fixed-width · fixed-width column",
                "open",
                "",
            ),
            ("- **Accepted formats** · which ones?", "open", ""),
            ("- Which of these?\n```\n- x · fixed\n```", "open", ""),
        ] {
            let read = parse(entry);
            assert_eq!(
                (read.status.as_str(), read.by.as_str()),
                (status, by),
                "{entry}"
            );
        }
    }

    #[test]
    fn a_disposition_given_by_its_date_settles_the_entry() {
        for entry in [
            "- Keep the name?\n  · decision 2026-09-07 — keep it",
            "- Keep the name?\n  · 2026-09-07\n  · RESOLVED 2026-09-07 — kept",
        ] {
            assert!(settled(entry), "{entry}");
        }
        for entry in [
            "- Keep the name?\n  · decision wanted by 2026-09-07",
            "- Keep the name? · 2026-09-07",
            "- Which decision 2026-09-07 made?",
        ] {
            assert!(!settled(entry), "{entry}");
        }
    }

    #[test]
    fn an_open_record_answered_in_its_words_is_answered() {
        let text = "---\nkind: decision\nstatus: open\n---\n# Keep the name?\n\nIt is long.\n\n· answered by Ada: yes, keep it\n";
        assert_eq!(standing(text), State::Approved);
        assert_eq!(
            answered_in(text),
            ("Ada".to_owned(), "yes, keep it".to_owned())
        );
        let open = text.replace("· answered by Ada: yes, keep it\n", "Default: keep it\n");
        assert_eq!(standing(&open), State::Open);
        assert_eq!(answered_in(&open), (String::new(), String::new()));
    }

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
