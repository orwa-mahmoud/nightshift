//! A parked decision: one parking-lot bullet read into its title, status, who answered, the rest
//! of its prose and its `Default:` and `Rollback:` lines, and the file it is written as.

use std::sync::LazyLock;

use regex::{Captures, Match, Regex};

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
/// A date as records write one, and the time and zone that may follow it.
const DATE: &str = "[0-9]{4}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12][0-9]|3[01])";
const TIME: &str = r"(?:[ T](?:[01][0-9]|2[0-3]):[0-5][0-9](?::[0-5][0-9])?(?: ?(?:\(UTC[+-][0-9]{2}:[0-9]{2}\)|[+-][0-9]{2}:[0-9]{2}|Z))?)?";
/// A disposition as a person writes one: after a `·` anywhere in a line or at its start, in bold or
/// not, with nothing that makes it part of a longer word.
static DISPOSED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)(?:^|[ \t])·[ \t]*[*_`]{0,3}(fixed|ignored|answered|rejected-because|accepted-tradeoff)(?:$|[^\w-]|-(?:by|in|on)\b)")
        .expect("compiles")
});
/// An answer written without a `·`: `answered by` after a dash, in brackets or at the start of a
/// line.
static ANSWERED_BY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)(^[ \t]*(?:- +)?|[ \t][—–-][ \t]+|\([ \t]*)([*_]{0,3})(answered)[ \t]+by\b")
        .expect("compiles")
});
/// A word that settles an entry in a clause of its own, `· resolved: kept`, or on a line of its own
/// with the date it was settled on: `Resolved 2026-09-07 — kept`.
static SETTLED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?im)(^[ \t]*(?:- +)?|(?:^|[ \t])·[ \t]*)([*_`]{{0,3}})(resolved|accepted|approved|rejected|superseded|withdrawn|decision|decided)(?:([ \t]+{DATE})[*_`]{{0,3}}[ \t]*(?:$|[—–:.,-])|[*_`]{{0,3}}[ \t]*($|[—–:.])|[ \t]+by\b)"
    ))
    .expect("compiles")
});
/// The word a settled entry opens with, in bold: `**Resolved 2026-09-07 — …**`, `**Superseded.**`,
/// `**Accepted for now.**`. A noun after it makes it a name instead: `**Accepted formats**`.
static SETTLED_LEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^(?:# |- )?(?:\*\*|__)(resolved|answered|accepted|approved|rejected|superseded|withdrawn|ignored)(?:\s+trade-?offs?)?(?:\*\*|__|\s*[—–:.,;(]|\s+-\s|\s+(?:{DATE}|(?:by|in|on|as|with|at|and|because|per|for|after|under|during|the|a|an|this|that|it|to)\b))"
    ))
    .expect("compiles")
});
/// The same word without bold: in square brackets, before a colon, or with its date.
static PLAIN_LEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^(?:# |- )?(?:\[(closed|resolved|answered|accepted|approved|rejected|superseded|withdrawn|ignored)\]|(resolved|accepted|approved|rejected|superseded|withdrawn)(?:(?: by [^:\n]+)?:|\s+{DATE}))"
    ))
    .expect("compiles")
});
/// Where a name after `answered by` ends: at a mark, before a date, or with its sentence.
static NAME_END: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"[:;()]| ·| [—–-]+ |,? +(?:on +)?\[?{DATE}|\p{{L}}{{2,}}([.。])(?: |$)"
    ))
    .expect("compiles")
});
/// When an answer was given, between the name and the words of it.
static GIVEN_AT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^[ ,;(\[\]*_`]*(?:on +)?({DATE}{TIME})[)\]]?"
    ))
    .expect("compiles")
});
/// When an entry was asked: the date it opens with, or a clause that is only a date.
static ASKED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?im)(?:\A[ \t]*(?:(?:-|#+) +)?(?:\*\*|__)?(?:\[[a-z]+\] *)?|(?:^|[ \t])·[ \t]+)(?:(?:asked|parked|raised|filed|added|noted)(?: on)? )?[\[(]?({DATE}{TIME})[)\]]?[ \t]*(?:$|[—–:·]|[.-](?:[ \t]|$))"
    ))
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

/// The start of an `answered` field: the day, its time when it has one, then what was said.
static ANSWERED_AT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^({DATE}{TIME})[ \t]*(?:[—–·:;,-]+[ \t]*)?(.*)$")).expect("compiles")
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

/// Who answered and what they said, from the answer a person wrote into the words of the decision
/// file `text`; both empty when its words hold none.
#[must_use]
pub fn answered_in(text: &str) -> (String, String) {
    let body = record::body(text);
    written_in(&body)
        .map(|found| given(&body, &found))
        .map_or_default(|given| (given.by, given.said))
}

/// The days an entry's own words give: when it was asked, and when it was answered; each empty when
/// they give none.
#[must_use]
pub fn dates_in(entry: &str) -> (String, String) {
    let asked = ASKED
        .captures(entry)
        .map_or_default(|found| found[1].to_owned());
    let answered = written_in(entry).map_or_default(|found| given(entry, &found).at);
    (asked, answered)
}

/// What the words after the one that settles an entry give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Follows {
    /// Who answered, then the answer.
    Who,
    /// The answer.
    Answer,
    /// The entry itself, which opens with that word.
    Entry,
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
    /// Where the word that settles the entry ends.
    end: usize,
    status: &'static str,
    follows: Follows,
    /// Where it opens, for one given after its own words: `yes, keep it (answered by Ada)`.
    after_words: Option<usize>,
}

impl Written {
    /// The answer whose disposition is `word`.
    fn disposed(word: &Match<'_>) -> Option<Self> {
        let (name, status) = DISPOSITIONS
            .iter()
            .find(|(name, _)| word.as_str().eq_ignore_ascii_case(name))?;
        Some(Self {
            end: word.end(),
            status,
            follows: if *name == ANSWERED.0 {
                Follows::Who
            } else {
                Follows::Answer
            },
            after_words: None,
        })
    }

    /// The answer that `word`, which ends at `end`, says is settled.
    fn settled(word: &str, end: usize, follows: Follows) -> Self {
        let status = match word.to_ascii_lowercase().as_str() {
            "rejected" => "rejected",
            "ignored" | "superseded" | "withdrawn" => "ignored",
            _ => ANSWERED.1,
        };
        Self {
            end,
            status,
            follows,
            after_words: None,
        }
    }
}

/// The answer `text` holds: the last disposition outside a code block, else the last clause that
/// says it is settled, else the word it opens with.
fn written_in(text: &str) -> Option<Written> {
    let quoted: Vec<(usize, usize)> = CODE_BLOCK
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .collect();
    let counts = |word: &Match<'_>| {
        let at = word.start();
        let in_code = quoted.iter().any(|(from, to)| (*from..*to).contains(&at));
        !in_code && !text[word.end()..].starts_with(" by default")
    };
    let marked = DISPOSED
        .captures_iter(text)
        .filter_map(|found| found.get(1))
        .filter(|word| counts(word))
        .filter_map(|word| Written::disposed(&word));
    let named = ANSWERED_BY
        .captures_iter(text)
        .filter(|found| gives_an_answer(text, found))
        .filter_map(|found| Some((found.get(1)?, found.get(3)?)))
        .filter(|(_, word)| counts(word))
        .filter_map(|(lead, word)| {
            let own_line = lead.as_str().trim().is_empty();
            Some(Written {
                after_words: (!own_line).then_some(lead.start()),
                ..Written::disposed(&word)?
            })
        });
    marked
        .chain(named)
        .max_by_key(|found| found.end)
        .or_else(|| {
            SETTLED
                .captures_iter(text)
                .filter(|found| settles(text, found))
                .filter_map(|found| found.get(3))
                .filter(|word| counts(word))
                .last()
                .map(|word| Written::settled(word.as_str(), word.end(), Follows::Answer))
        })
        .or_else(|| opened_settled(text))
}

/// Whether what follows `before` in an entry opens its title: nothing but its mark stands there.
fn is_title(before: &str) -> bool {
    before.trim_matches(['-', '#', ' ', '\n', '\r']).is_empty()
}

/// Whether a word that stands first on a line opens it, rather than going on with a sentence that
/// wrapped: it is in bold, or starts with a capital.
fn opens_its_line(marks: &str, word: &str) -> bool {
    !marks.is_empty() || word.starts_with(char::is_uppercase)
}

/// Whether the `answered by` that `found` holds gives an answer: it names somebody, and it is
/// neither the title of the entry, a name in code, a part of a question, nor the end of a sentence
/// that wrapped.
fn gives_an_answer(text: &str, found: &Captures<'_>) -> bool {
    let (Some(lead), Some(word)) = (found.get(1), found.get(3)) else {
        return false;
    };
    let (before, after) = (&text[..lead.start()], &text[word.end()..]);
    let line = before.rsplit('\n').next().unwrap_or_default();
    if is_title(before) || !line.matches('`').count().is_multiple_of(2) {
        return false;
    }
    let who = name_in(after).0;
    if who.is_empty() || who.contains('?') {
        return false;
    }
    match lead.as_str().trim() {
        "(" => after
            .split_once(')')
            .is_none_or(|(_, next)| !next.starts_with('?')),
        "" => {
            opens_its_line(&found[2], word.as_str())
                || after.lines().next().is_some_and(|line| line.contains(':'))
        }
        _ => true,
    }
}

