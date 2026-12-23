//! One shift's moments in the order they happened, read from its records: the shift log, the
//! usage marks, pauses and resumes, the receipts' and ledgers' sessions, the decisions, the
//! agents' results, the morning pages and the end marker. Two files that record one fact in the
//! same minute give one moment, at the earliest time either names. An agent's moments name what
//! it is there for (to build, review or judge), and an item names the items it comes after.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::agent_line::AgentLine;
use crate::calendar::{civil_from_days, days_from_civil, month_days};
use crate::leaving::{self, Left, Why};
use crate::plan_records::HostSeat;
use crate::punch::ItemState;
use crate::receipt_sessions::is_written;
use crate::session_spend::{self, Spend};
use crate::shift_cast::{CharacterName, Named};
use crate::shift_history::History;
use crate::shift_records::{agent_dir_parts, agent_name_parts, items, AgentRole, ShiftItem};

/// What a moment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Start,
    ItemStarted,
    AgentJoined,
    UsageLimit,
    Revival,
    DecisionParked,
    DecisionAnswered,
    AgentEnded,
    /// The item ended stopped: it closed without being done.
    ItemStopped,
    ItemFinished,
    ClockOut,
}

impl Kind {
    /// The contract's key for the kind, `itemStarted` for one.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::ItemStarted => "itemStarted",
            Self::AgentJoined => "agentJoined",
            Self::UsageLimit => "usageLimit",
            Self::Revival => "revival",
            Self::DecisionParked => "decisionParked",
            Self::DecisionAnswered => "decisionAnswered",
            Self::AgentEnded => "agentEnded",
            Self::ItemStopped => "itemStopped",
            Self::ItemFinished => "itemFinished",
            Self::ClockOut => "clockOut",
        }
    }

    fn about_item(self) -> bool {
        matches!(
            self,
            Self::ItemStarted
                | Self::ItemFinished
                | Self::ItemStopped
                | Self::AgentJoined
                | Self::AgentEnded
        )
    }

    fn about_agent(self) -> bool {
        matches!(self, Self::AgentJoined | Self::AgentEnded)
    }

    fn about_decision(self) -> bool {
        matches!(self, Self::DecisionParked | Self::DecisionAnswered)
    }

    /// A log line carries seconds and a notice's `created` line often does not, so two copies of
    /// one fact can disagree by up to a minute; a decision's file is the only copy of its fact.
    fn minute_wide(self) -> bool {
        !self.about_decision()
    }
}

/// The files one shift's timeline is read from; a missing file is `None`.
#[derive(Debug, Clone, Default)]
pub struct Records {
    pub shift_id: String,
    pub punch_list: Option<String>,
    pub shift_log: Option<String>,
    pub ended: Option<String>,
    pub pauses: Option<String>,
    pub resumes: Option<String>,
    pub marks: Option<String>,
    /// The label of the item the shift's own worker has in hand, while it works.
    pub in_hand: Option<String>,
    pub mornings: Vec<String>,
    /// Each decision's file name and text.
    pub decisions: Vec<(String, String)>,
    /// Each receipt's file name and text.
    pub receipts: Vec<(String, String)>,
    /// Each session ledger's file name and text.
    pub ledgers: Vec<(String, String)>,
    /// Each agent's folder name under the shift's agents, `<role>-<item>`, and its worker result.
    pub workers: Vec<(String, String)>,
}

/// One moment, at the time the records give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moment {
    pub id: String,
    pub kind: Kind,
    /// `2026-11-18T06:00:00+04:00`.
    pub at: String,
    pub item_id: Option<String>,
    pub decision_id: Option<String>,
    pub title: Option<String>,
    /// What the agent of an agent's moment is there for; `None` for every other moment.
    pub role: Option<AgentRole>,
    /// An agent's end whose worker exited with a failure status.
    pub failed: bool,
    /// Why an agent left its item before it was done, when the records say, and its own words.
    pub left: Option<Why>,
    pub said: Option<String>,
}

#[derive(Debug, Clone)]
struct Draft {
    kind: Kind,
    epoch: i64,
    offset: Option<i64>,
    item_id: Option<String>,
    decision_id: Option<String>,
    title: Option<String>,
    role: Option<AgentRole>,
    failed: bool,
    left: Option<Why>,
    said: Option<String>,
    /// An agent taking an item up or leaving it, as the shift log tells it: each line is one of its
    /// own, however soon after the last.
    own: bool,
}

impl Draft {
    /// Takes in what `d` says of the same fact.
    fn join(&mut self, d: Self) {
        self.epoch = self.epoch.min(d.epoch);
        self.offset = self.offset.or(d.offset);
        self.item_id = self.item_id.take().or(d.item_id);
        self.decision_id = self.decision_id.take().or(d.decision_id);
        self.title = self.title.take().or(d.title);
        self.role = self.role.or(d.role);
        self.failed |= d.failed;
    }

    fn at(kind: Kind, epoch: i64, offset: Option<i64>) -> Self {
        Self {
            kind,
            epoch,
            offset,
            item_id: None,
            decision_id: None,
            title: None,
            role: None,
            failed: false,
            left: None,
            said: None,
            own: false,
        }
    }

    fn agent(mut self, item_id: Option<String>, role: AgentRole) -> Self {
        self.item_id = item_id;
        self.role = Some(role);
        self
    }

    fn item(mut self, item: Option<&ShiftItem>) -> Self {
        self.item_id = item.map(|i| i.id.clone());
        self.title = item.map(|i| i.title.clone());
        self
    }

    /// What the moment is about: its item, and for an agent's moment also the agent's role, so
    /// a reviewer and an agent on one item are two figures; its decision; or nothing.
    fn subject(&self) -> String {
        let item = self.item_id.as_deref().unwrap_or("");
        if self.kind.about_agent() {
            self.role
                .map_or_else(|| item.to_owned(), |r| format!("{item}~{}", r.word()))
        } else if self.kind.about_item() {
            item.to_owned()
        } else if self.kind.about_decision() {
            self.decision_id.clone().unwrap_or_default()
        } else {
            String::new()
        }
    }
}

const CLOCK: &str = r"([0-9]{4})-([0-9]{2})-([0-9]{2})[ T]([0-9]{2}):([0-9]{2})(?::([0-9]{2}))?";
const OFFSET: &str = r"\s+(?:\(UTC([+-])([0-9]{2}):([0-9]{2})\)|([+-])([0-9]{2})([0-9]{2}))";

static STAMP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{CLOCK}{OFFSET}$")).expect("compiles"));
static STAMP_IN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("{CLOCK}{OFFSET}")).expect("compiles"));
static LEAD_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9]+").expect("compiles"));
static LEAD_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:Item\s+)?([0-9]+)\b").expect("compiles"));
static ITEM_STARTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^item ([0-9]+) started\b").expect("compiles"));
static ITEM_TICKED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^item ([0-9]+) ticked\b").expect("compiles"));
static ITEM_COMMITTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^item (\S+) committed\b").expect("compiles"));
static SHIFT_STARTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^shift started\b").expect("compiles"));
static SHIFT_ENDED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^shift ended\b").expect("compiles"));
static REVIVAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\brevival\b|\brevived\b|\bresumed session\b").expect("compiles")
});
static USAGE_LIMIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)usage limit").expect("compiles"));
static REVIVED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)revived").expect("compiles"));
static RECEIPT_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-([a-z0-9]+)$").expect("compiles"));
static FILE_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9]{3}$").expect("compiles"));
static FRONT_MATTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^---\r?\n((?s:.*?))\r?\n---\r?\n?").expect("compiles"));
static ENDED_AT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^endedAt=([0-9]+)$").expect("compiles"));

