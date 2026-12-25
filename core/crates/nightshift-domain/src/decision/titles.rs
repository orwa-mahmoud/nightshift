//! The short title a decision is shown under, cut from what its line says.

use std::sync::LazyLock;

use regex::Regex;

use super::answers::{going_on, written_in, DATE_ONLY, NAME_END};
use super::{is_item_only, is_marker, parse, Bullet, BLOCK, JOIN, PRIORITY, SEPARATOR};
use crate::record;

pub const TAGS: &str = "tags";

/// How many characters a title has before it is cut at a pause: what a card or a table row shows.
const TITLE_ROOM: usize = 100;

/// The least a title keeps when it is cut at a pause rather than between words.
const TITLE_LEAST: usize = 30;

/// A line or a part of a bullet that gives its priority or its tags.
pub(super) static LABEL: LazyLock<Regex> = LazyLock::new(|| {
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
pub(super) fn whole(phrase: &str) -> bool {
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

/// What parts two clauses of an entry as it is written, where a line may break.
static CLAUSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+·\s+").expect("compiles"));

/// A clause of an entry that gives its priority or its tags.
static LABEL_CLAUSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s+·[ \t]+(?:\*\*)?(?:priority|tags):(?:[^·\r\n]*[^·\s])?").expect("compiles")
});

/// Read an entry as [`parse`] does, with its words as they are written, and the item it opens with,
/// if any. The title is its first clause, or its first paragraph; the rest keeps its lines, its
/// lists and its code, with the `Default:` and `Rollback:` lines in their place.
#[must_use]
pub fn as_written(entry: &str) -> (Bullet, String) {
    let words = unmarked(entry);
    let words: Vec<&str> = words.lines().filter(|l| !LABEL.is_match(l)).collect();
    let words = LABEL_CLAUSE.replace_all(&words.join("\n"), "").into_owned();
    let (mut title, mut rest) = first_clause(&words);
    let mut item = String::new();
    if is_item_only(&title) && !rest.is_empty() {
        item = title;
        (title, rest) = first_clause(&rest);
    }
    let read = Bullet {
        title,
        rest,
        markers: Vec::new(),
        ..parse(entry)
    };
    (read, item)
}

/// An entry without its mark and the indentation its lines share; one that stands under a heading
/// opens with that heading as a paragraph of its own.
fn unmarked(entry: &str) -> String {
    let (first, below) = entry.split_once('\n').unwrap_or((entry, ""));
    let (first, gap) = match first.strip_prefix(crate::inbox::HEADING) {
        Some(heading) => (heading, "\n\n"),
        None => (first.strip_prefix("- ").unwrap_or(first), "\n"),
    };
    let shared = below
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches(' ').len())
        .min()
        .unwrap_or_default();
    let below: Vec<&str> = below
        .lines()
        .map(|line| line.get(shared..).unwrap_or_default())
        .collect();
    format!("{}{gap}{}", first.trim(), below.join("\n"))
}

/// The first clause of `words` as one line, or their first paragraph when it has none, and the
/// words after it.
fn first_clause(words: &str) -> (String, String) {
    let words = words.trim_start();
    let end: usize = words
        .split_inclusive('\n')
        .enumerate()
        .take_while(|(at, line)| *at == 0 || !(BLOCK.is_match(line.trim()) || is_marker(line)))
        .map(|(_, line)| line.len())
        .sum();
    let (first, below) = words.split_at(end);
    let (title, rest) = match CLAUSE.find(first) {
        Some(mark) => {
            let after = &first[mark.end()..];
            let clause = CLAUSE.split(after).next().unwrap_or_default();
            // A disposition is one only after its `·`.
            let disposed =
                written_in(clause).is_none() && written_in(&format!("· {clause}")).is_some();
            let mark_kept = if disposed { "· " } else { "" };
            (&first[..mark.start()], format!("{mark_kept}{after}{below}"))
        }
        None => (first, below.to_owned()),
    };
    let title = JOIN.replace_all(title.trim(), " ").into_owned();
    (title, rest.trim_start_matches('\n').trim_end().to_owned())
}

/// The labels taken out of a bullet as it is read; the last one named is the one that counts.
#[derive(Default)]
pub(super) struct Labels {
    pub(super) priority: String,
    pub(super) tags: String,
}

impl Labels {
    /// Whether `part` gives a label and nothing else, in which case it is kept here.
    pub(super) fn takes(&mut self, part: &str) -> bool {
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

/// How many words of a name may stand on the line after `answered by`.
const WRAPPED_NAME: usize = 2;

/// Who answered, from the text after `answered`, and the words that follow the name: ` by <who>`,
/// up to a mark, a date or the end of the sentence or the line. A name that goes on on the next
/// line ends there before a colon. Empty, with all of the words, when they name nobody.
pub(super) fn name_in(after: &str) -> (String, String) {
    const BY: &str = "by ";
    let words = going_on(after);
    let marks = words.len() - words.trim_start_matches(['*', '_', '`', '-', ' ']).len();
    let from = marks + BY.len();
    if !words
        .get(marks..from)
        .is_some_and(|lead| lead.eq_ignore_ascii_case(BY))
    {
        return (String::new(), words);
    }
    let who = &words[from..];
    let line = after.lines().next().unwrap_or_default().trim_end();
    let line = line.len().saturating_sub(from);
    let mark = NAME_END
        .captures(who)
        .and_then(|found| found.get(1).or_else(|| found.get(0)))
        .map(|found| found.start());
    let wraps = |end: usize| {
        who[end..].starts_with(':') && who[line..end].split_whitespace().count() <= WRAPPED_NAME
    };
    let end = match mark {
        Some(end) if line == 0 || end <= line || wraps(end) => end,
        None if line == 0 => who.len(),
        _ => line,
    };
    let name = &who[..end];
    let name = if who[end..].starts_with(':') {
        name
    } else {
        name.split_once(',').map_or(name, |(name, _)| name)
    };
    let by = name.trim_matches([' ', '*', '_', '`', '.', ',', '"']);
    (by.to_owned(), who[name.len()..].to_owned())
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