/// Whether the clause or the line `found` in `text` settles its entry: `decision` and `decided`
/// only with their date, and a line below the entry's title that opens with no `·` only with one
/// too.
fn settles(text: &str, found: &Captures<'_>) -> bool {
    let dated = found.get(4).is_some();
    let is = |words: &[&str]| words.iter().any(|w| found[3].eq_ignore_ascii_case(w));
    let decision = is(&["decision", "decided"]);
    if !found[1].contains('·') {
        let below = found
            .get(0)
            .is_some_and(|line| !is_title(&text[..line.start()]));
        return below && dated && !decision && opens_its_line(&found[2], &found[3]);
    }
    // `rejected: the second` may name one of the options of an open question.
    let lists = found
        .get(5)
        .is_some_and(|mark| ["—", "–", ":"].contains(&mark.as_str()))
        && is(&["accepted", "approved", "rejected"]);
    dated || !decision && !lists
}

/// The answer the entry `text` opens with, `**Resolved 2026-09-07 — …**` or `Rejected: …`, unless
/// it opens with a question.
fn opened_settled(text: &str) -> Option<Written> {
    let entry = text.trim_start();
    let skipped = text.len() - entry.len();
    let bold = SETTLED_LEAD
        .captures(entry)
        .and_then(|found| found.get(1))
        .filter(|word| {
            let lead = &entry[word.end()..];
            let lead = lead.find("**").map_or(lead, |end| &lead[..end]);
            !lead.contains('?')
        });
    let word = bold.or_else(|| {
        PLAIN_LEAD
            .captures(entry)
            .filter(|_| !entry.contains('?'))
            .and_then(|found| found.get(1).or_else(|| found.get(2)))
    })?;
    let answered = word.as_str().eq_ignore_ascii_case(ANSWERED.0);
    let follows = if answered {
        Follows::Who
    } else {
        Follows::Entry
    };
    let end = skipped + word.end();
    Some(Written::settled(word.as_str(), end, follows))
}

