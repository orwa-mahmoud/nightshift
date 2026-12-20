//! What a host says is left of the subscription an agent draws on: one timestamped observation
//! per change, read from the host's own records. A host that gives no figure leaves it unknown;
//! nothing is inferred from the time worked or from the tokens a shift spent.
//!
//! An allowance belongs to an account, so agents signed in to one account share it. The account
//! is a digest of the ids the host keeps for it, never a name, an email or a credential.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use crate::events::{Event, Kind};
use crate::retention::sha256_hex;
use crate::usage_scan::epoch_of;

/// The stretch of time a limit is counted over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Window {
    FiveHour,
    Weekly,
    Monthly,
    /// Another length, in minutes.
    Minutes(u64),
    /// The host names no length.
    Unspecified,
}

const FIVE_HOURS: u64 = 300;
const WEEK: u64 = 10_080;

impl Window {
    #[must_use]
    pub fn of_minutes(minutes: u64) -> Self {
        match minutes {
            FIVE_HOURS => Self::FiveHour,
            WEEK => Self::Weekly,
            other => Self::Minutes(other),
        }
    }

    #[must_use]
    pub fn word(self) -> String {
        match self {
            Self::FiveHour => "five-hour".to_owned(),
            Self::Weekly => "weekly".to_owned(),
            Self::Monthly => "monthly".to_owned(),
            Self::Minutes(n) => format!("{n}-minutes"),
            Self::Unspecified => "unspecified".to_owned(),
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        [
            Self::FiveHour,
            Self::Weekly,
            Self::Monthly,
            Self::Unspecified,
        ]
        .into_iter()
        .find(|w| w.word() == word)
        .or_else(|| {
            word.strip_suffix("-minutes")?
                .parse()
                .ok()
                .map(Self::Minutes)
        })
    }
}

/// Whether the host serves requests from a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Available,
    Limited,
    Unknown,
}

impl Availability {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Limited => "limited",
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        [Self::Available, Self::Limited, Self::Unknown]
            .into_iter()
            .find(|a| a.word() == word)
    }
}

/// Where an observation came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The host's own record of the conversation: a transcript or a rollout.
    Record,
    /// What a headless worker printed.
    WorkerOutput,
    /// A tool call: the agent works, and the host says nothing of what is left.
    ToolCall,
}

impl Origin {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Record => "record",
            Self::WorkerOutput => "worker-output",
            Self::ToolCall => "tool-call",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        [Self::Record, Self::WorkerOutput, Self::ToolCall]
            .into_iter()
            .find(|o| o.word() == word)
    }
}

/// One window of one limit, as the host gave it at a moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// UNIX seconds of the host's own statement.
    pub at: i64,
    /// Which of the account's independent limits this is, such as one model's own; empty for the
    /// account's general limit.
    pub limit: String,
    pub window: Window,
    /// The percentage left, only where the host reports one.
    pub remaining: Option<f64>,
    /// UNIX seconds at which the window resets, when the host says.
    pub resets_at: Option<i64>,
    pub availability: Availability,
}

/// How far two statements of one reset may differ: hosts round it anew in each answer.
const RESET_DRIFT: i64 = 120;
const FULL: f64 = 100.0;

impl Reading {
    /// The general limit refused at `at`, with nothing else known.
    #[must_use]
    pub fn refused(at: i64, window: Window, resets_at: Option<i64>) -> Self {
        Self {
            at,
            limit: String::new(),
            window,
            remaining: None,
            resets_at,
            availability: Availability::Limited,
        }
    }

    fn same_window(&self, other: &Self) -> bool {
        self.limit == other.limit && self.window == other.window
    }

    /// Whether `later` says nothing this reading did not. An untouched window has not started, so
    /// its reset moves with the clock until the first use.
    fn repeated_by(&self, later: &Self) -> bool {
        let untouched = |r: &Self| r.remaining.is_some_and(|left| left >= FULL);
        let reset = match (self.resets_at, later.resets_at) {
            (Some(a), Some(b)) => {
                (a - b).abs() <= RESET_DRIFT
                    || (untouched(self) && untouched(later) && a > later.at)
            }
            (a, b) => a == b,
        };
        reset && self.availability == later.availability && self.remaining == later.remaining
    }

    fn reset_passed(&self, now: i64) -> bool {
        self.resets_at.is_some_and(|at| at <= now)
    }

    /// What this reading still says at `now`: once its window has reset, nothing.
    fn at_moment(&self, now: i64) -> Self {
        if !self.reset_passed(now) {
            return self.clone();
        }
        Self {
            remaining: None,
            resets_at: None,
            availability: Availability::Unknown,
            ..self.clone()
        }
    }
}

/// The allowance an agent draws on: its account's, or its own where the account is not known, so
/// two unknown accounts are never taken for one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Source {
    pub host: String,
    /// The digest [`account_digest`] gives; `None` when the host does not say who is signed in.
    pub account: Option<String>,
    /// The agent's session; set only while the account is not known.
    pub session: Option<String>,
}

impl Source {
    #[must_use]
    pub fn new(host: &str, account: Option<&str>, session: &str) -> Self {
        Self {
            host: host.to_owned(),
            account: account.map(str::to_owned),
            session: account.is_none().then(|| session.to_owned()),
        }
    }
}

