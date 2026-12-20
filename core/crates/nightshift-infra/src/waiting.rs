//! A coordinator with nothing to do but wait: every open item of its shift is with an agent at
//! work, or comes after one that is by its own `After item` line.

use std::fs;

use nightshift_domain::item_order::{self, Open};
use nightshift_domain::punch::{self, ItemState};

use crate::agents;
use crate::competition::{self, AgentState};
use crate::site::Site;

/// The agents whose work a wait counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agents {
    /// All of them, the coordinator's own subagents included.
    All,
    /// Those with a process of their own, which work on when the coordinator's is gone.
    Processes,
}

/// What a coordinator waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waiting {
    /// The agents at work.
    pub agents: usize,
    /// The open items that come after theirs.
    pub behind: usize,
}

/// Whether another candidate of `item`, a competition among the shift's items, could be started
/// now: one has no Builder yet, and the item's pace leaves room for it.
fn candidate_could_start(site: &Site, shift: &str, item: &str, list: &str) -> bool {
    let Some(plan) = punch::items(list)
        .into_iter()
        .find(|i| i.id == item)
        .and_then(|i| nightshift_domain::competition::of_label(list, &i.label))
    else {
        return false;
    };
    let candidates = competition::agents(site, shift, item, false);
    let running = candidates
        .iter()
        .filter(|c| c.state == AgentState::Running)
        .count();
    candidates.len() < plan.count && running < plan.pace.at_once(plan.count)
}

/// The items of the site's shift that `which` agents are at work on now. One that went quiet for the
/// idle window does not count.
fn worked(site: &Site, which: Agents) -> Vec<String> {
    let shift = site.selected_shift().unwrap_or_default();
    if shift.is_empty() {
        return Vec::new();
    }
    agents::of(site, &shift)
        .iter()
        .filter(|a| which == Agents::All || agents::subagent(site, a).is_none())
        .filter(|a| agents::at_work(site, a))
        .filter_map(|a| site.layout().agent_field(a, "item"))
        .collect()
}

/// What the coordinator of the site's shift waits for; `None` while an item could start now, or
/// when no agent is at work.
#[must_use]
pub fn only_for(site: &Site, which: Agents) -> Option<Waiting> {
    let worked = worked(site, which);
    if worked.is_empty() {
        return None;
    }
    let list = fs::read_to_string(site.path("punch-list")?).ok()?;
    let shift = site.selected_shift().unwrap_or_default();
    let open: Vec<Open> = nightshift_domain::shift_records::items(Some(&list))
        .into_iter()
        .filter(|item| item.state == ItemState::Open)
        .map(|item| Open {
            number: item.number,
            at_work: worked.contains(&item.id)
                && !candidate_could_start(site, &shift, &item.id, &list),
            after: item.after,
        })
        .collect();
    item_order::all_wait(&open).then(|| Waiting {
        agents: worked.len(),
        behind: open.iter().filter(|item| !item.at_work).count(),
    })
}

/// How many agents of the site's shift with a process of their own are at work.
#[must_use]
pub fn processes_at_work(site: &Site) -> usize {
    worked(site, Agents::Processes).len()
}

/// How many of the coordinator's own subagents are at work on an item it handed them.
#[must_use]
pub fn subagents_at_work(site: &Site) -> usize {
    worked(site, Agents::All).len() - processes_at_work(site)
}
