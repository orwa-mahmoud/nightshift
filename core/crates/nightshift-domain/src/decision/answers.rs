//! Whether a decision is answered, by whom and when, from the words its line carries.

use std::sync::LazyLock;

use regex::{Captures, Match, Regex};

use super::titles::{name_in, LABEL};
use super::{is_marker, DATE, SEPARATOR, TIME};
use crate::person::{Actor, COMPUTER};
use crate::record;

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

pub(super) static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^ *(- )?(\*\*)?(Default|Rollback):").expect("compiles"));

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
pub(super) static NAME_END: LazyLock<Regex> = LazyLock::new(|| {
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

pub(super) static DATE_ONLY: LazyLock<Regex> = LazyLock::new(|| {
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
        match status.trim().to_ascii_lowercase().as_str() {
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
pub(super) enum Follows {
    /// Who answered, then the answer.
    Who,
    /// The answer.
    Answer,
    /// The entry itself, which opens with that word.
    Entry,
}

/// The header field that names who answered.
pub(super) const BY: &str = "by";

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
pub(super) struct Written {
    /// Where the word that settles the entry ends.
    pub(super) end: usize,
    pub(super) status: &'static str,
    pub(super) follows: Follows,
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
pub(super) fn written_in(text: &str) -> Option<Written> {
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
pub(super) struct Given {
    pub(super) by: String,
    pub(super) at: String,
    pub(super) said: String,
}

/// The marks around the words of an answer.
const AROUND: [char; 8] = [' ', '*', '_', '—', '–', '-', '.', '\t'];

/// The answer `found` in `text`, read.
pub(super) fn given(text: &str, found: &Written) -> Given {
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
pub(super) fn going_on(after: &str) -> String {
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
    Regex::new(r"^(?:\[(?:[^\]\\]|\\.)+\]\([^)]*\)|Put off into the draft \[.*|Put into the draft \[.*|The default stays in force: .*|The default was rejected\.|The default was rejected: .*|What the shift did stays in force\.|Nothing changes now\.|This answer came after the default was applied: a follow-up\.)$")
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
