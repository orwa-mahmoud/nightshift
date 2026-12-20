//! Finding what a request in the person's words means: its words sorted into what it names, how
//! it turned out, when and what kind of place, then every candidate place scored against them,
//! best first. A place matches only through the words of its own records; nothing is capped.

use std::sync::LazyLock;

use regex::Regex;

use crate::calendar::{civil_from_days, days_from_civil, weekday};

/// The kinds of place a request can mean, in the order equally good matches are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Project,
    Shift,
    Item,
    Receipt,
    Evidence,
    Decision,
    Finding,
    Draft,
    Plan,
    Session,
    Council,
}

impl Kind {
    /// Every kind, in the contract's order.
    pub const ALL: [Self; 11] = [
        Self::Project,
        Self::Shift,
        Self::Item,
        Self::Receipt,
        Self::Evidence,
        Self::Decision,
        Self::Finding,
        Self::Draft,
        Self::Plan,
        Self::Session,
        Self::Council,
    ];

    /// The contract's key for the kind.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Shift => "shift",
            Self::Item => "item",
            Self::Receipt => "receipt",
            Self::Evidence => "evidence",
            Self::Decision => "decision",
            Self::Finding => "finding",
            Self::Draft => "draft",
            Self::Plan => "plan",
            Self::Session => "session",
            Self::Council => "council",
        }
    }

    /// The words a person names the kind by.
    fn words(self) -> &'static [&'static str] {
        match self {
            Self::Project => &["project", "projects"],
            Self::Shift => &["run", "runs", "shift", "shifts"],
            Self::Item => &["item", "items", "task", "tasks"],
            Self::Receipt => &["receipt", "receipts"],
            Self::Evidence => &["evidence", "screenshot", "screenshots"],
            Self::Decision => &["decision", "decisions", "question", "questions"],
            Self::Finding => &["finding", "findings", "snag", "snags"],
            Self::Draft => &["draft", "drafts", "idea", "ideas"],
            Self::Plan => &["plan", "plans"],
            Self::Session => &[
                "session",
                "sessions",
                "conversation",
                "conversations",
                "chat",
                "chats",
            ],
            Self::Council => &["council", "councils"],
        }
    }
}

/// How something turned out, as the records say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Failed,
    Stopped,
    Done,
    Waiting,
    Running,
}

impl Outcome {
    const ALL: [Self; 5] = [
        Self::Failed,
        Self::Stopped,
        Self::Done,
        Self::Waiting,
        Self::Running,
    ];

    /// The words a person says it with.
    fn words(self) -> &'static [&'static str] {
        match self {
            Self::Failed => &[
                "failed", "failing", "fail", "fails", "failure", "failures", "broken",
            ],
            Self::Stopped => &["stopped", "halted", "cancelled", "canceled"],
            Self::Done => &[
                "done",
                "finished",
                "ticked",
                "passed",
                "complete",
                "completed",
                "succeeded",
            ],
            Self::Waiting => &["pending", "waiting", "unanswered", "unfinished"],
            Self::Running => &["running", "armed", "live", "active"],
        }
    }
}

/// Words that ask rather than name.
const FILLER: [&str; 54] = [
    "a", "an", "the", "me", "my", "our", "show", "find", "go", "take", "see", "view", "where",
    "what", "which", "is", "was", "were", "are", "of", "on", "in", "at", "to", "for", "from",
    "with", "and", "or", "that", "please", "us", "can", "about", "all", "any", "every", "tell",
    "give", "list", "there", "here", "now", "it", "i", "you", "we", "do", "does", "did", "have",
    "has", "how", "link",
];

/// A word that asks to open something before one of these, and says it still waits elsewhere.
const OPEN: &str = "open";
const OPENED: [&str; 7] = ["the", "my", "a", "an", "it", "that", "this"];

/// The weekdays, Monday first, each with its short name.
const WEEKDAYS: [(&str, &str); 7] = [
    ("monday", "mon"),
    ("tuesday", "tue"),
    ("wednesday", "wed"),
    ("thursday", "thu"),
    ("friday", "fri"),
    ("saturday", "sat"),
    ("sunday", "sun"),
];

static ISO_DAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]{4})-([0-9]{2})-([0-9]{2})$").expect("compiles"));

