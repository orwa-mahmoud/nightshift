//! One shift's moments in the order they happened, read from its records: the shift log, the
//! usage marks, pauses and resumes, the receipts' and ledgers' sessions, the decisions, the
//! helpers' results, the morning pages and the end marker. Two files that record one fact in the
//! same minute give one moment, at the earliest time either names.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::calendar::{civil_from_days, days_from_civil, month_days};
use crate::run_records::{items, RunItem};
use crate::session_spend;

/// What a moment is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Start,
    ItemStarted,
    HelperJoined,
    UsageLimit,
    Revival,
    DecisionParked,
    DecisionAnswered,
    HelperEnded,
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
            Self::HelperJoined => "helperJoined",
            Self::UsageLimit => "usageLimit",
            Self::Revival => "revival",
            Self::DecisionParked => "decisionParked",
            Self::DecisionAnswered => "decisionAnswered",
            Self::HelperEnded => "helperEnded",
            Self::ItemFinished => "itemFinished",
            Self::ClockOut => "clockOut",
        }
    }

    fn about_item(self) -> bool {
        matches!(
            self,
            Self::ItemStarted | Self::ItemFinished | Self::HelperJoined | Self::HelperEnded
        )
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
    pub run_id: String,
    pub punch_list: Option<String>,
    pub shift_log: Option<String>,
    pub ended: Option<String>,
    pub pauses: Option<String>,
    pub resumes: Option<String>,
    pub marks: Option<String>,
    pub mornings: Vec<String>,
    /// Each decision's file name and text.
    pub decisions: Vec<(String, String)>,
    /// Each receipt's file name and text.
    pub receipts: Vec<(String, String)>,
    /// Each session ledger's file name and text.
    pub ledgers: Vec<(String, String)>,
    /// Each helper's item id and worker result.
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
}

#[derive(Debug, Clone)]
struct Draft {
    kind: Kind,
    epoch: i64,
    offset: Option<i64>,
    item_id: Option<String>,
    decision_id: Option<String>,
    title: Option<String>,
}

impl Draft {
    fn at(kind: Kind, epoch: i64, offset: Option<i64>) -> Self {
        Self {
            kind,
            epoch,
            offset,
            item_id: None,
            decision_id: None,
            title: None,
        }
    }

    fn item(mut self, item: Option<&RunItem>) -> Self {
        self.item_id = item.map(|i| i.id.clone());
        self.title = item.map(|i| i.title.clone());
        self
    }

    fn subject(&self) -> &str {
        if self.kind.about_item() {
            self.item_id.as_deref().unwrap_or("")
        } else if self.kind.about_decision() {
            self.decision_id.as_deref().unwrap_or("")
        } else {
            ""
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
static HELPER_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-(?:helper|review)-([a-z0-9]+)$").expect("compiles"));
static HELPER_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^helper (\S+) (?:started|resumed) on item (\S+)").expect("compiles")
});
static HELPER_FINISHED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^helper (\S+) (?:finished|committed) item (\S+)").expect("compiles")
});
static HELPER_ENDED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^helper (\S+) (?:clocked out|ended|stopped|exited)\b").expect("compiles")
});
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
const FINISHED: [&str; 2] = ["ticked", "stopped"];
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

/// `2026-11-18T06:00:00+04:00`: the moment in the offset it was recorded at.
fn format_at(epoch: i64, offset: i64) -> String {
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
    items: Vec<RunItem>,
}

impl Index {
    fn by_id(&self, id: &str) -> Option<&RunItem> {
        self.items.iter().find(|i| i.id == id)
    }

    fn by_number(&self, n: u64) -> Option<&RunItem> {
        self.items.iter().find(|i| i.number == n)
    }

    /// The item a token names: by its id, else by its number.
    fn named_by(&self, token: &str) -> Option<&RunItem> {
        if let Some(found) = LEAD_ID.find(token).and_then(|m| self.by_id(m.as_str())) {
            return Some(found);
        }
        let n = LEAD_NUMBER.captures(token)?[1].parse().ok()?;
        self.by_number(n)
    }

    fn helper_item(&self, name: &str, explicit: Option<&str>) -> Option<String> {
        if let Some(found) = explicit.and_then(|e| self.named_by(e)) {
            return Some(found.id.clone());
        }
        let suffix = HELPER_SUFFIX.captures(name).map(|c| c[1].to_owned())?;
        Some(self.by_id(&suffix).map_or(suffix, |i| i.id.clone()))
    }
}

fn lines(text: Option<&str>) -> impl Iterator<Item = &str> {
    text.unwrap_or("")
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
}