/// An agent seen drawing on an allowance, with a reading when the host gave one.
#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub at: i64,
    pub source: Source,
    /// The session of the agent whose host made the statement.
    pub worker: String,
    pub origin: Origin,
    /// `None` where the host says nothing of what is left.
    pub reading: Option<Reading>,
}

impl Observation {
    /// The observation as an event of the shift. Its id comes from what it says, so one recorded
    /// twice is read once.
    #[must_use]
    pub fn event(&self) -> Event {
        let mut data = Map::new();
        data.insert("host".into(), self.source.host.clone().into());
        if let Some(account) = &self.source.account {
            data.insert("account".into(), account.clone().into());
        }
        data.insert("origin".into(), self.origin.word().into());
        let availability = self
            .reading
            .as_ref()
            .map_or(Availability::Unknown, |r| r.availability);
        data.insert("availability".into(), availability.word().into());
        if let Some(r) = &self.reading {
            data.insert("window".into(), r.window.word().into());
            if !r.limit.is_empty() {
                data.insert("limit".into(), r.limit.clone().into());
            }
            if let Some(left) = r.remaining {
                data.insert("remainingPercent".into(), left.into());
            }
            if let Some(at) = r.resets_at {
                data.insert("resetsAt".into(), at.into());
            }
        }
        let event = Event {
            id: String::new(),
            at: self.at,
            kind: Kind::Allowance,
            worker: self.worker.clone(),
            item: String::new(),
            reason: String::new(),
            data,
        };
        Event {
            id: sha256_hex(event.line().as_bytes())[..ID_DIGITS].to_owned(),
            ..event
        }
    }

    /// The observation `event` records; `None` for any other event.
    #[must_use]
    pub fn of(event: &Event) -> Option<Self> {
        if event.kind != Kind::Allowance {
            return None;
        }
        let text = |key: &str| event.data.get(key).and_then(Value::as_str);
        let reading = match text("window") {
            None => None,
            Some(window) => Some(Reading {
                at: event.at,
                limit: text("limit").unwrap_or_default().to_owned(),
                window: Window::parse(window)?,
                remaining: event.data.get("remainingPercent").and_then(Value::as_f64),
                resets_at: event.data.get("resetsAt").and_then(Value::as_i64),
                availability: Availability::parse(text("availability")?)?,
            }),
        };
        Some(Self {
            at: event.at,
            source: Source::new(text("host")?, text("account"), &event.worker),
            worker: event.worker.clone(),
            origin: Origin::parse(text("origin")?)?,
            reading,
        })
    }
}

const ID_DIGITS: usize = 32;
const ACCOUNT_DIGITS: usize = 16;

/// The reference kept for the account `ids` names on `host`: the same for everyone signed in to
/// it, on any computer. `None` when no id is known.
///
/// The ids must be the random ones a host gives an account. A name or an email could be guessed
/// back from its digest.
#[must_use]
pub fn account_digest(host: &str, ids: &[&str]) -> Option<String> {
    if ids.iter().all(|id| id.is_empty()) {
        return None;
    }
    let named = format!("allowance\0{host}\0{}", ids.join("\0"));
    Some(sha256_hex(named.as_bytes())[..ACCOUNT_DIGITS].to_owned())
}

/// The last reading `history` holds of each window of `source`, in the order of their limits and
/// windows.
#[must_use]
pub fn last_readings(history: &[Observation], source: &Source) -> Vec<Reading> {
    let mut last: Vec<Reading> = Vec::new();
    for r in history
        .iter()
        .filter(|o| o.source == *source)
        .filter_map(|o| o.reading.as_ref())
    {
        match last.iter_mut().find(|l| l.same_window(r)) {
            Some(held) if held.at <= r.at => *held = r.clone(),
            Some(_) => {}
            None => last.push(r.clone()),
        }
    }
    last.sort_by(|a, b| (&a.limit, a.window).cmp(&(&b.limit, b.window)));
    last
}

/// The allowance `worker` was last seen drawing on at `host`, when its account is known. What is read
/// with no session named is the agent's whose `history` this is, whichever session it had then.
#[must_use]
pub fn settled(history: &[Observation], host: &str, worker: &str) -> Option<Source> {
    let its = |o: &&Observation| o.worker == worker || (worker.is_empty() && o.source.host == host);
    history
        .iter()
        .filter(its)
        .rfind(|o| o.source.account.is_some())
        .map(|o| o.source.clone())
}

/// The agent whose host is being read, and where the statements come from.
#[derive(Debug, Clone)]
pub struct Seen<'a> {
    pub source: Source,
    pub worker: &'a str,
    pub origin: Origin,
    pub now: i64,
    /// Whether the agent is at work at `now`.
    pub working: bool,
}

