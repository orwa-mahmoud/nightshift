//! A coordinator with nothing to do but wait: every open item of its shift is with an agent at
//! work, or comes after one that is by its own `After item` line. An item of several candidates is
//! with its agents unless another of them could start now. A coordinator whose plan has it only
//! direct also waits while as many Builders work as the plan allows, whatever item is free.

use nightshift_domain::item_order::{self, Open};
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_records::BUILDER;
use nightshift_domain::team::Team;

use crate::crew::agents;
use crate::crew::competition;
use crate::project::site::Site;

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
    /// The open items nobody works yet: those that come after theirs, or wait for a free Builder.
    pub behind: usize,
}

/// The `which` agents of the site's shift that are at work now. One that went quiet for the idle
/// window does not count.
fn working(site: &Site, which: Agents) -> Vec<String> {
    let shift = site.selected_shift().unwrap_or_default();
    if shift.is_empty() {
        return Vec::new();
    }
    agents::of(site, &shift)
        .into_iter()
        .filter(|a| which == Agents::All || agents::subagent(site, a).is_none())
        .filter(|a| agents::at_work(site, a))
        .collect()
}

/// The items those agents work.
fn worked(site: &Site, which: Agents) -> Vec<String> {
    working(site, which)
        .iter()
        .filter_map(|a| site.layout().agent_field(a, "item"))
        .collect()
}

/// How many of those agents are Builders, which the plan's limit counts.
fn builders_at_work(site: &Site, which: Agents) -> usize {
    let shift = site.selected_shift().unwrap_or_default();
    let builder = format!("{shift}-{BUILDER}-");
    working(site, which)
        .iter()
        .filter(|a| a.starts_with(&builder))
        .count()
}

/// What the coordinator of the site's shift waits for; `None` while an item could start now, or
/// when no agent is at work.
#[must_use]
pub fn only_for(site: &Site, which: Agents) -> Option<Waiting> {
    let worked = worked(site, which);
    if worked.is_empty() {
        return None;
    }
    let list = crate::shift::punch_file::read(&site.path("punch-list")?).ok()?;
    let shift = site.selected_shift().unwrap_or_default();
    let open: Vec<Open> = nightshift_domain::shift_records::items(Some(&list))
        .into_iter()
        .filter(|item| item.state == ItemState::Open)
        .map(|item| Open {
            number: item.number,
            at_work: worked.contains(&item.id)
                && competition::left(site, &shift, &item.id, &list)
                    .startable
                    .is_empty(),
            after: item.after,
        })
        .collect();
    let waits = item_order::all_wait(&open)
        || Team::of(&list).directs_all_it_may(builders_at_work(site, which));
    waits.then(|| Waiting {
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