/// A request's words, sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// Words that must name the place.
    pub text: Vec<String>,
    pub outcomes: Vec<(String, Outcome)>,
    /// Local dates, `YYYY-MM-DD`, each with the word that named it.
    pub days: Vec<(String, String)>,
    pub kinds: Vec<(String, Kind)>,
}

impl Query {
    fn is_empty(&self) -> bool {
        self.text.is_empty()
            && self.outcomes.is_empty()
            && self.days.is_empty()
            && self.kinds.is_empty()
    }
}

fn date_text(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The day count of a `YYYY-MM-DD` date on the calendar.
fn day_count(date: &str) -> Option<i64> {
    let parts = ISO_DAY.captures(date)?;
    let number = |i: usize| parts[i].parse::<i64>().ok();
    let (year, month, day) = (number(1)?, number(2)?, number(3)?);
    ((1..=12).contains(&month) && (1..=crate::calendar::month_days(year, month)).contains(&day))
        .then(|| days_from_civil(year, month, day))
}

/// The local date a word names, read against `today`: today, yesterday, the latest such weekday
/// up to today, or a date written out.
fn day_of(word: &str, today: i64) -> Option<String> {
    match word {
        "today" | "tonight" => return Some(date_text(today)),
        "yesterday" => return Some(date_text(today - 1)),
        _ => {}
    }
    if let Some(n) = WEEKDAYS
        .iter()
        .position(|(long, short)| word == *long || word == *short)
    {
        let back = (weekday(today) - i64::try_from(n).unwrap_or(0)).rem_euclid(7);
        return Some(date_text(today - back));
    }
    day_count(word).map(date_text)
}

/// The request `text` as words, sorted into what they name, its dates read against the local
/// date `today`, `YYYY-MM-DD`.
#[must_use]
pub fn parse(text: &str, today: &str) -> Query {
    let today = day_count(today).unwrap_or(0);
    let mut q = Query::default();
    let lower = text.to_lowercase();
    let mut asked = lower
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '?' | '!' | ';' | '"'))
        .filter(|raw| !raw.is_empty())
        .peekable();
    while let Some(raw) = asked.next() {
        let word = raw
            .trim_end_matches("'s")
            .trim_end_matches("\u{2019}s")
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '-');
        if word.is_empty() || FILLER.contains(&word) {
            continue;
        }
        if word == OPEN {
            if !asked.peek().is_some_and(|next| OPENED.contains(next)) {
                q.outcomes.push((word.to_owned(), Outcome::Waiting));
            }
        } else if let Some(day) = day_of(word, today) {
            q.days.push((word.to_owned(), day));
        } else if let Some(o) = Outcome::ALL.into_iter().find(|o| o.words().contains(&word)) {
            q.outcomes.push((word.to_owned(), o));
        } else if let Some(k) = Kind::ALL.into_iter().find(|k| k.words().contains(&word)) {
            q.kinds.push((word.to_owned(), k));
        } else {
            q.text.push(word.to_owned());
        }
    }
    q
}

/// The words a record's text is searched by: lowercase, split at anything not a letter or a digit.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// When a receipt's work ended, UNIX seconds: the end of the span its time table writes,
/// `| span | 2026-12-01 22:00 (UTC+04:00) → 2026-12-01 22:30 (UTC+04:00) |`.
#[must_use]
pub fn receipt_end(markdown: &str) -> Option<i64> {
    markdown.lines().find_map(|line| {
        let span = line
            .trim_end()
            .strip_prefix("| span | ")?
            .strip_suffix(" |")?;
        let (_, end) = span.split_once(" \u{2192} ")?;
        crate::scheduled::parse_stamp(end.trim())
    })
}

/// One way a place turned out at one time: an item's outcome on the day it happened, say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facet {
    pub outcomes: Vec<Outcome>,
    /// The local date it happened, `YYYY-MM-DD`.
    pub day: Option<String>,
}

/// A place a request may mean, with what it is searched by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate<T> {
    pub kind: Kind,
    /// The words of its own name, which weigh more than those around it.
    pub title: Vec<String>,
    /// The words of its own records and of the records it sits in.
    pub words: Vec<String>,
    /// How it turned out, and when; a shift has one for itself and one for each of its items.
    pub facets: Vec<Facet>,
    /// When it happened, UNIX seconds; newer comes first among equal matches.
    pub at: Option<i64>,
    pub place: T,
}