/// What `readings`, oldest first, add to `history`: each change, and the allowance the agent
/// draws on when that is new. A statement older than the record, or already recorded for this
/// agent under an earlier account, adds nothing.
#[must_use]
pub fn changes(history: &[Observation], seen: &Seen<'_>, readings: &[Reading]) -> Vec<Observation> {
    let mut held = last_readings(history, &seen.source);
    let known = held.clone();
    let mut out: Vec<Observation> = Vec::new();
    for (i, r) in readings.iter().enumerate() {
        let recorded = history.iter().any(|o| {
            o.worker == seen.worker
                && o.reading
                    .as_ref()
                    .is_some_and(|h| h.same_window(r) && h.at >= r.at)
        });
        // Of what the host said before the first record, only the current word counts.
        let superseded = !known.iter().any(|k| k.same_window(r))
            && (r.reset_passed(seen.now) || readings[i + 1..].iter().any(|n| n.same_window(r)));
        if recorded || superseded {
            continue;
        }
        match held.iter_mut().find(|h| h.same_window(r)) {
            Some(h) if h.at >= r.at || h.repeated_by(r) => continue,
            Some(h) => *h = r.clone(),
            None => held.push(r.clone()),
        }
        out.push(observation(seen, r.at, seen.origin, Some(r.clone())));
    }
    if seen.working && out.is_empty() {
        out.extend(lifted(&held, history, seen));
    }
    let drew = out
        .last()
        .or_else(|| history.iter().rfind(|o| o.worker == seen.worker));
    if seen.working && drew.is_none_or(|o| o.source != seen.source) {
        out.extend(named(history, seen));
        out.push(observation(seen, seen.now, Origin::ToolCall, None));
    }
    out
}

/// What this agent's host said before its account was known, as said of the account it turned out
/// to be.
fn named(history: &[Observation], seen: &Seen<'_>) -> Vec<Observation> {
    if seen.source.account.is_none() {
        return Vec::new();
    }
    let unknown = Source::new(&seen.source.host, None, seen.worker);
    let held = last_readings(history, &seen.source);
    last_readings(history, &unknown)
        .into_iter()
        .filter(|r| !held.iter().any(|h| h.same_window(r) && h.at >= r.at))
        .map(|r| observation(seen, r.at, seen.origin, Some(r)))
        .collect()
}

fn observation(seen: &Seen<'_>, at: i64, origin: Origin, reading: Option<Reading>) -> Observation {
    Observation {
        at,
        source: seen.source.clone(),
        worker: seen.worker.to_owned(),
        origin,
        reading,
    }
}

/// The agent's own refusals that named no reset and no longer hold, since it works again. What is
/// left of them is not known.
fn lifted(held: &[Reading], history: &[Observation], seen: &Seen<'_>) -> Vec<Observation> {
    held.iter()
        .filter(|h| h.availability == Availability::Limited && h.resets_at.is_none())
        .filter(|h| h.at < seen.now)
        .filter(|h| {
            history
                .iter()
                .any(|o| o.worker == seen.worker && o.reading.as_ref() == Some(*h))
        })
        .map(|h| {
            let reading = Reading {
                at: seen.now,
                availability: Availability::Unknown,
                ..h.clone()
            };
            observation(seen, seen.now, Origin::ToolCall, Some(reading))
        })
        .collect()
}

/// One allowance as it stands at a moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    pub source: Source,
    /// The sessions drawing on it, each counted only at the allowance it drew on last.
    pub workers: Vec<String>,
    /// Each window's last reading; empty when the host never said. One whose reset has passed is
    /// unknown until the host speaks again.
    pub readings: Vec<Reading>,
}

/// Every allowance `observations` show at `now`, from what had been said by then.
#[must_use]
pub fn standing(observations: &[Observation], now: i64) -> Vec<Standing> {
    let mut past: Vec<Observation> = observations
        .iter()
        .filter(|o| o.at <= now)
        .cloned()
        .collect();
    past.sort_by_key(|o| o.at);
    let mut draws: BTreeMap<&str, &Source> = BTreeMap::new();
    let mut sources: BTreeMap<&Source, Vec<String>> = BTreeMap::new();
    for o in &past {
        draws.insert(&o.worker, &o.source);
        sources.entry(&o.source).or_default();
    }
    for (worker, source) in draws {
        sources.entry(source).or_default().push(worker.to_owned());
    }
    sources
        .into_iter()
        // An agent whose account became known left nothing of its own behind.
        .filter(|(source, workers)| source.account.is_some() || !workers.is_empty())
        .map(|(source, workers)| Standing {
            source: source.clone(),
            workers,
            readings: current(&last_readings(&past, source), now),
        })
        .collect()
}

/// The readings that still hold at `now`. A refusal that named no window gives way to a newer
/// word that the account is served.
fn current(last: &[Reading], now: i64) -> Vec<Reading> {
    last.iter()
        .filter(|r| {
            r.window != Window::Unspecified
                || !last
                    .iter()
                    .any(|n| n.at > r.at && n.availability == Availability::Available)
        })
        .map(|r| r.at_moment(now))
        .collect()
}

fn text<'v>(v: &'v Value, pointer: &str) -> &'v str {
    v.pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// The UTC moment a transcript line is stamped with.
fn stamped(v: &Value) -> Option<i64> {
    let stamp = text(v, "/timestamp");
    epoch_of(stamp.get(..19).filter(|_| stamp.ends_with('Z'))?)
}

/// Claude Code's word for a limit, as the limit and its window: `seven_day_opus` is the weekly
/// window of one model.
fn claude_limit(kind: &str) -> (String, Window) {
    let scope = |rest: &str| rest.trim_start_matches('_').to_owned();
    if let Some(rest) = kind.strip_prefix("five_hour") {
        (scope(rest), Window::FiveHour)
    } else if let Some(rest) = kind.strip_prefix("seven_day") {
        (scope(rest), Window::Weekly)
    } else {
        (kind.to_owned(), Window::Unspecified)
    }
}

