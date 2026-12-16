//! What the coordinator is told when a helper's process is gone before its item was done: it cannot
//! see a process end, and until it looks, nobody works the item.

use nightshift_domain::leaving::Why;

use crate::helpers::{self, Gone};
use crate::site::Site;

fn line(site: &Site, punch: &str, gone: &Gone) -> String {
    let Gone { helper, item } = gone;
    let host = helpers::worker_result(site, helper, "host").unwrap_or_default();
    let after = helpers::taken_over_by(punch, item, &host).map_or_else(
        || "The item names nobody to take over: read its worker-output.log, then start it again or work it yourself.".to_owned(),
        |command| format!("Hand the item to its fallback now, before you review or merge anything: {command}"),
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
