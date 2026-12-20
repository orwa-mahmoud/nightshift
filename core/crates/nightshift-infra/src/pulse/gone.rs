//! What the coordinator is told when an agent's process is gone before its item was done: it cannot
//! see a process end, and until it looks, nobody works the item.

use crate::agents::{self, Gone};
use crate::site::Site;
use nightshift_domain::agent_line;

fn line(site: &Site, punch: &str, gone: &Gone) -> String {
    let Gone { agent, item } = gone;
    let host = agents::worker_result(site, agent, "host").unwrap_or_default();
    let after = agents::taken_over_by(punch, item, &host).map_or_else(
        || "The item names nobody to take over: read the worker-output.log in its folder, then start the agent again or work the item yourself.".to_owned(),
        |command| format!("Hand the item to its fallback now, before you review or merge anything: {command}"),
    );
    format!(
        "{} is gone: its process ended before the item was done. {after}",
        agent_line::title(agent)
    )
}

/// A line for each agent of the shift whose process is gone, said once: the shift log then has it.
pub(super) fn notice(site: &Site) -> String {
    let Some(run) = site.selected_shift() else {
        return String::new();
    };
    let read = |key: &str| {
        site.path(key)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default()
    };
    let gone = agents::gone_unsaid(site, &run, &read("shift-log"));
    if gone.is_empty() {
        return String::new();
    }
    let punch = read("punch-list");
    gone.iter()
        .map(|(agent, said)| {
            crate::shift_log::note_stamped(site, said);
            line(site, &punch, agent)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