/// What the lines of a Claude Code transcript say of its limits. It records only refusals, each
/// with its window and reset; `limited` holds the refusals already on record. A reply given after
/// a refused window's reset shows the window serves again. One given before it shows nothing: the
/// conversation may have moved to another account or to paid extra usage.
#[must_use]
pub fn claude<'a>(lines: impl Iterator<Item = &'a str>, limited: &[Reading]) -> Vec<Reading> {
    let mut refused: Vec<Reading> = limited.to_vec();
    let mut out = Vec::new();
    for line in lines.filter(|l| l.contains("\"type\":\"assistant\"")) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(at) = stamped(&v).filter(|_| text(&v, "/type") == "assistant") else {
            continue;
        };
        if v.get("isApiErrorMessage") == Some(&Value::Bool(true)) {
            if let Some(reading) = claude_refusal(&v, at) {
                refused.retain(|r| !r.same_window(&reading));
                refused.push(reading.clone());
                out.push(reading);
            }
            continue;
        }
        let model = text(&v, "/message/model");
        refused.retain(|r| {
            let served = at > r.at && r.reset_passed(at) && model.contains(r.limit.as_str());
            if served {
                out.push(Reading {
                    at,
                    remaining: None,
                    resets_at: None,
                    availability: Availability::Available,
                    ..r.clone()
                });
            }
            !served
        });
    }
    out
}

/// What the lines Claude Code prints as a stream say of its limits: how much of each window is
/// used and when it resets, or that a window is refused. The statement itself has no time, so it
/// is as old as the reply before it, else the one after it, else `written`, when the stream was
/// last written. A window without a figure has none here either.
#[must_use]
pub fn claude_stream<'a>(lines: impl Iterator<Item = &'a str>, written: i64) -> Vec<Reading> {
    let mut out: Vec<Reading> = Vec::new();
    let (mut at, mut untimed) = (None, 0);
    for line in lines {
        let told = line.contains("\"rate_limit_event\"");
        if !told && !line.contains("\"timestamp\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(stamp) = stamped(&v) {
            stamp_untimed(&mut out, untimed, stamp);
            (at, untimed) = (Some(stamp), 0);
        }
        if text(&v, "/type") != "rate_limit_event" {
            continue;
        }
        for r in claude_windows(&v["rate_limit_info"], at.unwrap_or(written)) {
            out.retain(|held| !(held.same_window(&r) && held.at == r.at));
            out.push(r);
        }
        if at.is_none() {
            untimed = out.len();
        }
    }
    out
}

/// The time of the reply that followed readings the stream had not yet stamped.
fn stamp_untimed(out: &mut [Reading], untimed: usize, at: i64) {
    for r in &mut out[..untimed] {
        r.at = at;
    }
}

/// The windows one statement of Claude Code names: each with its own figure, and the one the
/// statement is about when it is not among them. Paid usage beyond the plan is no window of it.
fn claude_windows(info: &Value, at: i64) -> Vec<Reading> {
    const BEYOND_THE_PLAN: &str = "overage";
    let reading = |kind: &str, of: &Value| {
        let (limit, window) = claude_limit(kind);
        Reading {
            at,
            limit,
            window,
            remaining: of
                .get("utilization")
                .and_then(Value::as_f64)
                .map(|used| ((FULL - used * FULL).clamp(0.0, FULL) * 10.0).round() / 10.0),
            resets_at: of
                .get("resetsAt")
                .and_then(Value::as_i64)
                .filter(|reset| *reset > 0),
            availability: match text(of, "/status") {
                "rejected" => Availability::Limited,
                "allowed" | "allowed_warning" => Availability::Available,
                _ => Availability::Unknown,
            },
        }
    };
    let mut out: Vec<Reading> = info
        .get("unifiedWindows")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(kind, of)| reading(kind, of))
        .collect();
    let about = text(info, "/rateLimitType");
    if !about.is_empty() && about != BEYOND_THE_PLAN {
        let one = reading(about, info);
        if !out.iter().any(|r| r.same_window(&one)) {
            out.push(one);
        }
    }
    out
}

fn claude_refusal(v: &Value, at: i64) -> Option<Reading> {
    let quota = v
        .get("quotaLimits")
        .or_else(|| v.pointer("/apiErrorParams/rate_limit_info"))?;
    if text(quota, "/status") != "rejected" {
        return None;
    }
    let (limit, window) = claude_limit(text(quota, "/rateLimitType"));
    Some(Reading {
        limit,
        ..Reading::refused(at, window, quota.get("resetsAt").and_then(Value::as_i64))
    })
}

/// What the lines of a Codex rollout say of its limits: the percentage used and the reset of each
/// window, after every answer of the model.
#[must_use]
pub fn codex<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<Reading> {
    let mut out = Vec::new();
    for line in lines.filter(|l| l.contains("\"rate_limits\"")) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if text(&v, "/type") != "event_msg" || text(&v, "/payload/type") != "token_count" {
            continue;
        }
        let Some((at, limits)) = stamped(&v).zip(v.pointer("/payload/rate_limits")) else {
            continue;
        };
        for slot in ["primary", "secondary"] {
            out.extend(
                limits
                    .get(slot)
                    .and_then(|w| codex_window(limits, slot, w, at)),
            );
        }
    }
    out
}