const STARTED_LINE: &str = "- Started:";
const ENDED_LINE: &str = "- Ended:";
/// How a session that closed its item ended: done, or stopped without being done.
const TICKED: &str = "ticked";
const STOPPED: &str = "stopped";
/// The epochs a record can plausibly hold; anything else is not a moment.
const EPOCH_RANGE: std::ops::RangeInclusive<i64> = 1_000_000_000..=4_000_000_000;

fn epoch(value: Option<&str>) -> Option<i64> {
    let v = value?;
    if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    v.parse().ok().filter(|n| EPOCH_RANGE.contains(n))
}

/// A recorded local time and its offset, as an epoch and the offset in minutes.
fn stamp_parts(found: &regex::Captures) -> Option<(i64, i64)> {
    let field = |at: usize| found.get(at).and_then(|m| m.as_str().parse::<i64>().ok());
    let (year, month, day) = (field(1)?, field(2)?, field(3)?);
    let (hour, minute) = (field(4)?, field(5)?);
    let second = found.get(6).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let sign = found.get(7).or_else(|| found.get(10))?.as_str();
    let offset_hours = field(8).or_else(|| field(11))?;
    let offset_minutes = field(9).or_else(|| field(12))?;
    let real = (1..=12).contains(&month)
        && (1..=month_days(year, month)).contains(&day)
        && hour <= 23
        && minute <= 59
        && second <= 59
        && offset_hours <= 14
        && offset_minutes <= 59;
    if !real {
        return None;
    }
    let offset = if sign == "-" { -1 } else { 1 } * (offset_hours * 60 + offset_minutes);
    let local = days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second;
    Some((local - offset * 60, offset))
}

fn stamp(value: &str) -> Option<(i64, i64)> {
    stamp_parts(&STAMP.captures(value.trim())?)
}

fn stamp_in(value: &str) -> Option<(i64, i64)> {
    stamp_parts(&STAMP_IN.captures(value)?)
}

/// `2026-11-18T06:00:00+04:00`: the moment `epoch` in the offset it was recorded at, in minutes.
#[must_use]
pub fn format_at(epoch: i64, offset: i64) -> String {
    let local = epoch + offset * 60;
    let (y, m, d) = civil_from_days(local.div_euclid(86_400));
    let secs = local.rem_euclid(86_400);
    let sign = if offset < 0 { '-' } else { '+' };
    let abs = offset.abs();
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}{sign}{:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60,
        abs / 60,
        abs % 60
    )
}

struct Index {
    items: Vec<ShiftItem>,
}

impl Index {
    fn by_id(&self, id: &str) -> Option<&ShiftItem> {
        self.items.iter().find(|i| i.id == id)
    }

    fn by_number(&self, n: u64) -> Option<&ShiftItem> {
        self.items.iter().find(|i| i.number == n)
    }

    /// The item a token names: by its id, else by its number.
    fn named_by(&self, token: &str) -> Option<&ShiftItem> {
        if let Some(found) = LEAD_ID.find(token).and_then(|m| self.by_id(m.as_str())) {
            return Some(found);
        }
        let n = LEAD_NUMBER.captures(token)?[1].parse().ok()?;
        self.by_number(n)
    }

    /// The item a usage record's label names: by its number, else by its title.
    fn labelled(&self, label: &str) -> Option<&ShiftItem> {
        self.named_by(label)
            .or_else(|| self.items.iter().find(|i| i.title == label))
    }

    /// The item an agent's line names; one the punch list no longer holds stands as it is written.
    fn agent_item(&self, line: &AgentLine) -> String {
        self.named_by(&line.item)
            .map_or_else(|| line.item.clone(), |i| i.id.clone())
    }
}

/// Which items the shift's own worker was really at. One that works alone is at the item it was
/// told to start. One that hands items out is charged for the first open item it may take, whether
/// it takes it or not, so only what somebody wrote in an item's receipt, or the item's end, says
/// that it took it up.
struct TakenUp {
    alone: bool,
    written: BTreeSet<String>,
}

impl TakenUp {
    fn of(records: &Records, idx: &Index) -> Self {
        let names_agent = |line: &str| {
            line.trim()
                .split_once(" · ")
                .is_some_and(|(_, said)| AgentLine::parse(said).is_some())
        };
        Self {
            alone: records.workers.is_empty()
                && !lines(records.shift_log.as_deref()).any(names_agent),
            written: records
                .receipts
                .iter()
                .filter(|(_, text)| is_written(text))
                .filter_map(|(name, _)| session_item(name, idx))
                .map(|item| item.id.clone())
                .collect(),
        }
    }

    fn holds(&self, item: &ShiftItem) -> bool {
        self.alone || item.state != ItemState::Open || self.written.contains(&item.id)
    }
}

fn lines(text: Option<&str>) -> impl Iterator<Item = &str> {
    text.unwrap_or("")
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
}

/// What a line of the shift log about an agent tells; `None` when it tells nothing of its work.
fn from_agent_line(line: &AgentLine, at: &dyn Fn(Kind) -> Draft, idx: &Index) -> Option<Draft> {
    let item = Some(idx.agent_item(line));
    if line.took_up() {
        let mut d = at(Kind::AgentJoined).agent(item, line.role);
        d.own = leaving::took(line).is_some();
        return Some(d);
    }
    if let Some(left) = Left::of_line(line) {
        let mut d = at(Kind::AgentEnded).agent(item, line.role);
        d.failed = left.why != Why::TakenOff;
        d.left = Some(left.why);
        d.said = left.said;
        d.own = true;
        return Some(d);
    }
    if line.begins(&["finished", "committed"]) && line.role == AgentRole::Builder {
        let mut d = at(Kind::ItemFinished);
        d.item_id = item;
        return Some(d);
    }
    // Only its Builder's work finishes the item; any other agent finishing is that agent ending.
    line.begins(&[
        "finished",
        "committed",
        "clocked out",
        "ended",
        "stopped",
        "exited",
    ])
    .then(|| at(Kind::AgentEnded).agent(item, line.role))
}

fn from_log_message(
    message: &str,
    (epoch, offset): (i64, i64),
    idx: &Index,
    taken: &TakenUp,
) -> Option<Draft> {
    let at = |kind| Draft::at(kind, epoch, Some(offset));
    if let Some(draft) = AgentLine::parse(message).and_then(|line| from_agent_line(&line, &at, idx))
    {
        return Some(draft);
    }
    if let Some(c) = ITEM_STARTED.captures(message) {
        let item = idx.named_by(&c[1]);
        return item
            .is_none_or(|i| taken.holds(i))
            .then(|| at(Kind::ItemStarted).item(item));
    }
    if let Some(c) = ITEM_TICKED
        .captures(message)
        .or_else(|| ITEM_COMMITTED.captures(message))
    {
        return Some(at(Kind::ItemFinished).item(idx.named_by(&c[1])));
    }
    if SHIFT_STARTED.is_match(message) {
        return Some(at(Kind::Start));
    }
    if SHIFT_ENDED.is_match(message) {
        return Some(at(Kind::ClockOut));
    }
    if REVIVAL.is_match(message) {
        return Some(at(Kind::Revival));
    }
    USAGE_LIMIT.is_match(message).then(|| at(Kind::UsageLimit))
}