/// A candidate that matched, with the words of the request it matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found<T> {
    pub place: T,
    pub matched: Vec<String>,
    /// How many of the request's naming words name it.
    named: usize,
    score: u32,
}

/// Whether a request's word names a record's word: the same word, or one that starts the other
/// when both are long enough to tell apart.
fn names(query: &str, word: &str) -> Option<u32> {
    const STEM: usize = 4;
    if query == word {
        Some(3)
    } else if query.len() >= STEM
        && word.len() >= STEM
        && (word.starts_with(query) || query.starts_with(word))
    {
        Some(2)
    } else {
        None
    }
}

/// How much more a word of the place's own name counts than one around it.
const TITLE_WEIGHT: u32 = 3;

/// How well the request's word names the candidate; `None` when it does not.
fn word_score<T>(w: &str, c: &Candidate<T>) -> Option<u32> {
    let best = |words: &[String]| words.iter().filter_map(|cw| names(w, cw)).max();
    best(&c.title).map(|s| s * TITLE_WEIGHT).max(best(&c.words))
}

/// What the candidate matches of the request. One that turned out otherwise, or on another day,
/// than the request says is no match, and neither is one that none of its words name.
fn scored<T>(q: &Query, c: Candidate<T>) -> Option<Found<T>> {
    let mut score = 0;
    let mut matched = Vec::new();
    for w in &q.text {
        if let Some(s) = word_score(w, &c) {
            score += s;
            matched.push(w.clone());
        }
    }
    if !q.text.is_empty() && matched.is_empty() {
        return None;
    }
    let named = matched.len();
    if !(q.outcomes.is_empty() && q.days.is_empty()) {
        if !c.facets.iter().any(|f| facet_answers(q, f)) {
            return None;
        }
        matched.extend(q.outcomes.iter().map(|(word, _)| word.clone()));
        matched.extend(q.days.iter().map(|(word, _)| word.clone()));
    }
    for (word, k) in &q.kinds {
        if *k == c.kind {
            matched.push(word.clone());
        }
    }
    (!matched.is_empty()).then_some(Found {
        place: c.place,
        matched,
        named,
        score,
    })
}

/// Whether one facet is how and when the request says: one of its outcomes, on one of its days.
fn facet_answers(q: &Query, f: &Facet) -> bool {
    (q.outcomes.is_empty() || q.outcomes.iter().any(|(_, o)| f.outcomes.contains(o)))
        && (q.days.is_empty() || q.days.iter().any(|(_, day)| f.day.as_ref() == Some(day)))
}