fn codex_window(limits: &Value, slot: &str, window: &Value, at: i64) -> Option<Reading> {
    let used = window.get("used_percent").and_then(Value::as_f64)?;
    let id = text(limits, "/limit_id");
    let minutes = window.get("window_minutes").and_then(Value::as_u64);
    Some(Reading {
        at,
        // Without a length the slot is all that tells two windows apart.
        limit: if minutes.is_some() {
            id.to_owned()
        } else {
            format!("{id}/{slot}")
        },
        window: minutes.map_or(Window::Unspecified, Window::of_minutes),
        remaining: Some(((FULL - used).clamp(0.0, FULL) * 10.0).round() / 10.0),
        resets_at: window.get("resets_at").and_then(Value::as_i64),
        availability: if used >= FULL {
            Availability::Limited
        } else {
            Availability::Available
        },
    })
}

/// What the last line of a Cursor transcript written at `at` says: a turn refused because the
/// account's usage is spent. Cursor gives no figure, and its reset only as a date in words.
#[must_use]
pub fn cursor(line: &str, at: i64) -> Option<Reading> {
    static SPENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bout of usage\b|\busage limits?\b").expect("compiles"));
    let v: Value = serde_json::from_str(line).ok()?;
    let error = text(&v, "/error");
    if text(&v, "/type") != "turn_ended" || text(&v, "/status") != "error" || !SPENT.is_match(error)
    {
        return None;
    }
    let window = if error.contains("monthly cycle") {
        Window::Monthly
    } else {
        Window::Unspecified
    };
    Some(Reading::refused(at, window, None))
}

/// What the last line Antigravity printed at `at` says: a request refused because the account's
/// quota is spent, and how long until it resets.
#[must_use]
pub fn antigravity(line: &str, at: i64) -> Option<Reading> {
    static SPENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(?:[^{]*: )?Individual quota reached\..* Resets in (?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?",
        )
        .expect("compiles")
    });
    let found = SPENT.captures(line.trim())?;
    let part = |n: usize| {
        found
            .get(n)
            .and_then(|m| m.as_str().parse::<i64>().ok())
            .unwrap_or(0)
    };
    let left = part(1) * 3_600 + part(2) * 60 + part(3);
    Some(Reading::refused(
        at,
        Window::Unspecified,
        (left > 0).then(|| at + left),
    ))
}

/// The account the `oauthAccount` of Claude Code's settings names.
#[must_use]
pub fn claude_account(settings: &Value) -> Option<String> {
    claude_account_of(
        text(settings, "/oauthAccount/organizationUuid"),
        text(settings, "/oauthAccount/accountUuid"),
    )
}

/// The account of a person in an organization; each has an allowance of its own.
#[must_use]
pub fn claude_account_of(organization: &str, account: &str) -> Option<String> {
    if account.is_empty() {
        return None;
    }
    account_digest("claude", &[organization, account])
}

/// The account Codex is signed in to with a `ChatGPT` plan; `None` with an API key, which draws
/// on no subscription. Members of one workspace share its id, so the person's own id counts too.
#[must_use]
pub fn codex_account(auth: &Value) -> Option<String> {
    if text(auth, "/auth_mode") != "chatgpt" {
        return None;
    }
    let claims = text(auth, "/tokens/id_token")
        .split('.')
        .nth(1)
        .map(|part| part.replace('-', "+").replace('_', "/"))
        .and_then(|part| crate::base64::decode(&part))
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())?;
    let person = claims
        .get("https://api.openai.com/auth")
        .map(|a| text(a, "/chatgpt_user_id"))
        .filter(|id| !id.is_empty())?;
    account_digest("codex", &[text(auth, "/tokens/account_id"), person])
}