/// Who gave an answer, when, and what they said; each empty when the words do not say.
#[derive(Default)]
struct Given {
    by: String,
    at: String,
    said: String,
}

/// The marks around the words of an answer.
const AROUND: [char; 8] = [' ', '*', '_', '—', '–', '-', '.', '\t'];

/// The answer `found` in `text`, read.
fn given(text: &str, found: &Written) -> Given {
    let mut after = &text[found.end..];
    if found
        .after_words
        .is_some_and(|at| text[at..].trim_start().starts_with('('))
    {
        after = after.split_once(')').map_or(after, |(inside, _)| inside);
    }
    let (by, rest) = if found.follows == Follows::Who {
        name_in(after)
    } else {
        (String::new(), going_on(after))
    };
    let when = GIVEN_AT.captures(&rest);
    let at = when.as_ref().map_or_default(|when| when[1].to_owned());
    if found.follows == Follows::Entry {
        return Given {
            at,
            ..Given::default()
        };
    }
    let rest = when.map_or(rest.as_str(), |when| &rest[when[0].len()..]);
    // Without a name, what stands before a colon says where or how the answer was given, as a note
    // in brackets after a name does.
    let said = if by.is_empty() {
        rest.split_once(':').map_or(rest, |(_, said)| said)
    } else {
        rest.trim_start()
            .strip_prefix('(')
            .and_then(|note| note.split_once("):"))
            .map_or(rest, |(_, said)| said)
            .trim_start_matches([' ', ',', ';', ':', '·'])
    };
    let said = said.trim_matches(AROUND);
    let said = match found.after_words {
        Some(at) if said.is_empty() => words_before(&text[..at]),
        _ => said.to_owned(),
    };
    Given { by, at, said }
}