fn from_shift_log(text: Option<&str>, idx: &Index, taken: &TakenUp, into: &mut Vec<Draft>) {
    for line in lines(text) {
        let trimmed = line.trim();
        let trimmed = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        let Some((when, message)) = trimmed.split_once(" · ") else {
            continue;
        };
        if let Some(d) = stamp(when).and_then(|w| from_log_message(message, w, idx, taken)) {
            into.push(d);
        }
    }
}

fn from_marks(text: Option<&str>, idx: &Index, into: &mut Vec<Draft>) {
    for line in lines(text).filter(|l| !l.trim().is_empty()) {
        let cols: Vec<&str> = line.split('\t').collect();
        let Some(at) = epoch(cols.first().copied()) else {
            continue;
        };
        let label = cols.get(1).copied().unwrap_or("");
        let kind = cols.get(3).copied().unwrap_or("");
        if label == "arm" {
            into.push(Draft::at(Kind::Start, at, None));
            continue;
        }
        if kind != "tick" && !kind.is_empty() {
            continue;
        }
        if let Some(item) = idx.labelled(label) {
            into.push(Draft::at(Kind::ItemFinished, at, None).item(Some(item)));
        }
    }
}

/// The item the shift's own worker has in hand, started when the last mark closed the work before
/// it. While another agent is at work the worker coordinates, and has no item of its own; nor has
/// it one it did not take up.
fn from_in_hand(records: &Records, idx: &Index, taken: &TakenUp, into: &mut Vec<Draft>) {
    let agents = |kind| into.iter().filter(|d| d.kind == kind).count();
    if records.ended.is_some() || agents(Kind::AgentJoined) > agents(Kind::AgentEnded) {
        return;
    }
    let label = lines(records.in_hand.as_deref()).next().unwrap_or_default();
    let since = lines(records.marks.as_deref())
        .filter_map(|l| epoch(l.split('\t').next()))
        .last();
    let item = idx.labelled(label).filter(|item| taken.holds(item));
    let (Some(item), Some(since)) = (item, since) else {
        return;
    };
    let told = into.iter().any(|d| {
        d.kind == Kind::ItemStarted && d.item_id.as_ref() == Some(&item.id) && d.epoch >= since
    });
    if !told {
        into.push(Draft::at(Kind::ItemStarted, since, None).item(Some(item)));
    }
}

fn from_pauses(text: Option<&str>, into: &mut Vec<Draft>) {
    for line in lines(text) {
        let mut cols = line.split('\t');
        let (raw, reason) = (cols.next(), cols.next());
        if let (Some(at), Some(reason)) = (epoch(raw), reason) {
            if USAGE_LIMIT.is_match(reason) {
                into.push(Draft::at(Kind::UsageLimit, at, None));
            }
        }
    }
}

/// Work seen again after a gap: the shift started again when the gap was a pause of the shift, and
/// was revived otherwise.
fn from_resumes(records: &Records, into: &mut Vec<Draft>) {
    let text = |t: &Option<String>| t.clone().unwrap_or_default();
    let history = History::read(
        &text(&records.marks),
        &text(&records.resumes),
        &text(&records.pauses),
        (None, None),
    );
    for line in lines(records.resumes.as_deref()) {
        if let Some(at) = epoch(line.split('\t').next()) {
            let again = history.pauses.iter().any(|p| p.to == Some(at));
            let kind = if again { Kind::Start } else { Kind::Revival };
            into.push(Draft::at(kind, at, None));
        }
    }
}

/// The item a receipt's or a ledger's file name ends with.
fn session_item<'a>(name: &str, idx: &'a Index) -> Option<&'a ShiftItem> {
    let base = name.strip_suffix(".tsv").unwrap_or(name);
    let base = base.strip_suffix(".md").unwrap_or(base);
    RECEIPT_SUFFIX.captures(base).and_then(|c| idx.by_id(&c[1]))
}

/// What the agent whose own session worked this session of `item` was there for; `None` for the
/// shift's own worker.
fn session_role(spend: &Spend, item: &ShiftItem) -> Option<AgentRole> {
    spend
        .shift
        .as_deref()
        .and_then(agent_name_parts)
        .filter(|(_, _, of)| *of == item.id)
        .map(|(_, role, _)| role)
}

fn session_lines(text: &str, receipt: bool) -> Vec<&str> {
    if receipt {
        session_spend::lines_from_receipt(text)
    } else {
        session_spend::lines_from_ledger(text)
    }
}

fn from_sessions(
    name: &str,
    text: &str,
    receipt: bool,
    idx: &Index,
    taken: &TakenUp,
    into: &mut Vec<Draft>,
) {
    let Some(item) = session_item(name, idx) else {
        return;
    };
    for line in session_lines(text, receipt) {
        let Some(spend) = session_spend::parse(line) else {
            continue;
        };
        // A session an agent's own session worked is that agent at the item, not the coordinator. A
        // agent's session starts and ends the item it works, as its end already does; the agent
        // joining is the launch the shift log and its worker record name, so it is not counted
        // twice. A reviewer's session is the reviewer joining.
        let role = session_role(&spend, item);
        let fields: Vec<&str> = line.split([' ', '\t']).filter(|f| !f.is_empty()).collect();
        if let Some(start) = epoch(fields.get(1).copied()) {
            match role {
                None if !taken.holds(item) => {}
                Some(AgentRole::Builder) | None => {
                    into.push(Draft::at(Kind::ItemStarted, start, None).item(Some(item)));
                }
                Some(r) => into.push(
                    Draft::at(Kind::AgentJoined, start, None).agent(Some(item.id.clone()), r),
                ),
            }
        }
        let Some(end) = epoch(fields.get(2).copied()) else {
            continue;
        };
        let kind = match spend.outcome.as_str() {
            TICKED => Kind::ItemFinished,
            STOPPED => Kind::ItemStopped,
            _ => continue,
        };
        into.push(match role {
            Some(AgentRole::Builder) | None => Draft::at(kind, end, None).item(Some(item)),
            Some(r) => Draft::at(Kind::AgentEnded, end, None).agent(Some(item.id.clone()), r),
        });
    }
}