/// The account Cursor's CLI settings name.
#[must_use]
pub fn cursor_account(settings: &Value) -> Option<String> {
    account_digest("cursor", &[text(settings, "/authInfo/authId")])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-12T10:00:00Z.
    const TEN: i64 = 1_797_069_600;
    const HOUR: i64 = 3_600;

    fn codex_line(clock: &str, five: (f64, i64), week: (f64, i64)) -> String {
        format!(
            r#"{{"timestamp":"2026-12-12T{clock}.870Z","type":"event_msg","payload":{{"type":"token_count","info":null,"rate_limits":{{"limit_id":"codex","limit_name":null,"primary":{{"used_percent":{},"window_minutes":300,"resets_at":{}}},"secondary":{{"used_percent":{},"window_minutes":10080,"resets_at":{}}},"credits":{{"has_credits":false,"unlimited":false,"balance":"0"}},"plan_type":"plus"}}}}}}"#,
            five.0, five.1, week.0, week.1
        )
    }

    fn refusal(clock: &str, kind: &str, resets_at: i64) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"2026-12-12T{clock}.120Z","isApiErrorMessage":true,"error":"rate_limit","apiErrorStatus":429,"message":{{"model":"<synthetic>","content":[{{"type":"text","text":"You've hit your session limit"}}]}},"quotaLimits":{{"status":"rejected","resetsAt":{resets_at},"rateLimitType":"{kind}","overageStatus":"rejected","isUsingOverage":false}}}}"#
        )
    }

    fn reply(clock: &str, model: &str) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"2026-12-12T{clock}.000Z","message":{{"model":"{model}","content":[{{"type":"text","text":"Done."}}]}}}}"#
        )
    }

    fn seen<'a>(host: &str, account: Option<&str>, worker: &'a str, now: i64) -> Seen<'a> {
        Seen {
            source: Source::new(host, account, worker),
            worker,
            origin: Origin::Record,
            now,
            working: true,
        }
    }

    /// Records as the shift does: each change through an event's line and back.
    fn record(history: &mut Vec<Observation>, seen: &Seen<'_>, readings: &[Reading]) -> usize {
        let new = changes(history, seen, readings);
        for o in &new {
            let read = Event::parse(&o.event().line()).and_then(|e| Observation::of(&e));
            assert_eq!(read.as_ref(), Some(o), "an observation reads back");
        }
        let count = new.len();
        history.extend(new);
        count
    }

    fn left(s: &Standing, window: Window) -> Option<(Availability, Option<f64>)> {
        s.readings
            .iter()
            .find(|r| r.window == window)
            .map(|r| (r.availability, r.remaining))
    }

    #[test]
    fn several_windows_stay_apart_and_only_changes_are_kept() {
        let (five, week) = (TEN + 5 * HOUR, TEN + 90 * HOUR);
        let lines = [
            codex_line("10:00:00", (2.0, five), (16.0, week)),
            codex_line("10:01:00", (2.0, five + 1), (16.0, week)),
            codex_line("10:02:00", (3.0, five), (16.0, week)),
        ];
        let mut history = Vec::new();
        let s = seen("codex", Some("a1"), "s1", TEN + 60);
        let first = codex(lines[..2].iter().map(String::as_str));
        assert_eq!(record(&mut history, &s, &first), 2, "one for each window");
        let all = codex(lines.iter().map(String::as_str));
        let s = seen("codex", Some("a1"), "s1", TEN + 180);
        assert_eq!(record(&mut history, &s, &all), 1, "the five hours moved");
        assert_eq!(record(&mut history, &s, &all), 0, "nothing new was said");
        let now = standing(&history, TEN + 180);
        assert_eq!(now.len(), 1);
        assert_eq!(
            left(&now[0], Window::FiveHour),
            Some((Availability::Available, Some(97.0)))
        );
        assert_eq!(
            left(&now[0], Window::Weekly),
            Some((Availability::Available, Some(84.0)))
        );
        let before = standing(&history, TEN + 90);
        assert_eq!(
            left(&before[0], Window::FiveHour),
            Some((Availability::Available, Some(98.0))),
            "an earlier moment shows what was known then"
        );
    }

    #[test]
    fn an_untouched_window_whose_reset_moves_with_the_clock_is_one_reading() {
        let week = TEN + 90 * HOUR;
        let mut history = Vec::new();
        for (clock, at) in [("10:00:00", TEN), ("10:30:00", TEN + 1_800)] {
            let line = codex_line(clock, (0.0, at + 5 * HOUR), (16.0, week));
            let s = seen("codex", Some("a1"), "s1", at);
            record(&mut history, &s, &codex(std::iter::once(line.as_str())));
        }
        assert_eq!(history.len(), 2);
    }

    #[test]
    fn agents_on_one_account_share_an_allowance_and_another_account_has_its_own() {
        let line =
            |used: f64| codex_line("10:00:00", (used, TEN + 5 * HOUR), (1.0, TEN + 90 * HOUR));
        let mut history = Vec::new();
        for (account, worker, used) in [("a1", "s1", 40.0), ("a1", "s2", 40.0), ("b2", "s3", 100.0)]
        {
            let text = line(used);
            let s = seen("codex", Some(account), worker, TEN + 5);
            record(&mut history, &s, &codex(std::iter::once(text.as_str())));
        }
        let now = standing(&history, TEN + 10);
        assert_eq!(now.len(), 2);
        assert_eq!(now[0].workers, ["s1", "s2"]);
        assert_eq!(
            left(&now[0], Window::FiveHour),
            Some((Availability::Available, Some(60.0)))
        );
        assert_eq!(now[1].workers, ["s3"]);
        assert_eq!(
            left(&now[1], Window::FiveHour),
            Some((Availability::Limited, Some(0.0)))
        );
    }

    #[test]
    fn an_agent_whose_host_gives_nothing_is_unknown_and_never_merged_with_another() {
        let mut history = Vec::new();
        for worker in ["s1", "s2"] {
            let s = seen("antigravity", None, worker, TEN);
            assert_eq!(record(&mut history, &s, &[]), 1);
            assert_eq!(record(&mut history, &s, &[]), 0);
        }
        let now = standing(&history, TEN);
        assert_eq!(now.len(), 2);
        assert!(now.iter().all(|s| s.readings.is_empty()));
        assert_eq!(history[0].event().data["availability"], "unknown");
        let nulls = r#"{"timestamp":"2026-12-12T10:00:00.000Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"premium","primary":null,"secondary":null}}}"#;
        assert_eq!(codex(std::iter::once(nulls)), Vec::new());
    }

    #[test]
    fn a_reading_is_unknown_once_its_window_has_reset_until_the_host_speaks_again() {
        let line = codex_line("10:00:00", (100.0, TEN + HOUR), (30.0, TEN + 90 * HOUR));
        let mut history = Vec::new();
        let s = seen("codex", Some("a1"), "s1", TEN);
        record(&mut history, &s, &codex(std::iter::once(line.as_str())));
        let after = standing(&history, TEN + HOUR);
        assert_eq!(
            left(&after[0], Window::FiveHour),
            Some((Availability::Unknown, None))
        );
        assert_eq!(
            left(&after[0], Window::Weekly),
            Some((Availability::Available, Some(70.0)))
        );
        let late = seen("codex", Some("b2"), "s9", TEN + 2 * HOUR);
        let mut other = Vec::new();
        record(&mut other, &late, &codex(std::iter::once(line.as_str())));
        assert_eq!(
            left(&standing(&other, TEN + 2 * HOUR)[0], Window::FiveHour),
            None,
            "a window already over when first read is not recorded"
        );
    }

    #[test]
    fn a_claude_limit_holds_until_a_reply_after_its_reset() {
        let reset = TEN + HOUR;
        let limit = refusal("10:00:00", "five_hour", reset);
        let mut history = Vec::new();
        let s = seen("claude", Some("a1"), "s1", TEN);
        let refused = claude(std::iter::once(limit.as_str()), &[]);
        assert_eq!(record(&mut history, &s, &refused), 1);
        assert_eq!(
            left(&standing(&history, TEN)[0], Window::FiveHour),
            Some((Availability::Limited, None))
        );

        // On another account or on paid usage, replies come before the reset.
        let early = reply("10:20:00", "claude-opus-5-5");
        let held = last_readings(&history, &s.source);
        assert_eq!(claude(std::iter::once(early.as_str()), &held), Vec::new());

        let late = reply("11:00:05", "claude-opus-5-5");
        let served = claude(std::iter::once(late.as_str()), &held);
        let s = seen("claude", Some("a1"), "s1", reset + 10);
        assert_eq!(record(&mut history, &s, &served), 1);
        assert_eq!(
            left(&standing(&history, reset + 10)[0], Window::FiveHour),
            Some((Availability::Available, None)),
            "served again, with no figure made up"
        );
    }

    fn limits(windows: &str) -> String {
        format!(
            r#"{{"type":"rate_limit_event","rate_limit_info":{{"status":"allowed","resetsAt":{},"rateLimitType":"seven_day","overageStatus":"rejected","isUsingOverage":false{windows}}},"uuid":"u1","session_id":"s1"}}"#,
            TEN + 90 * HOUR
        )
    }

    #[test]
    fn a_claude_stream_says_what_is_left_of_each_window() {
        let (five, week) = (TEN + 5 * HOUR, TEN + 90 * HOUR);
        let used = |of_five: f64, of_week: f64| {
            limits(&format!(
                r#","unifiedWindows":{{"five_hour":{{"utilization":{of_five},"resetsAt":{five},"status":"allowed"}},"seven_day":{{"utilization":{of_week},"resetsAt":{week},"status":"allowed_warning"}}}}"#
            ))
        };
        // A tool's output that quotes such a line says nothing.
        let quoted = serde_json::json!({ "type": "user", "timestamp": "2026-12-12T10:03:00.000Z", "message": { "content": used(0.99, 0.99) } }).to_string();
        let lines = [
            used(0.07, 0.08),
            reply("10:00:00", "claude-opus-5-5"),
            used(0.07, 0.08),
            reply("10:02:00", "claude-opus-5-5"),
            used(0.093, 0.08),
            quoted,
        ];
        let mut history = Vec::new();
        for (now, upto, new) in [(60, 3, 2), (200, 6, 1), (900, 6, 0)] {
            // Each reading of the log starts over, however late it was last written.
            let said = claude_stream(lines[..upto].iter().map(String::as_str), TEN + now);
            let s = seen("claude", Some("a1"), "s1", TEN + now);
            assert_eq!(record(&mut history, &s, &said), new, "at {now}");
        }
        let now = standing(&history, TEN + 900);
        assert_eq!(
            left(&now[0], Window::FiveHour),
            Some((Availability::Available, Some(90.7)))
        );
        assert_eq!(
            left(&now[0], Window::Weekly),
            Some((Availability::Available, Some(92.0)))
        );
    }

    #[test]
    fn a_claude_stream_without_a_figure_makes_none_up() {
        let bare = limits("");
        let said = claude_stream(std::iter::once(bare.as_str()), TEN);
        assert_eq!(said.len(), 1);
        assert_eq!((said[0].window, said[0].remaining), (Window::Weekly, None));
        assert_eq!(said[0].resets_at, Some(TEN + 90 * HOUR));
        let spent = limits(&format!(
            r#","unifiedWindows":{{"five_hour":{{"utilization":1.02,"resetsAt":{},"status":"rejected"}}}}"#,
            TEN + HOUR
        ));
        let said = claude_stream(std::iter::once(spent.as_str()), TEN);
        assert_eq!(said.len(), 2);
        assert_eq!(
            (said[0].availability, said[0].remaining),
            (Availability::Limited, Some(0.0))
        );
    }

    #[test]
    fn what_was_said_before_the_account_was_known_is_the_accounts() {
        let text = limits(&format!(
            r#","unifiedWindows":{{"seven_day":{{"utilization":0.4,"resetsAt":{},"status":"allowed"}}}}"#,
            TEN + 90 * HOUR
        ));
        let mut history = Vec::new();
        let printed = Seen {
            working: false,
            ..seen("claude", None, "s1", TEN)
        };
        let said = claude_stream(std::iter::once(text.as_str()), TEN);
        assert_eq!(record(&mut history, &printed, &said), 1);
        let hook = seen("claude", Some("a1"), "s1", TEN + 5);
        record(&mut history, &hook, &[]);
        assert_eq!(record(&mut history, &hook, &[]), 0);
        let now = standing(&history, TEN + 5);
        assert_eq!(now.len(), 1, "{now:?}");
        assert_eq!(now[0].source.account.as_deref(), Some("a1"));
        assert_eq!(
            left(&now[0], Window::Weekly),
            Some((Availability::Available, Some(60.0)))
        );
        assert_eq!(settled(&history, "claude", "s1"), Some(hook.source.clone()));
        // Read once the agent is gone, with no session named, it is still that agent's.
        assert_eq!(settled(&history, "claude", ""), Some(hook.source));
        assert_eq!(settled(&history, "codex", ""), None);
    }

    #[test]
    fn one_models_weekly_limit_is_not_lifted_by_another_model() {
        let text = [
            refusal("10:00:00", "seven_day_opus", TEN + HOUR),
            reply("11:10:00", "claude-sonnet-5-5"),
        ];
        let said = claude(text.iter().map(String::as_str), &[]);
        assert_eq!(said.len(), 1);
        assert_eq!(
            (said[0].limit.as_str(), said[0].window),
            ("opus", Window::Weekly)
        );
    }

    #[test]
    fn a_refusal_recorded_under_one_account_is_not_moved_to_the_next() {
        let limit = refusal("10:00:00", "seven_day", TEN + 50 * HOUR);
        let said = claude(std::iter::once(limit.as_str()), &[]);
        let mut history = Vec::new();
        record(&mut history, &seen("claude", Some("a1"), "s1", TEN), &said);
        record(
            &mut history,
            &seen("claude", Some("b2"), "s1", TEN + 60),
            &said,
        );
        let now = standing(&history, TEN + 60);
        let of = |account: &str| {
            now.iter()
                .find(|s| s.source.account.as_deref() == Some(account))
                .expect("the account is there")
        };
        assert_eq!(of("a1").workers, Vec::<String>::new());
        assert_eq!(of("a1").readings.len(), 1);
        assert_eq!(of("b2").workers, ["s1"]);
        assert_eq!(of("b2").readings, Vec::new());
    }

    #[test]
    fn a_cursor_refusal_without_a_reset_ends_as_unknown_when_the_agent_works_again() {
        let spent = r#"{"type":"turn_ended","status":"error","error":"You're out of usage. Switch to Auto, or ask your admin to increase your limit to continue."}"#;
        let crashed = r#"{"type":"turn_ended","status":"error","error":"Connection lost."}"#;
        assert_eq!(cursor(crashed, TEN), None);
        let said: Vec<Reading> = cursor(spent, TEN).into_iter().collect();
        let mut history = Vec::new();
        let mut s = seen("cursor", Some("a1"), "s1", TEN + 1);
        s.working = false;
        assert_eq!(record(&mut history, &s, &said), 1);
        assert_eq!(
            left(&standing(&history, TEN + 1)[0], Window::Unspecified),
            Some((Availability::Limited, None))
        );
        record(
            &mut history,
            &seen("cursor", Some("a1"), "s1", TEN + 90),
            &[],
        );
        assert_eq!(
            left(&standing(&history, TEN + 90)[0], Window::Unspecified),
            Some((Availability::Unknown, None))
        );
    }

    #[test]
    fn an_antigravity_refusal_gives_its_reset_as_a_duration() {
        let said = antigravity(
            "Error: Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 95h0m30s.",
            TEN,
        )
        .expect("a refusal");
        assert_eq!(said.resets_at, Some(TEN + 95 * HOUR + 30));
        assert_eq!(said.availability, Availability::Limited);
        let quoted = r#"{"text":"Individual quota reached. Please upgrade. Resets in 1h0m0s."}"#;
        assert_eq!(antigravity(quoted, TEN), None);
    }

    #[test]
    fn an_account_is_its_random_ids_digest_and_each_member_of_a_workspace_has_one() {
        let auth = |person: &str| {
            let claims = serde_json::json!({
                "email": "someone@example.invalid",
                "https://api.openai.com/auth": { "chatgpt_user_id": person },
            });
            serde_json::json!({
                "auth_mode": "chatgpt",
                "tokens": {
                    "account_id": "workspace-1",
                    "id_token": format!("e30.{}.sig", crate::base64::encode_url(claims.to_string().as_bytes())),
                },
            })
        };
        let one = codex_account(&auth("user-1")).expect("signed in");
        assert_eq!(codex_account(&auth("user-1")), Some(one.clone()));
        assert_ne!(codex_account(&auth("user-2")), Some(one.clone()));
        assert!(one.len() == ACCOUNT_DIGITS && one.bytes().all(|b| b.is_ascii_hexdigit()));
        let mut key = auth("user-1");
        key["auth_mode"] = "apikey".into();
        assert_eq!(codex_account(&key), None);
        assert_eq!(claude_account(&serde_json::json!({})), None);
        assert_eq!(cursor_account(&serde_json::json!({})), None);
    }
}