/// The last words of `text`, after which the one who said them is named: what follows a question,
/// another clause, or a line that ended.
fn words_before(text: &str) -> String {
    let (above, line) = text.rsplit_once('\n').unwrap_or(("", text));
    let ended = above.trim_end().ends_with(['.', '?', ':']);
    ["? ", SEPARATOR, " — "]
        .iter()
        .filter_map(|mark| line.rfind(mark).map(|at| at + mark.len()))
        .max()
        .or(ended.then_some(0))
        .map_or_default(|at| line[at..].trim_matches(AROUND).to_owned())
}

/// The words from the start of `after` to the end of their paragraph, as one line.
fn going_on(after: &str) -> String {
    let mut lines = after.lines();
    let mut out = lines.next().unwrap_or_default().trim_end().to_owned();
    for line in lines.map(str::trim) {
        let another = line.is_empty()
            || line.starts_with(['·', '-', '#', '|', '>'])
            || line.starts_with("```")
            || is_marker(line)
            || LABEL.is_match(line);
        if another {
            break;
        }
        out.push(' ');
        out.push_str(line);
    }
    out
}

/// The `answered` field read: when the answer was given, as written, and what was said after it.
/// A field with no date at its start gives none and keeps all of its text as the answer.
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

/// All that stands in the last answer under a record's `text`, whichever line ends it was saved
/// with; empty when there is none.
#[must_use]
pub fn last_answer(text: &str) -> String {
    text.replace("\r\n", "\n")
        .rsplit_once(ANSWER_HEADING)
        .map_or_default(|(_, last)| last.trim().to_owned())
}

/// The person's own words in the last answer under a record's `text`; empty when there are none.
#[must_use]
pub fn said_in(text: &str) -> String {
    last_answer(text)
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
    let written = prose_lines.join("\n");
    let prose = JOIN.replace_all(&written, " ");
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
    // An answer is read from the lines as written, and may stand at the end of the entry's
    // `Default:` line as well.
    let markers = parsed.markers.join("\n");
    let found = [written.as_str(), markers.as_str()]
        .into_iter()
        .find_map(|words| Some((written_in(words)?, words)));
    if let Some((found, words)) = found {
        found.status.clone_into(&mut parsed.status);
        parsed.by = given(words, &found).by;
    }
    parsed
}

/// What parts two clauses of an entry as it is written, where a line may break.
static CLAUSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+·\s+").expect("compiles"));
/// A line that is no part of the paragraph above it: a blank one, or one of a list, a quote, a
/// table, a heading or a code block.
static BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:$|[-*+] |[>|]|#+ |[0-9]+[.)] |```)").expect("compiles"));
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

/// How many words of a name may stand on the line after `answered by`.
const WRAPPED_NAME: usize = 2;