fn from_log_message(message: &str, (epoch, offset): (i64, i64), idx: &Index) -> Option<Draft> {
    let at = |kind| Draft::at(kind, epoch, Some(offset));
    if let Some(c) = HELPER_START.captures(message) {
        let mut d = at(Kind::HelperJoined);
        d.item_id = idx.helper_item(&c[1], Some(&c[2]));
        return Some(d);
    }
    if let Some(c) = HELPER_FINISHED.captures(message) {
        let mut d = at(Kind::ItemFinished);
        d.item_id = idx.helper_item(&c[1], Some(&c[2]));
        return Some(d);
    }
    if let Some(c) = HELPER_ENDED.captures(message) {
        let mut d = at(Kind::HelperEnded);
        d.item_id = idx.helper_item(&c[1], None);
        return Some(d);
    }
    if let Some(c) = ITEM_STARTED.captures(message) {
        return Some(at(Kind::ItemStarted).item(idx.named_by(&c[1])));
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

fn from_shift_log(text: Option<&str>, idx: &Index, into: &mut Vec<Draft>) {
    for line in lines(text) {
        let trimmed = line.trim();
        let trimmed = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        let Some((when, message)) = trimmed.split_once(" · ") else {
            continue;
        };
        if let Some(d) = stamp(when).and_then(|w| from_log_message(message, w, idx)) {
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
        if let Some(item) = idx.named_by(label) {
            into.push(Draft::at(Kind::ItemFinished, at, None).item(Some(item)));
        }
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

fn from_resumes(text: Option<&str>, into: &mut Vec<Draft>) {
    for line in lines(text) {
        if let Some(at) = epoch(line.split('\t').next()) {
            into.push(Draft::at(Kind::Revival, at, None));
        }
    }
}

fn from_sessions(name: &str, text: &str, receipt: bool, idx: &Index, into: &mut Vec<Draft>) {
    let base = name
        .strip_suffix(".tsv")
        .or_else(|| name.strip_suffix(".md"))
        .unwrap_or(name);
    let Some(item) = RECEIPT_SUFFIX.captures(base).and_then(|c| idx.by_id(&c[1])) else {
        return;
    };
    let source = if receipt {
        session_spend::lines_from_receipt(text)
    } else {
        session_spend::lines_from_ledger(text)
    };
    for line in source {
        if session_spend::parse(line).is_none() {
            continue;
        }
        let fields: Vec<&str> = line.split([' ', '\t']).filter(|f| !f.is_empty()).collect();
        if let Some(start) = epoch(fields.get(1).copied()) {
            into.push(Draft::at(Kind::ItemStarted, start, None).item(Some(item)));
        }
        if let Some(end) = epoch(fields.get(2).copied()) {
            if FINISHED.contains(&fields.get(6).copied().unwrap_or("")) {
                into.push(Draft::at(Kind::ItemFinished, end, None).item(Some(item)));
            }
        }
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

fn from_decisions(decisions: &[(String, String)], idx: &Index, into: &mut Vec<Draft>) {
    for (name, markdown) in decisions {
        let (fields, body) = front_matter(markdown);
        let field = |k: &str| fields.get(k).map_or("", String::as_str);
        let title = heading(body);
        let when = stamp(field("created"));
        let item = idx.named_by(field("item")).map(|i| i.id.clone());
        if crate::decision::is_notice_record(field("kind"), &title) {
            let kind = if REVIVED.is_match(&title) {
                Some(Kind::Revival)
            } else if USAGE_LIMIT.is_match(&title) {
                Some(Kind::UsageLimit)
            } else {
                None
            };
            if let (Some(kind), Some((at, offset))) = (kind, when) {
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

fn from_workers(workers: &[(String, String)], idx: &Index, into: &mut Vec<Draft>) {
    for (item, text) in workers {
        let item_id = idx
            .by_id(item)
            .map_or_else(|| item.clone(), |i| i.id.clone());
        for line in lines(Some(text)) {
            let (kind, value) = if let Some(v) = line.strip_prefix("started=") {
                (Kind::HelperJoined, v)
            } else if let Some(v) = line.strip_prefix("ended=") {
                (Kind::HelperEnded, v)
            } else {
                continue;
            };
            if let Some((at, offset)) = stamp(value) {
                let mut d = Draft::at(kind, at, Some(offset));
                d.item_id = Some(item_id.clone());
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

/// One fact recorded in more than one file becomes one draft, at the earliest time.
fn collapse(drafts: Vec<Draft>) -> Vec<Draft> {
    let mut order: Vec<(Kind, String, i64)> = Vec::new();
    let mut kept: Vec<Draft> = Vec::new();
    for d in drafts {
        let bucket = if d.kind.minute_wide() {
            d.epoch.div_euclid(60)
        } else {
            d.epoch
        };
        let key = (d.kind, d.subject().to_owned(), bucket);
        if let Some(at) = order.iter().position(|k| *k == key) {
            let e = &mut kept[at];
            e.epoch = e.epoch.min(d.epoch);
            e.offset = e.offset.or(d.offset);
            e.item_id = e.item_id.take().or(d.item_id);
            e.decision_id = e.decision_id.take().or(d.decision_id);
            e.title = e.title.take().or(d.title);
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
    let mut drafts = Vec::new();
    from_shift_log(records.shift_log.as_deref(), &idx, &mut drafts);
    from_marks(records.marks.as_deref(), &idx, &mut drafts);
    from_pauses(records.pauses.as_deref(), &mut drafts);
    from_resumes(records.resumes.as_deref(), &mut drafts);
    for (name, text) in &records.receipts {
        from_sessions(name, text, true, &idx, &mut drafts);
    }
    for (name, text) in &records.ledgers {
        from_sessions(name, text, false, &idx, &mut drafts);
    }
    from_decisions(&records.decisions, &idx, &mut drafts);
    from_workers(&records.workers, &idx, &mut drafts);
    from_mornings(&records.mornings, &mut drafts);
    from_ended(records.ended.as_deref(), &mut drafts);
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
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{build, format_at, stamp, Kind, Records};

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
}
