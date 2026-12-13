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
    Run,
    Item,
    Receipt,
    Evidence,
    Decision,
    Plan,
    Session,
    Council,
}

impl Kind {
    /// Every kind, in the contract's order.
    pub const ALL: [Self; 9] = [
        Self::Project,
        Self::Run,
        Self::Item,
        Self::Receipt,
        Self::Evidence,
        Self::Decision,
        Self::Plan,
        Self::Session,
        Self::Council,
    ];

    /// The contract's key for the kind.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Run => "run",
            Self::Item => "item",
            Self::Receipt => "receipt",
            Self::Evidence => "evidence",
            Self::Decision => "decision",
            Self::Plan => "plan",
            Self::Session => "session",
            Self::Council => "council",
        }
    }

    /// The words a person names the kind by.
    fn words(self) -> &'static [&'static str] {
        match self {
            Self::Project => &["project", "projects"],
            Self::Run => &["run", "runs", "shift", "shifts"],
            Self::Item => &["item", "items", "task", "tasks"],
            Self::Receipt => &["receipt", "receipts"],
            Self::Evidence => &[
                "evidence",
                "screenshot",
                "screenshots",
                "finding",
                "findings",
            ],
            Self::Decision => &["decision", "decisions", "question", "questions"],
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
const FILLER: [&str; 34] = [
    "a", "an", "the", "me", "my", "our", "show", "find", "open", "go", "take", "see", "view",
    "where", "what", "which", "is", "was", "were", "are", "of", "on", "in", "at", "to", "for",
    "from", "with", "and", "or", "that", "please", "us", "can",
];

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
    for raw in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '?' | '!' | ';' | '"')) {
        let lower = raw.to_lowercase();
        let word = lower
            .trim_end_matches("'s")
            .trim_end_matches("\u{2019}s")
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '-');
        if word.is_empty() || FILLER.contains(&word) {
            continue;
        }
        if let Some(day) = day_of(word, today) {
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
    /// The words of its own records and of the records it sits in.
    pub words: Vec<String>,
    /// How it turned out, and when; a run has one for itself and one for each of its items.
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

fn scored<T>(q: &Query, c: Candidate<T>) -> Option<Found<T>> {
    let mut score = 0;
    let mut matched = Vec::new();
    for w in &q.text {
        if let Some(s) = c.words.iter().filter_map(|cw| names(w, cw)).max() {
            score += s;
            matched.push(w.clone());
        }
    }
    if !q.text.is_empty() && matched.is_empty() {
        return None;
    }
    let mut best = (0, Vec::new());
    for f in &c.facets {
        let (s, words) = facet_score(q, f);
        if s > best.0 {
            best = (s, words);
        }
    }
    score += best.0;
    matched.extend(best.1);
    for (word, k) in &q.kinds {
        if *k == c.kind {
            score += 2;
            matched.push(word.clone());
        }
    }
    (score > 0).then_some(Found {
        place: c.place,
        matched,
        score,
    })
}

/// How well one facet answers the request's outcomes and days, and the words it matched.
fn facet_score(q: &Query, f: &Facet) -> (u32, Vec<String>) {
    let mut s = 0;
    let mut words = Vec::new();
    for (word, o) in &q.outcomes {
        if f.outcomes.contains(o) {
            s += 4;
            words.push(word.clone());
        }
    }
    for (word, day) in &q.days {
        if f.day.as_ref() == Some(day) {
            s += 4;
            words.push(word.clone());
        }
    }
    (s, words)
}

/// Every candidate the request `q` matches, best first: the most words matched, then the kind in
/// the contract's order, then the newest.
#[must_use]
pub fn rank<T>(q: &Query, candidates: Vec<Candidate<T>>) -> Vec<Found<T>> {
    if q.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(Kind, Option<i64>, Found<T>)> = candidates
        .into_iter()
        .filter_map(|c| {
            let (kind, at) = (c.kind, c.at);
            scored(q, c).map(|f| (kind, at, f))
        })
        .collect();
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
            words: words(text),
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
        assert_eq!(q.kinds, [("run".to_owned(), Kind::Run)]);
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
    fn what_matches_more_of_the_request_comes_first_and_nothing_else_comes_at_all() {
        let q = parse("yesterday's failed inspection", "2026-12-13");
        let found = rank(
            &q,
            vec![
                candidate(
                    Kind::Run,
                    "Weekly inspection",
                    vec![failed_on("2026-12-09")],
                    "weekly",
                ),
                candidate(
                    Kind::Run,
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
                    Kind::Run,
                    "Tidy the logs",
                    vec![failed_on("2026-12-12")],
                    "tidy",
                ),
            ],
        );
        let order: Vec<&str> = found.iter().map(|f| f.place).collect();
        assert_eq!(order, ["nightly", "item", "weekly"]);
        assert_eq!(found[0].matched, ["inspection", "failed", "yesterday"]);
        let nothing = rank(
            &parse("the a of", "2026-12-13"),
            vec![candidate(Kind::Run, "a", vec![], "x")],
        );
        assert_eq!(nothing.len(), 0);
    }
}