/// Who answered, from the text after `answered`, and the words that follow the name: ` by <who>`,
/// up to a mark, a date or the end of the sentence or the line. A name that goes on on the next
/// line ends there before a colon. Empty, with all of the words, when they name nobody.
fn name_in(after: &str) -> (String, String) {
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    pub run: String,
    /// The item as a person reads it, or empty.
    pub item: String,
    pub created: String,
    /// When it was answered; empty for one answered when it was parked.
    pub answered: String,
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
        let answered = Some(&context.answered).filter(|at| !at.is_empty());
        fields.push(("answered", answered.unwrap_or(&context.created)));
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
    let first = body
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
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
    // A word that opens the prose settles an entry only where it opens the entry.
    let suffix = if written_in(&prose).is_some_and(|found| found.follows != Follows::Entry) {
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

    /// Each entry reads as its status and who answered.
    fn reads(entries: &[(&str, &str, &str)]) {
        for (entry, status, by) in entries {
            let read = parse(entry);
            assert_eq!(
                (read.status.as_str(), read.by.as_str()),
                (*status, *by),
                "{entry}"
            );
        }
    }

    #[test]
    fn an_answer_counts_wherever_the_entry_holds_it() {
        reads(&[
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
            ("- Keep the name? — answered by Ada: yes", "approved", "Ada"),
            (
                "- Keep the name? yes, keep it (answered by Ada).",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name?\n  Answered by Ada: yes",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name? · answered by Ada, 2026-01-06: yes",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name? · answered by Ada. It stays.",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name? · Rejected-because it breaks links",
                "rejected",
                "",
            ),
            ("- Keep the name? · resolved: kept", "approved", ""),
            (
                "- Keep the name? · superseded by the new folder",
                "ignored",
                "",
            ),
            ("- [closed] 2026-09-04 — The name stays", "approved", ""),
            ("- Rejected: it breaks links.", "rejected", ""),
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
        ]);
    }

    #[test]
    fn a_word_of_the_question_is_no_answer() {
        reads(&[
            (
                "- Move the `· answered` mark? · it is a fixed-width · fixed-width column",
                "open",
                "",
            ),
            ("- **Accepted formats** · which ones?", "open", ""),
            ("- **Accepted for which folder?**", "open", ""),
            (
                "- Which one? · options a, b · rejected: c · default a",
                "open",
                "",
            ),
            (
                "- Was this\n  answered by the new folder already?",
                "open",
                "",
            ),
            ("- Say who (`answered by Ada`) on the page?", "open", ""),
            ("- Which of these?\n```\n- x · fixed\n```", "open", ""),
        ]);
    }

    #[test]
    fn a_disposition_given_by_its_date_settles_the_entry() {
        for entry in [
            "- Keep the name?\n  · decision 2026-09-07 — keep it",
            "- Keep the name?\n  · 2026-09-07\n  · RESOLVED 2026-09-07 — kept",
            "- Keep the name?\n  Resolved 2026-09-07 — kept",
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
    fn an_entry_gives_the_days_it_was_asked_and_answered() {
        for (entry, asked, answered) in [
            (
                "- 2026-01-05 — Keep it? · answered by Ada, 2026-01-06: yes",
                "2026-01-05",
                "2026-01-06",
            ),
            (
                "- Keep it? · 2026-01-05\n  · answered by Ada on 2026-01-06 14:05: yes",
                "2026-01-05",
                "2026-01-06 14:05",
            ),
            ("- Keep it as it was on 2026-01-05?", "", ""),
            ("- Keep it? · answered by Ada: yes", "", ""),
        ] {
            let read = dates_in(entry);
            assert_eq!(
                (read.0.as_str(), read.1.as_str()),
                (asked, answered),
                "{entry}"
            );
        }
    }

    #[test]
    fn an_answer_given_before_the_name_is_what_was_said() {
        let said = |entry: &str| answered_in(&format!("---\nstatus: open\n---\n{entry}\n"));
        for entry in [
            "# Keep it?\n\nyes, all of it (answered by Ada)",
            "# Keep it?\n\n· answered by Ada (chat): yes, all of it",
            "# Keep it?\n\nAnswered by Ada, 2026-01-06: yes, all of it",
        ] {
            assert_eq!(
                said(entry),
                ("Ada".to_owned(), "yes, all of it".to_owned()),
                "{entry}"
            );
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
