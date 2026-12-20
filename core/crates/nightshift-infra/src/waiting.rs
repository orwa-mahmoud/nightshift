//! A coordinator with nothing to do but wait: every open item of its shift is with an agent at
//! work, or comes after one that is by its own `After item` line.

use std::fs;

use nightshift_domain::item_order::{self, Open};
use nightshift_domain::punch::ItemState;

use crate::helpers;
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

/// The items of the site's shift that `agents` are at work on now. One that went quiet for the
/// idle window does not count.
fn worked(site: &Site, agents: Agents) -> Vec<String> {
    let shift = site.selected_shift().unwrap_or_default();
    if shift.is_empty() {
        return Vec::new();
    }
    helpers::of(site, &shift)
        .iter()
        .filter(|a| agents == Agents::All || helpers::subagent(site, a).is_none())
        .filter(|a| helpers::at_work(site, a))
        .filter_map(|a| site.layout().helper_field(a, "item"))
        .collect()
}

/// What the coordinator of the site's shift waits for; `None` while an item could start now, or
/// when no agent is at work.
#[must_use]
pub fn only_for(site: &Site, agents: Agents) -> Option<Waiting> {
    let worked = worked(site, agents);
    if worked.is_empty() {
        return None;
    }
    let list = fs::read_to_string(site.path("punch-list")?).ok()?;
    let open: Vec<Open> = nightshift_domain::run_records::items(Some(&list))
        .into_iter()
        .filter(|item| item.state == ItemState::Open)
        .map(|item| Open {
            number: item.number,
            at_work: worked.contains(&item.id),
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