fn front_matter(markdown: &str) -> (BTreeMap<String, String>, &str) {
    let mut fields = BTreeMap::new();
    let Some(c) = FRONT_MATTER.captures(markdown) else {
        return (fields, markdown);
    };
    for line in c[1].lines() {
        if let Some((k, v)) = line.split_once(':').filter(|(k, _)| !k.is_empty()) {
            fields.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    let end = c.get(0).map_or(0, |m| m.end());
    (fields, &markdown[end..])
}

fn heading(body: &str) -> String {
    body.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map_or_default(|h| h.trim().to_owned())
}

fn file_id(name: &str) -> Option<String> {
    let base = name.strip_suffix(".md").unwrap_or(name);
    let suffix = base.rsplit_once('-').map_or(base, |(_, s)| s);
    FILE_ID.is_match(suffix).then(|| suffix.to_owned())
}

/// The event a notice record marks, by its title: a revival or a usage limit.
fn notice_kind(title: &str) -> Option<Kind> {
    if REVIVED.is_match(title) || crate::decision::is_revival_title(title) {
        Some(Kind::Revival)
    } else if USAGE_LIMIT.is_match(title) {
        Some(Kind::UsageLimit)
    } else {
        None
    }
}

fn from_decisions(decisions: &[(String, String)], idx: &Index, into: &mut Vec<Draft>) {
    for (name, markdown) in decisions {
        let (fields, body) = front_matter(markdown);
        let field = |k: &str| fields.get(k).map_or("", String::as_str);
        let title = heading(body);
        let when = stamp(field("created"));
        let item = idx.named_by(field("item")).map(|i| i.id.clone());
        if crate::decision::is_notice_record(field("kind"), &title) {
            if let (Some(kind), Some((at, offset))) = (notice_kind(&title), when) {
                let mut d = Draft::at(kind, at, Some(offset));
                d.item_id = item;
                into.push(d);
            }
            continue;
        }
        let Some(id) = Some(field("id"))
            .filter(|i| !i.is_empty())
            .map(str::to_owned)
            .or_else(|| file_id(name))
        else {
            continue;
        };
        let shown = Some(title).filter(|t| !t.is_empty());
        for (kind, at) in [
            (Kind::DecisionParked, when),
            // An answer whose record gives no time is still an answer; it has no moment to show.
            (
                Kind::DecisionAnswered,
                stamp(&crate::decision::answered_parts(field("answered")).0),
            ),
        ] {
            if let Some((epoch, offset)) = at {
                let mut d = Draft::at(kind, epoch, Some(offset));
                d.item_id.clone_from(&item);
                d.decision_id = Some(id.clone());
                d.title.clone_from(&shown);
                into.push(d);
            }
        }
    }
}

/// How many decisions a shift parked and how many of them are answered, by what each record
/// says: a notice is neither, and a decision ignored on purpose is answered.
#[must_use]
pub fn decision_counts(decisions: &[(String, String)]) -> (usize, usize) {
    let real: Vec<crate::plan_records::Decision> = decisions
        .iter()
        .filter_map(|(name, markdown)| crate::plan_records::decision(name, markdown))
        .filter(|d| !d.notice)
        .collect();
    let answered = real.iter().filter(|d| !d.state.is_open()).count();
    (real.len(), answered)
}

/// A worker result's exit status says the worker failed: a status other than 0. A signal alone
/// is how a finished agent is told to end, so it is no failure.
fn exit_failed(text: &str) -> bool {
    lines(Some(text))
        .find_map(|l| l.strip_prefix("exit="))
        .is_some_and(|v| v.trim().parse::<i64>().is_ok_and(|code| code != 0))
}

fn from_workers(workers: &[(String, String)], idx: &Index, into: &mut Vec<Draft>) {
    for (folder, text) in workers {
        let Some((role, item)) = agent_dir_parts(folder) else {
            continue;
        };
        let item_id = idx.by_id(&item).map_or(item, |i| i.id.clone());
        let failed = exit_failed(text);
        for line in lines(Some(text)) {
            let (kind, value) = if let Some(v) = line.strip_prefix("started=") {
                (Kind::AgentJoined, v)
            } else if let Some(v) = line.strip_prefix("ended=") {
                (Kind::AgentEnded, v)
            } else {
                continue;
            };
            if let Some((at, offset)) = stamp(value) {
                let mut d = Draft::at(kind, at, Some(offset)).agent(Some(item_id.clone()), role);
                d.failed = kind == Kind::AgentEnded && failed;
                into.push(d);
            }
        }
    }
}

fn from_mornings(mornings: &[String], into: &mut Vec<Draft>) {
    for line in mornings.iter().flat_map(|m| lines(Some(m))) {
        let t = line.trim();
        let (kind, rest) = if let Some(r) = t.strip_prefix(STARTED_LINE) {
            (Kind::Start, r)
        } else if let Some(r) = t.strip_prefix(ENDED_LINE) {
            (Kind::ClockOut, r)
        } else {
            continue;
        };
        if let Some((at, offset)) = stamp_in(rest) {
            into.push(Draft::at(kind, at, Some(offset)));
        }
    }
}

fn from_ended(text: Option<&str>, into: &mut Vec<Draft>) {
    for line in lines(text) {
        let value = ENDED_AT
            .captures(line.trim())
            .and_then(|c| c.get(1))
            .map(|m| m.as_str());
        if let Some(at) = epoch(value) {
            into.push(Draft::at(Kind::ClockOut, at, None));
        }
    }
}

/// The shift log's own line about the same agent that `d`, from another file, is about too.
fn own_line<'a>(kept: &'a mut [Draft], d: &Draft) -> Option<&'a mut Draft> {
    let mine = kept
        .iter_mut()
        .filter(|k| k.own && k.subject() == d.subject());
    if d.kind == Kind::AgentEnded {
        // One that has left is gone until it, or another, takes the item up again, however late
        // something else says so.
        return mine
            .filter(|k| k.epoch <= d.epoch || (k.kind == d.kind && k.epoch <= d.epoch + 60))
            .max_by_key(|k| k.epoch)
            .filter(|k| k.kind == Kind::AgentEnded);
    }
    mine.filter(|k| k.kind == d.kind)
        .min_by_key(|k| (k.epoch - d.epoch).abs())
        .filter(|k| (k.epoch - d.epoch).abs() <= 60)
}

/// One fact recorded in more than one file becomes one draft, at the earliest time.
fn collapse(drafts: Vec<Draft>) -> Vec<Draft> {
    let mut order: Vec<(Kind, String, i64)> = Vec::new();
    let mut kept: Vec<Draft> = Vec::new();
    for d in drafts {
        // The shift log's own lines about an agent each stand; what other files say of it joins the
        // nearest of them.
        if d.own {
            order.push((d.kind, d.subject(), i64::MIN));
            kept.push(d);
            continue;
        }
        if d.kind.about_agent() {
            if let Some(own) = own_line(&mut kept, &d) {
                own.epoch = own.epoch.min(d.epoch);
                own.failed |= d.failed && own.left.is_none();
                continue;
            }
        }
        let bucket = if d.kind.minute_wide() {
            d.epoch.div_euclid(60)
        } else {
            d.epoch
        };
        let key = (d.kind, d.subject(), bucket);
        if let Some(at) = order.iter().position(|k| *k == key) {
            kept[at].join(d);
        } else {
            order.push(key);
            kept.push(d);
        }
    }
    kept
}

fn event_id(d: &Draft, kind_word: &str) -> String {
    format!("{kind_word}:{}:{}", d.subject(), d.epoch)
}

