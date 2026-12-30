//! What each kind of record tells of a shift, as the moments it holds.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use super::stamps::{epoch, stamp, stamp_in};
use super::{Draft, Index, Kind, Records};
use crate::agent_line::AgentLine;
use crate::leaving::{Left, Why};
use crate::punch::ItemState;
use crate::receipt_sessions::is_written;
use crate::session_spend::Spend;
use crate::shift_history::History;
use crate::shift_records::{agent_dir_parts, agent_name_parts, AgentRole, ShiftItem};
use crate::{leaving, session_spend};

pub(super) static LEAD_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9]+").expect("compiles"));

pub(super) static LEAD_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:Item\s+)?([0-9]+)\b").expect("compiles"));

static ITEM_STARTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^item ([0-9]+) started\b").expect("compiles"));

static ITEM_TICKED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^item ([0-9]+) ticked\b").expect("compiles"));

static ITEM_COMMITTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^item (\S+) committed\b").expect("compiles"));

static ITEM_CLOSED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^item (\S+) closed as already done by the owner\b").expect("compiles")
});

static ITEM_TAKEN_BACK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^item (\S+) taken back from already done\b").expect("compiles"));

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
pub(super) const EPOCH_RANGE: std::ops::RangeInclusive<i64> = 1_000_000_000..=4_000_000_000;

/// Which items the shift's own worker was really at. One that works alone is at the item it was
/// told to start. One that hands items out is charged for the first open item it may take, whether
/// it takes it or not, so only what somebody wrote in an item's receipt, or the item's end, says
/// that it took it up.
pub(super) struct TakenUp {
    alone: bool,
    pub(super) written: BTreeSet<String>,
}

impl TakenUp {
    pub(super) fn of(records: &Records, idx: &Index) -> Self {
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

pub(super) fn lines(text: Option<&str>) -> impl Iterator<Item = &str> {
    text.unwrap_or("").lines().map(crate::line_ends::bare)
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
    if let Some(c) = ITEM_CLOSED.captures(message) {
        return Some(at(Kind::ItemClosed).item(idx.named_by(&c[1])));
    }
    if let Some(c) = ITEM_TAKEN_BACK.captures(message) {
        return Some(at(Kind::ItemTakenBack).item(idx.named_by(&c[1])));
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

/// Each list change a log message names, as its own moment.
fn from_list_change(message: &str, (epoch, offset): (i64, i64), idx: &Index) -> Vec<Draft> {
    crate::list_note::read(message)
        .into_iter()
        .filter_map(|noted| {
            let kind = match noted.kind.as_str() {
                "added" => Kind::ItemAdded,
                "reworded" | "moved" => Kind::ItemChanged,
                "removed" if noted.went_to.is_some() => Kind::ItemMoved,
                "removed" => Kind::ItemRemoved,
                _ => return None,
            };
            let mut d = Draft::at(kind, epoch, Some(offset));
            d.own = true;
            let found = idx.by_id(&noted.key).or_else(|| idx.labelled(&noted.label));
            d.item_id = found
                .map(|i| i.id.clone())
                .or_else(|| (!noted.key.is_empty()).then_some(noted.key.clone()));
            d.title = found
                .map(|i| i.title.clone())
                .or_else(|| (!noted.label.is_empty()).then_some(noted.label.clone()));
            d.went_to = noted.went_to;
            d.said = (!noted.who.is_empty()).then_some(noted.who);
            Some(d)
        })
        .collect()
}

pub(super) fn from_shift_log(
    text: Option<&str>,
    idx: &Index,
    taken: &TakenUp,
    into: &mut Vec<Draft>,
) {
    for line in lines(text) {
        let trimmed = line.trim();
        let trimmed = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        let Some((when, message)) = trimmed.split_once(" · ") else {
            continue;
        };
        if let Some(w) = stamp(when) {
            let listed = from_list_change(message, w, idx);
            if !listed.is_empty() {
                into.extend(listed);
            } else if let Some(d) = from_log_message(message, w, idx, taken) {
                into.push(d);
            }
        }
    }
}

pub(super) fn from_marks(text: Option<&str>, idx: &Index, into: &mut Vec<Draft>) {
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
pub(super) fn from_in_hand(records: &Records, idx: &Index, taken: &TakenUp, into: &mut Vec<Draft>) {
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

pub(super) fn from_pauses(text: Option<&str>, into: &mut Vec<Draft>) {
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
pub(super) fn from_resumes(records: &Records, into: &mut Vec<Draft>) {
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
pub(super) fn session_item<'a>(name: &str, idx: &'a Index) -> Option<&'a ShiftItem> {
    let base = name.strip_suffix(".tsv").unwrap_or(name);
    let base = base.strip_suffix(".md").unwrap_or(base);
    RECEIPT_SUFFIX.captures(base).and_then(|c| idx.by_id(&c[1]))
}

/// What the agent whose own session worked this session of `item` was there for; `None` for the
/// shift's own worker.
pub(super) fn session_role(spend: &Spend, item: &ShiftItem) -> Option<AgentRole> {
    spend
        .shift
        .as_deref()
        .and_then(agent_name_parts)
        .filter(|(_, _, of)| *of == item.id)
        .map(|(_, role, _)| role)
}

pub(super) fn session_lines(text: &str, receipt: bool) -> Vec<&str> {
    if receipt {
        session_spend::lines_from_receipt(text)
    } else {
        session_spend::lines_from_ledger(text)
    }
}

pub(super) fn from_sessions(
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

pub(super) fn from_decisions(decisions: &[(String, String)], idx: &Index, into: &mut Vec<Draft>) {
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
            .or_else(|| crate::decision::file_id(name))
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

pub(super) fn from_workers(workers: &[(String, String)], idx: &Index, into: &mut Vec<Draft>) {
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

pub(super) fn from_mornings(mornings: &[String], into: &mut Vec<Draft>) {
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

pub(super) fn from_ended(text: Option<&str>, into: &mut Vec<Draft>) {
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
