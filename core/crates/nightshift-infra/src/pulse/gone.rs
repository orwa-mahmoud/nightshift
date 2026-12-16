//! What the coordinator is told when a helper's process is gone before its item was done: it cannot
//! see a process end, and until it looks, nobody works the item.

use std::fmt::Write as _;

use nightshift_domain::leaving::Why;
use nightshift_domain::plan_records::{self, HostSeat};

use crate::helpers::{self, Gone};
use crate::site::Site;

/// The options that name a seat to `ns start-helper`.
fn flags(seat: &HostSeat) -> String {
    let mut out = format!("--host {}", seat.host);
    for (flag, value) in [("--model", &seat.model), ("--effort", &seat.effort)] {
        if let Some(value) = value {
            write!(out, " {flag} {value}").expect("a String takes any text");
        }
    }
    out
}

/// Who takes the item over after `host` dropped out: the entry after it in the item's order, which
/// opens with its worker. The contract's order stands for an item that names none.
fn next(punch: &str, item: &str, host: &str) -> Option<HostSeat> {
    let plan = plan_records::plan("", punch, None);
    let roles = &plan
        .items
        .iter()
        .find(|i| i.id.as_deref() == Some(item))?
        .roles;
    let fallback = if roles.fallback.is_empty() {
        &plan.roles.fallback
    } else {
        &roles.fallback
    };
    let from = fallback
        .iter()
        .position(|seat| seat.host == host)
        .map_or(0, |at| at + 1);
    fallback.get(from).cloned()
}

fn line(site: &Site, punch: &str, gone: &Gone) -> String {
    let Gone { helper, item } = gone;
    let host = helpers::worker_result(site, helper, "host").unwrap_or_default();
    let after = next(punch, item, &host).map_or_else(
        || "The item names nobody to take over: read its worker-output.log, then start it again or work it yourself.".to_owned(),
        |seat| format!("Hand the item to its fallback now, before you review or merge anything: ns start-helper --item {item} {}", flags(&seat)),
    );
    format!("helper {helper} is gone: its process ended before item {item} was done. {after}")
}

/// A line for each helper of the run whose process is gone, said once: the shift log then has it.
pub(super) fn notice(site: &Site) -> String {
    let Some(run) = site.selected_run() else {
        return String::new();
    };
    let read = |key: &str| {
        site.path(key)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default()
    };
    let gone = helpers::gone(site, &run, &read("shift-log"));
    if gone.is_empty() {
        return String::new();
    }
    let punch = read("punch-list");
    gone.iter()
        .map(|g| {
            helpers::left(&site.for_run(&g.helper), Why::Crashed, None);
            line(site, &punch, g)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