/// The shift's moments in the order they happened; `kind_word` names each kind as the contract
/// does.
#[must_use]
pub fn build(records: &Records, kind_word: impl Fn(Kind) -> String) -> Vec<Moment> {
    let idx = Index {
        items: items(records.punch_list.as_deref()),
    };
    let taken = TakenUp::of(records, &idx);
    let mut drafts = Vec::new();
    from_shift_log(records.shift_log.as_deref(), &idx, &taken, &mut drafts);
    from_marks(records.marks.as_deref(), &idx, &mut drafts);
    from_pauses(records.pauses.as_deref(), &mut drafts);
    from_resumes(records, &mut drafts);
    for (name, text) in &records.receipts {
        from_sessions(name, text, true, &idx, &taken, &mut drafts);
    }
    for (name, text) in &records.ledgers {
        from_sessions(name, text, false, &idx, &taken, &mut drafts);
    }
    from_decisions(&records.decisions, &idx, &mut drafts);
    from_workers(&records.workers, &idx, &mut drafts);
    from_mornings(&records.mornings, &mut drafts);
    from_ended(records.ended.as_deref(), &mut drafts);
    let mut drafts = collapse(drafts);
    from_in_hand(records, &idx, &taken, &mut drafts);
    let offset = drafts.iter().find_map(|d| d.offset).unwrap_or(0);
    let number = |d: &Draft| {
        d.item_id
            .as_deref()
            .and_then(|i| idx.by_id(i))
            .map_or(u64::MAX, |i| i.number)
    };
    let mut merged = collapse(drafts);
    merged.sort_by(|a, b| {
        a.epoch
            .cmp(&b.epoch)
            .then(a.kind.cmp(&b.kind))
            .then(number(a).cmp(&number(b)))
            .then_with(|| event_id(a, &kind_word(a.kind)).cmp(&event_id(b, &kind_word(b.kind))))
    });
    merged
        .into_iter()
        .map(|d| {
            let title = if d.kind.about_item() {
                d.item_id
                    .as_deref()
                    .and_then(|i| idx.by_id(i))
                    .map(|i| i.title.clone())
                    .or_else(|| d.title.clone())
            } else {
                d.title.clone()
            };
            Moment {
                id: event_id(&d, &kind_word(d.kind)),
                kind: d.kind,
                at: format_at(d.epoch, d.offset.unwrap_or(offset)),
                item_id: d.item_id,
                decision_id: d.decision_id,
                title,
                role: d.role,
                failed: d.failed,
                left: d.left,
                said: d.said,
            }
        })
        .collect()
}

/// A stretch of work at one item: who held it, on which agent and model, and for how long.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    /// Epoch seconds it began.
    pub from: i64,
    /// Epoch seconds it ended; `None` while the records name no end.
    pub to: Option<i64>,
    pub item_id: String,
    /// What the agent was there for; `None` for the shift's own worker.
    pub role: Option<AgentRole>,
    pub host: String,
    /// Empty when the record names only the agent.
    pub model: String,
    /// A subagent of the coordinator's own session held it, not a worker of its own.
    pub subagent: bool,
    /// The character it acted as.
    pub character: Option<CharacterName>,
}

/// The agent and model a session names. One that changed model part way names each; the last is
/// the one it ended on.
fn agent_of(spend: &Spend) -> Option<(String, String)> {
    if let (Some(host), Some(model)) = (&spend.host, &spend.model) {
        return Some((host.clone(), model.clone()));
    }
    let last = spend.model.as_deref()?.rsplit('+').next()?;
    let (host, model) = last.split_once('/').unwrap_or((last, ""));
    (!host.is_empty()).then(|| (host.to_owned(), model.to_owned()))
}

/// An agent's own worker record as a seat: its launch, its agent and its end, once it has one.
fn worker_seat(folder: &str, text: &str) -> Option<Seat> {
    let (role, item_id) = agent_dir_parts(folder)?;
    let field = |name: &str| {
        lines(Some(text)).find_map(|l| l.strip_prefix(name)?.strip_prefix('=').map(str::trim))
    };
    let when = |name: &str| field(name).and_then(stamp).map(|(at, _)| at);
    let from = when("started")?;
    Some(Seat {
        from,
        to: when("ended").filter(|end| *end >= from),
        item_id,
        role: Some(role),
        host: field("host").filter(|h| !h.is_empty())?.to_owned(),
        model: field("model").unwrap_or_default().to_owned(),
        subagent: field("subagent").is_some_and(|id| !id.is_empty()),
        character: None,
    })
}

/// Each time the shift log says an agent took an item up, as a seat that lasts until that agent's
/// next line about it.
fn logged_seats(text: Option<&str>, idx: &Index) -> Vec<Seat> {
    let mut out: Vec<Seat> = Vec::new();
    for line in lines(text) {
        let trimmed = line.trim();
        let trimmed = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        let Some((when, message)) = trimmed.split_once(" · ") else {
            continue;
        };
        let Some((at, _)) = stamp(when) else { continue };
        let Some(said) = AgentLine::parse(message) else {
            continue;
        };
        let item_id = idx.agent_item(&said);
        if let Some(open) = out
            .iter_mut()
            .rev()
            .find(|s| s.role == Some(said.role) && s.item_id == item_id && s.to.is_none())
        {
            open.to = Some(at);
        }
        let Some(took) = leaving::took(&said) else {
            continue;
        };
        let character = crate::shift_cast::named(&took);
        let Some(HostSeat { host, model, .. }) = took.seat else {
            continue;
        };
        let model = model.unwrap_or_default();
        out.push(Seat {
            from: at,
            to: None,
            item_id,
            role: Some(said.role),
            host,
            model,
            subagent: said.said.contains(" (subagent "),
            character,
        });
    }
    out
}

/// Who the Coordinator acted as, and since when, as the shift log says it.
fn coordinators(text: Option<&str>) -> Vec<(i64, Option<CharacterName>)> {
    lines(text)
        .filter_map(|line| {
            let (when, message) = line.trim().split_once(" · ")?;
            let said = crate::shift_cast::coordinator(message)?;
            Some((stamp(when)?.0, crate::shift_cast::named(&said)))
        })
        .collect()
}

/// The stretches the sessions of one receipt or ledger record.
fn session_seats(name: &str, text: &str, receipt: bool, idx: &Index) -> Vec<Seat> {
    let Some(item) = session_item(name, idx) else {
        return Vec::new();
    };
    let whole = |at: Option<u64>| at.and_then(|n| i64::try_from(n).ok());
    session_lines(text, receipt)
        .into_iter()
        .filter_map(session_spend::parse)
        .filter_map(|spend| {
            let (host, model) = agent_of(&spend)?;
            Some(Seat {
                from: whole(spend.started_at)?,
                to: whole(spend.ended_at),
                item_id: item.id.clone(),
                role: session_role(&spend, item),
                host,
                model,
                subagent: false,
                character: None,
            })
        })
        .collect()
}

impl Seat {
    fn unnamed(&self) -> bool {
        self.model == session_spend::UNNAMED
    }

    /// Whether both are the same part of the same item.
    fn same_part(&self, other: &Self) -> bool {
        self.item_id == other.item_id && self.role == other.role
    }

