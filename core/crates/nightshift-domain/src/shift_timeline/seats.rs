//! Who worked a shift, each agent on the agent CLI and model its records name.

use super::sources::{lines, session_item, session_lines, session_role, TakenUp};
use super::stamps::stamp;
use super::{Index, Records};
use crate::agent_line::AgentLine;
use crate::receipts_index::only_closes;
use crate::session_spend::Spend;
use crate::shift_cast::{CharacterName, Named};
use crate::shift_records::{agent_dir_parts, items, AgentRole, ShiftItem};
use crate::{leaving, session_spend};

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
    /// The connection of the host it ran on; `None` when the records name none.
    pub connection: Option<String>,
    /// Empty when the record names only the agent.
    pub model: String,
    /// A subagent of the coordinator's own session held it, not a worker of its own.
    pub subagent: bool,
    /// The character it acted as.
    pub character: Option<CharacterName>,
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
        connection: field("connection")
            .filter(|c| !c.is_empty())
            .map(str::to_owned),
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
        let Some(agent) = took.seat else {
            continue;
        };
        out.push(Seat {
            from: at,
            to: None,
            item_id,
            role: Some(said.role),
            host: agent.host,
            connection: agent.connection,
            model: agent.model.unwrap_or_default(),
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

/// The stretch of one session, once for each model that worked in it.
fn spent_seats(spend: &Spend, item: &ShiftItem) -> Vec<Seat> {
    let whole = |at: Option<u64>| at.and_then(|n| i64::try_from(n).ok());
    let Some(from) = whole(spend.started_at) else {
        return Vec::new();
    };
    let seat = |(host, model)| Seat {
        from,
        to: whole(spend.ended_at),
        item_id: item.id.clone(),
        role: session_role(spend, item),
        host,
        connection: spend.connection.clone(),
        model,
        subagent: false,
        character: None,
    };
    spend.worked().into_iter().map(seat).collect()
}

/// The stretches the sessions of one receipt or ledger record.
fn session_seats(name: &str, text: &str, receipt: bool, idx: &Index) -> Vec<Seat> {
    let Some(item) = session_item(name, idx) else {
        return Vec::new();
    };
    let spends: Vec<Spend> = session_lines(text, receipt)
        .into_iter()
        .filter_map(session_spend::parse)
        .collect();
    let by_agent = spends.iter().any(|s| session_role(s, item).is_some());
    let only_closed = |spend: &Spend| {
        let seconds = spend.working_seconds.and_then(|n| i64::try_from(n).ok());
        by_agent
            && session_role(spend, item).is_none()
            && only_closes(&spend.outcome, seconds.unwrap_or(0))
    };
    spends
        .iter()
        .filter(|spend| !only_closed(spend))
        .flat_map(|spend| spent_seats(spend, item))
        .collect()
}

/// The stretch the Coordinator works now at the item it has in hand, which has no end yet.
fn working_seats(records: &Records, idx: &Index) -> Vec<Seat> {
    let label = lines(records.in_hand.as_deref()).next().unwrap_or_default();
    let item = idx
        .labelled(label)
        .filter(|item| TakenUp::of(records, idx).holds(item));
    let spend = records.working.as_deref().and_then(session_spend::parse);
    let (Some(item), Some(mut spend)) = (item, spend) else {
        return Vec::new();
    };
    spend.ended_at = None;
    spent_seats(&spend, item)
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
        if s.connection.is_none() && s.same_part(&launched) && s.host == launched.host {
            s.connection.clone_from(&launched.connection);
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
        if s.connection.is_none() {
            s.connection.clone_from(&logged.connection);
        }
        if s.character.is_none() {
            s.character.clone_from(&logged.character);
        }
    }
    if !covered {
        seats.push(logged);
    }
}

/// A stretch that names no model is the model's that the nearest stretch of the same part of the same
/// item names, on the same agent. What another item was worked with says nothing of this one.
fn name_models(seats: &mut [Seat]) {
    let named: Vec<Seat> = seats.iter().filter(|s| !s.unnamed()).cloned().collect();
    for s in seats.iter_mut().filter(|s| s.unnamed()) {
        s.model = named
            .iter()
            .filter(|n| n.host == s.host && n.same_part(s))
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
    seats.extend(working_seats(records, &idx));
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