/// Every candidate the request `q` means, best first: those most of its words name, the place's
/// own name before the records around it, then the kind in the contract's order, then the newest.
/// A kind the request names is the only kind it finds, when that finds anything.
#[must_use]
pub fn rank<T>(q: &Query, candidates: Vec<Candidate<T>>) -> Vec<Found<T>> {
    if q.is_empty() {
        return Vec::new();
    }
    let asked = |kind: Kind| q.kinds.iter().any(|(_, k)| *k == kind);
    let mut out: Vec<(Kind, Option<i64>, Found<T>)> = candidates
        .into_iter()
        .filter_map(|c| {
            let (kind, at) = (c.kind, c.at);
            scored(q, c).map(|f| (kind, at, f))
        })
        .collect();
    if out.iter().any(|(kind, _, _)| asked(*kind)) {
        out.retain(|(kind, _, _)| asked(*kind));
    }
    // A place every word names leaves out those only some of them do.
    let most = out.iter().map(|(_, _, f)| f.named).max().unwrap_or(0);
    out.retain(|(_, _, f)| f.named == most);
    out.sort_by(|a, b| {
        b.2.score
            .cmp(&a.2.score)
            .then(a.0.cmp(&b.0))
            .then(b.1.cmp(&a.1))
    });
    out.into_iter().map(|(_, _, f)| f).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(
        kind: Kind,
        text: &str,
        facets: Vec<Facet>,
        name: &'static str,
    ) -> Candidate<&'static str> {
        Candidate {
            kind,
            title: words(text),
            words: Vec::new(),
            facets,
            at: None,
            place: name,
        }
    }

    fn failed_on(day: &str) -> Facet {
        Facet {
            outcomes: vec![Outcome::Failed],
            day: Some(day.to_owned()),
        }
    }

    #[test]
    fn a_request_is_sorted_into_names_outcomes_dates_and_kinds() {
        let q = parse("Show me yesterday's failed inspection run", "2026-12-13");
        assert_eq!(q.text, ["inspection"]);
        assert_eq!(q.outcomes, [("failed".to_owned(), Outcome::Failed)]);
        assert_eq!(q.days, [("yesterday".to_owned(), "2026-12-12".to_owned())]);
        assert_eq!(q.kinds, [("run".to_owned(), Kind::Shift)]);
        // 2026-12-13 is a Sunday.
        assert_eq!(parse("friday", "2026-12-13").days[0].1, "2026-12-11");
        assert_eq!(parse("sunday", "2026-12-13").days[0].1, "2026-12-13");
        assert_eq!(parse("2026-11-18", "2026-12-13").days[0].1, "2026-11-18");
        assert_eq!(parse("2026-02-30", "2026-12-13").days.len(), 0);
    }

    #[test]
    fn a_receipt_ends_where_its_span_does() {
        let receipt = "| Time | |\n| --- | --- |\n| span | 2026-12-01 22:00 (UTC+04:00) \u{2192} 2026-12-01 22:30 (UTC+04:00) |\n";
        assert_eq!(
            receipt_end(receipt),
            crate::scheduled::parse_stamp("2026-12-01 22:30 (UTC+04:00)")
        );
        assert_eq!(receipt_end("# 1. A receipt without its times\n"), None);
    }

    #[test]
    fn only_what_turned_out_as_the_request_says_on_its_day_is_found() {
        let q = parse("yesterday's failed inspection", "2026-12-13");
        let found = rank(
            &q,
            vec![
                candidate(
                    Kind::Shift,
                    "Weekly inspection",
                    vec![failed_on("2026-12-09")],
                    "weekly",
                ),
                candidate(
                    Kind::Shift,
                    "Nightly inspection",
                    vec![Facet::default(), failed_on("2026-12-12")],
                    "nightly",
                ),
                candidate(
                    Kind::Item,
                    "Nightly inspection Check the pumps",
                    vec![failed_on("2026-12-12")],
                    "item",
                ),
                candidate(
                    Kind::Shift,
                    "Tidy the logs",
                    vec![failed_on("2026-12-12")],
                    "tidy",
                ),
            ],
        );
        let order: Vec<&str> = found.iter().map(|f| f.place).collect();
        assert_eq!(order, ["nightly", "item"]);
        assert_eq!(found[0].matched, ["inspection", "failed", "yesterday"]);
        let nothing = rank(
            &parse("the a of", "2026-12-13"),
            vec![candidate(Kind::Shift, "a", vec![], "x")],
        );
        assert_eq!(nothing.len(), 0);
    }

    #[test]
    fn a_places_own_name_comes_before_the_records_around_it_and_every_word_counts() {
        let around = |name: &'static str| Candidate {
            kind: Kind::Receipt,
            title: words(name),
            words: words("Catalogs in the main menu"),
            facets: vec![],
            at: None,
            place: name,
        };
        let all = || {
            vec![
                around("Seven hours of bugs"),
                around("Catalogs as a place"),
                candidate(Kind::Shift, "Catalogs", vec![], "a run"),
            ]
        };
        let order = |request: &str| -> Vec<&str> {
            rank(&parse(request, "2026-12-13"), all())
                .iter()
                .map(|f| f.place)
                .collect()
        };
        // The kind it names is the only kind it finds, and "about" names nothing.
        assert_eq!(
            order("the receipt about catalogs"),
            ["Catalogs as a place", "Seven hours of bugs"]
        );
        assert_eq!(order("catalogs bugs"), ["Seven hours of bugs"]);
    }

    #[test]
    fn open_asks_for_what_waits_unless_it_is_the_request_itself() {
        assert_eq!(
            parse("all open decisions", "2026-12-13").outcomes,
            [("open".to_owned(), Outcome::Waiting)]
        );
        assert_eq!(parse("open the catalogs run", "2026-12-13").outcomes, []);
    }
}