    /// Whether the two stretches share a moment.
    fn overlaps(&self, other: &Self) -> bool {
        other.to.is_none_or(|end| self.from <= end) && self.to.is_none_or(|end| end >= other.from)
    }
}

/// Adds an agent's stretch from its launch, unless a session covers it. The launch names the model
/// where a session of the same agent does not.
fn add_worker(seats: &mut Vec<Seat>, launched: Seat) {
    for s in seats.iter_mut() {
        if s.unnamed() && s.same_part(&launched) && s.host == launched.host {
            s.model.clone_from(&launched.model);
        }
        if launched.subagent && s.same_part(&launched) && s.overlaps(&launched) {
            s.subagent = true;
        }
    }
    if !seats
        .iter()
        .any(|s| s.same_part(&launched) && s.overlaps(&launched))
    {
        seats.push(launched);
    }
}

/// Adds an agent's stretch from the shift log, unless one on the same host covers it already.
fn add_logged(seats: &mut Vec<Seat>, logged: Seat) {
    let mut covered = false;
    for s in seats
        .iter_mut()
        .filter(|s| s.same_part(&logged) && s.host == logged.host && s.overlaps(&logged))
    {
        covered = true;
        if s.unnamed() || s.model.is_empty() {
            s.model.clone_from(&logged.model);
        }
        s.subagent |= logged.subagent;
        if s.character.is_none() {
            s.character.clone_from(&logged.character);
        }
    }
    if !covered {
        seats.push(logged);
    }
}

/// One worker on one agent: the nearest stretch that names its model speaks for one that does not.
fn name_models(seats: &mut [Seat]) {
    let named: Vec<Seat> = seats.iter().filter(|s| !s.unnamed()).cloned().collect();
    for s in seats.iter_mut().filter(|s| s.unnamed()) {
        s.model = named
            .iter()
            .filter(|n| n.host == s.host && n.role == s.role)
            .min_by_key(|n| (n.from - s.from).abs())
            .map_or_default(|n| n.model.clone());
    }
}

/// Who held each item and when, oldest first: every session the receipts and ledgers record, and
/// each agent whose worker record names a stretch no session covers, such as one still working.
#[must_use]
pub fn seats(records: &Records) -> Vec<Seat> {
    let idx = Index {
        items: items(records.punch_list.as_deref()),
    };
    let mut seats: Vec<Seat> = Vec::new();
    let receipts = records.receipts.iter().map(|r| (r, true));
    for ((name, text), receipt) in receipts.chain(records.ledgers.iter().map(|l| (l, false))) {
        for seat in session_seats(name, text, receipt, &idx) {
            if !seats.contains(&seat) {
                seats.push(seat);
            }
        }
    }
    for launched in records
        .workers
        .iter()
        .filter_map(|(folder, text)| worker_seat(folder, text))
    {
        add_worker(&mut seats, launched);
    }
    let logged = logged_seats(records.shift_log.as_deref(), &idx);
    for seat in &logged {
        add_logged(&mut seats, seat.clone());
    }
    name_models(&mut seats);
    let led = coordinators(records.shift_log.as_deref());
    let named = Named::of(records.punch_list.as_deref().unwrap_or_default());
    // The log says who an agent acted as when it set to work, nobody included; the list, who it
    // would act as now, which is all there is where the log says nothing.
    for s in seats.iter_mut().filter(|s| s.character.is_none()) {
        let covers = |l: &&Seat| l.same_part(s) && l.host == s.host && l.overlaps(s);
        s.character = if s.role.is_none() && !led.is_empty() {
            let then = led.iter().rfind(|(at, _)| *at <= s.from);
            then.or(led.first()).and_then(|(_, c)| c.clone())
        } else if logged.iter().any(|l| covers(&l)) {
            None
        } else {
            named.character(s.role, &s.item_id, &s.host)
        };
    }
    seats.sort_by(|a, b| a.from.cmp(&b.from).then_with(|| a.item_id.cmp(&b.item_id)));
    seats
}

/// Each item the punch list says comes after others, by id, with the ids of those items in the
/// order written; a number the list does not hold is left out.
#[must_use]
pub fn order(punch_list: Option<&str>) -> Vec<(String, Vec<String>)> {
    let idx = Index {
        items: items(punch_list),
    };
    idx.items
        .iter()
        .filter_map(|item| {
            let after: Vec<String> = item
                .after
                .iter()
                .filter_map(|n| idx.by_number(*n).map(|i| i.id.clone()))
                .collect();
            (!after.is_empty()).then(|| (item.id.clone(), after))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{build, format_at, order, seats, stamp, Kind, Records};
    use crate::agent_line;
    use crate::leaving::Why;
    use crate::shift_records::AgentRole;

    #[test]
    fn a_recorded_time_reads_in_either_offset_spelling() {
        assert_eq!(
            stamp("2026-11-18 06:00 (UTC+04:00)"),
            stamp("2026-11-18 06:00:00 +0400")
        );
        let (epoch, offset) = stamp("2026-11-18 06:00 (UTC+04:00)").unwrap();
        assert_eq!(format_at(epoch, offset), "2026-11-18T06:00:00+04:00");
        assert_eq!(stamp("2026-02-30 06:00 +0400"), None);
    }

    #[test]
    fn an_item_whose_hands_changed_twice_in_a_minute_tells_all_three_and_why() {
        let log = |t: &str, m: &str| format!("2026-12-16 22:10:{t} (UTC+04:00) · {m}\n");
        let name = "night-builder-w1ex";
        let records = Records {
            punch_list: Some("## Items\n- [ ] 1. One <!-- id: w1ex -->\n".into()),
            shift_log: Some(
                [
                    log(
                        "01",
                        &agent_line::line(name, "started (pid 1, worktree /w) · claude model opus"),
                    ),
                    log(
                        "05",
                        &agent_line::line(name, "left: signed out · “OAuth session expired”"),
                    ),
                    log(
                        "06",
                        &agent_line::line(name, "exited at once: OAuth session expired"),
                    ),
                    log(
                        "20",
                        &agent_line::line(name, "started (pid 2, worktree /w) · cursor model grok"),
                    ),
                    log(
                        "40",
                        &agent_line::line(name, "left: taken off by the owner"),
                    ),
                    log(
                        "50",
                        &agent_line::line(name, "clocked out: its worker ended early"),
                    ),
                    log(
                        "50",
                        &agent_line::line(name, "resumed (pid 3, worktree /w) · codex"),
                    ),
                    log(
                        "58",
                        &agent_line::line(name, "clocked out: the worker finished"),
                    ),
                ]
                .concat(),
            ),
            workers: vec![(
                "builder-w1ex".into(),
                "host=codex\nstarted=2026-12-16 22:10:47 (UTC+04:00)\n".into(),
            )],
            shift_id: "night".into(),
            ..Records::default()
        };
        let told: Vec<(Kind, Option<Why>, bool)> = build(&records, |k| k.key().to_owned())
            .into_iter()
            .map(|m| (m.kind, m.left, m.failed))
            .collect();
        assert_eq!(
            told,
            [
                (Kind::AgentJoined, None, false),
                (Kind::AgentEnded, Some(Why::SignedOut), true),
                (Kind::AgentJoined, None, false),
                (Kind::AgentEnded, Some(Why::TakenOff), false),
                (Kind::AgentJoined, None, false),
                (Kind::AgentEnded, None, false),
            ]
        );
        let held: Vec<String> = seats(&records).into_iter().map(|s| s.host).collect();
        assert_eq!(held, ["claude", "cursor", "codex"]);
    }

    #[test]
    fn everyone_keeps_the_character_it_set_to_work_as_whatever_the_list_says_now() {
        let list = "## Shift\n\n- Main: claude as \"Mo\" (m0m0)\n\n## Items\n- [ ] 1. One <!-- id: w1ex -->\n  - Builder: claude as \"Bo\" (b2b2)\n- [ ] 2. Two <!-- id: w2ex -->\n  - Builder: claude as \"Bo\" (b2b2)\n";
        let log = "2026-12-16 22:00:00 (UTC+04:00) · the Coordinator works as \"Grace\" (g1g1)\n\
            2026-12-16 22:01:00 (UTC+04:00) · Builder of item w1ex started (pid 1, worktree /w) · claude as \"Ada\" (k3x9)\n\
            2026-12-16 22:02:00 (UTC+04:00) · Builder of item w2ex started (pid 2, worktree /w) · claude\n\
            2026-12-16 23:00:00 (UTC+04:00) · the Coordinator works as no character\n";
        let at = |text: &str| stamp(&format!("2026-12-16 {text} (UTC+04:00)")).unwrap().0;
        let session = |from: &str| {
            let from = at(from);
            format!(
                "s {from} {} 10 - - switched-away host=claude/opus run=night\n",
                from + 10
            )
        };
        let records = Records {
            punch_list: Some(list.into()),
            shift_log: Some(log.into()),
            ledgers: vec![(
                "01-one-w1ex.md.tsv".into(),
                session("22:00:30") + &session("23:00:30"),
            )],
            shift_id: "night".into(),
            ..Records::default()
        };
        let told: Vec<(bool, Option<String>)> = seats(&records)
            .into_iter()
            .map(|s| (s.role.is_some(), s.character.map(|c| c.name)))
            .collect();
        assert_eq!(
            told,
            [
                (false, Some("Grace".to_owned())),
                (true, Some("Ada".to_owned())),
                (true, None),
                (false, None),
            ]
        );
    }

    #[test]
    fn a_stretch_that_names_no_model_is_the_one_its_launch_or_its_neighbour_names() {
        let records = Records {
            punch_list: Some("## Items\n- [ ] 1. One <!-- id: w1ex -->\n".into()),
            ledgers: vec![(
                "01-one-w1ex.md.tsv".into(),
                "s 1797443600 1797443640 40 - - switched-away host=cursor/- run=night-builder-w1ex\ns 1797443650 1797443660 10 - - switched-away host=codex/- run=night\ns 1797443660 1797443670 10 5 5 ticked host=codex/gpt-6 run=night\n".into(),
            )],
            workers: vec![(
                "builder-w1ex".into(),
                "host=cursor\nmodel=grok-4.7\nstarted=2026-12-16 18:33:10 (UTC+00:00)\n".into(),
            )],
            shift_id: "night".into(),
            ..Records::default()
        };
        let told: Vec<(String, String)> = seats(&records)
            .into_iter()
            .map(|s| (s.host, s.model))
            .collect();
        let of = |h: &str, m: &str| (h.to_owned(), m.to_owned());
        assert!(told.contains(&of("cursor", "grok-4.7")), "{told:?}");
        assert!(!told.iter().any(|(_, m)| m == "-"), "{told:?}");
        assert_eq!(
            told.iter().filter(|s| **s == of("codex", "gpt-6")).count(),
            2
        );
    }

    #[test]
    fn one_fact_in_two_files_in_one_minute_is_one_moment() {
        let records = Records {
            punch_list: Some("## Items\n- [x] 1. One <!-- id: w1ex -->\n".into()),
            shift_log: Some("2026-11-18 06:00:20 (UTC+04:00) · shift started\n2026-11-18 06:10 (UTC+04:00) · item 1 ticked\n".into()),
            marks: Some(format!("{}\tarm\t\t\n", stamp("2026-11-18 06:00:05 +0400").unwrap().0)),
            ..Records::default()
        };
        let moments = build(&records, |k| k.key().to_owned());
        assert_eq!(
            moments
                .iter()
                .map(|m| (m.kind, m.at.as_str()))
                .collect::<Vec<_>>(),
            [
                (Kind::Start, "2026-11-18T06:00:05+04:00"),
                (Kind::ItemFinished, "2026-11-18T06:10:00+04:00"),
            ]
        );
        assert_eq!(moments[1].title.as_deref(), Some("One"));
    }

    const LIST: &str = "## Items\n- [x] **1. One.** <!-- id: w1ex -->\n- [-] **2. Two.** <!-- id: n2co -->\n  - After item 1.\n- [ ] **3. Three.** <!-- id: t3re -->\n  - After items 1 and 2.\n  - After item 9.\n";

    fn epoch(at: &str) -> i64 {
        stamp(at).unwrap().0
    }

    #[test]
    fn an_item_names_the_items_it_comes_after() {
        assert_eq!(
            order(Some(LIST)),
            [
                ("n2co".to_owned(), vec!["w1ex".to_owned()]),
                (
                    "t3re".to_owned(),
                    vec!["w1ex".to_owned(), "n2co".to_owned()]
                ),
            ]
        );
    }

    #[test]
    fn an_agent_and_a_reviewer_on_one_item_are_two_figures_and_a_failed_exit_is_marked() {
        let records = Records {
            punch_list: Some(LIST.into()),
            workers: vec![
                (
                    "builder-n2co".into(),
                    "host=claude\nstarted=2026-11-18 07:00 +0400\nexit=1\nended=2026-11-18 07:30 +0400\n".into(),
                ),
                (
                    "review-n2co".into(),
                    "host=codex\nstarted=2026-11-18 07:00 +0400\nexit=0\nended=2026-11-18 07:20 +0400\n".into(),
                ),
            ],
            ..Records::default()
        };
        let moments = build(&records, |k| k.key().to_owned());
        let seen: Vec<_> = moments
            .iter()
            .map(|m| (m.kind, m.role, m.failed, m.at.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (
                    Kind::AgentJoined,
                    Some(AgentRole::Builder),
                    false,
                    "2026-11-18T07:00:00+04:00"
                ),
                (
                    Kind::AgentJoined,
                    Some(AgentRole::Review(1)),
                    false,
                    "2026-11-18T07:00:00+04:00"
                ),
                (
                    Kind::AgentEnded,
                    Some(AgentRole::Review(1)),
                    false,
                    "2026-11-18T07:20:00+04:00"
                ),
                (
                    Kind::AgentEnded,
                    Some(AgentRole::Builder),
                    true,
                    "2026-11-18T07:30:00+04:00"
                ),
            ]
        );
    }

    #[test]
    fn a_stopped_session_stops_its_item_and_a_agents_session_is_the_agent() {
        let (start, end) = (
            epoch("2026-11-18 06:00 +0400"),
            epoch("2026-11-18 06:40 +0400"),
        );
        let (later, last) = (
            epoch("2026-11-18 07:00 +0400"),
            epoch("2026-11-18 07:50 +0400"),
        );
        let records = Records {
            punch_list: Some(LIST.into()),
            ledgers: vec![
                (
                    "02-two-n2co.tsv".into(),
                    format!("aa {start} {end} 2400 10 10 stopped run=night\n"),
                ),
                (
                    "03-three-t3re.tsv".into(),
                    format!("bb {later} {last} 3000 10 10 ticked run=night-review-t3re\n"),
                ),
            ],
            ..Records::default()
        };
        let moments = build(&records, |k| k.key().to_owned());
        let seen: Vec<_> = moments
            .iter()
            .map(|m| (m.kind, m.item_id.as_deref(), m.role))
            .collect();
        assert_eq!(
            seen,
            [
                (Kind::ItemStarted, Some("n2co"), None),
                (Kind::ItemStopped, Some("n2co"), None),
                (Kind::AgentJoined, Some("t3re"), Some(AgentRole::Review(1))),
                (Kind::AgentEnded, Some("t3re"), Some(AgentRole::Review(1))),
            ]
        );
    }

    #[test]
    fn each_item_names_who_held_it_and_a_agent_still_working_has_no_end() {
        let epoch = |text: &str| stamp(text).unwrap().0;
        let (start, taken, end) = (
            epoch("2026-11-18 06:00 +0400"),
            epoch("2026-11-18 06:20 +0400"),
            epoch("2026-11-18 06:40 +0400"),
        );
        let records = Records {
            punch_list: Some(LIST.into()),
            ledgers: vec![(
                "02-two-n2co.md.tsv".into(),
                format!(
                    "s {start} {taken} 1200 1 1 switched-away host=codex/gpt-6.2-sol run=night\n\
                     s {taken} {end} 1200 1 1 ticked host=claude/opus+claude/claude-opus-5-5 run=night\n\
                     s {start} {taken} 1200 1 1 switched-away host=cursor/Composer-2.5 run=night-builder-n2co\n"
                ),
            )],
            workers: vec![
                ("builder-n2co".into(), "host=cursor\nmodel=composer-2.5\nstarted=2026-11-18 06:00 +0400\nended=2026-11-18 06:20 +0400\n".into()),
                ("review-t3re".into(), "host=codex\nmodel=gpt-6-luna\nstarted=2026-11-18 06:30 +0400\n".into()),
            ],
            ..Records::default()
        };
        let seats = super::seats(&records);
        let mut held: Vec<_> = seats
            .iter()
            .map(|s| {
                (
                    s.item_id.as_str(),
                    s.role,
                    s.host.as_str(),
                    s.model.as_str(),
                    s.from,
                    s.to,
                )
            })
            .collect();
        held.sort_by_key(|h| (h.4, h.2));
        assert_eq!(
            held,
            [
                ("n2co", None, "codex", "gpt-6.2-sol", start, Some(taken)),
                (
                    "n2co",
                    Some(AgentRole::Builder),
                    "cursor",
                    "Composer-2.5",
                    start,
                    Some(taken)
                ),
                ("n2co", None, "claude", "claude-opus-5-5", taken, Some(end)),
                (
                    "t3re",
                    Some(AgentRole::Review(1)),
                    "codex",
                    "gpt-6-luna",
                    epoch("2026-11-18 06:30 +0400"),
                    None
                ),
            ]
        );
    }

    #[test]
    fn a_reviewer_finishing_is_the_reviewer_ending_not_the_item() {
        let records = Records {
            punch_list: Some(LIST.into()),
            shift_log: Some("2026-11-18 07:00 (UTC+04:00) · helper night-review-n2co started on item n2co\n2026-11-18 07:20 (UTC+04:00) · helper night-review-n2co finished item n2co\n".into()),
            ..Records::default()
        };
        let kinds: Vec<_> = build(&records, |k| k.key().to_owned())
            .iter()
            .map(|m| (m.kind, m.role))
            .collect();
        assert_eq!(
            kinds,
            [
                (Kind::AgentJoined, Some(AgentRole::Review(1))),
                (Kind::AgentEnded, Some(AgentRole::Review(1))),
            ]
        );
    }

    #[test]
    fn the_item_in_hand_has_started_unless_another_agent_works_or_the_shift_ended() {
        let list = "## Items\n- [x] **One.** <!-- id: w1ex -->\n- [ ] **Two.** <!-- id: n2co -->\n";
        let records = Records {
            punch_list: Some(list.into()),
            marks: Some("1797924368\tarm\t\t\n1797924404\tOne.\t\ttick\n".into()),
            in_hand: Some("Two.\n".into()),
            ..Records::default()
        };
        let started = |records: &Records| -> Vec<(Option<String>, String)> {
            build(records, |k| k.key().to_owned())
                .iter()
                .filter(|m| m.kind == Kind::ItemStarted)
                .map(|m| (m.item_id.clone(), m.at.clone()))
                .collect()
        };
        assert_eq!(
            started(&records),
            [(Some("n2co".into()), format_at(1_797_924_404, 0))]
        );
        let coordinating = Records {
            shift_log: Some(
                "2026-12-22 09:00 (UTC+00:00) · helper night-w1ex started on item w1ex\n".into(),
            ),
            ..records.clone()
        };
        assert_eq!(started(&coordinating), []);
        let over = Records {
            ended: Some("ended=1797924500\n".into()),
            ..records
        };
        assert_eq!(started(&over), []);
    }

    #[test]
    fn who_hands_items_out_is_at_one_only_once_something_was_written_for_it() {
        let list =
            "## Items\n- [ ] **1. One.** <!-- id: w1ex -->\n- [ ] **2. Two.** <!-- id: n2co -->\n";
        let measured = "# 2. Two.\n\n<!-- usage -->\n**Tokens:** 12\n<!-- /usage -->\n\n<!-- item: 2. Two. -->\n";
        let started = |receipt: String| -> Vec<Option<String>> {
            let records = Records {
                punch_list: Some(list.into()),
                shift_log: Some("2026-12-22 09:00 (UTC+00:00) · Builder of item w1ex started (pid 1, worktree /w) · claude\n2026-12-22 09:01 (UTC+00:00) · item 2 started\n2026-12-22 09:20 (UTC+00:00) · Builder of item w1ex clocked out: the worker finished\n".into()),
                marks: Some("1797930000\tarm\t\t\n1797931260\t2. Two.\t\tswitch\n".into()),
                in_hand: Some("2. Two.\n".into()),
                ledgers: vec![(
                    "02-two-n2co.tsv".into(),
                    "s 1797930060 1797931260 1200 10 10 switched-away run=night\n".into(),
                )],
                receipts: vec![("02-two-n2co.md".into(), receipt)],
                shift_id: "night".into(),
                ..Records::default()
            };
            build(&records, |k| k.key().to_owned())
                .into_iter()
                .filter(|m| m.kind == Kind::ItemStarted)
                .map(|m| m.item_id)
                .collect()
        };
        assert_eq!(started(measured.into()), [] as [Option<String>; 0]);
        let written = started(format!("{measured}\nThe page is read first.\n"));
        assert!(written.contains(&Some("n2co".into())), "{written:?}");
    }
}
