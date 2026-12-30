//! What the coordinator is told when an agent's process is gone before its item was done: it cannot
//! see a process end, and until it looks, nobody works the item.

use crate::crew::agents::{self, Gone};
use crate::project::site::Site;
use nightshift_domain::agent_line;

fn line(site: &Site, punch: &str, gone: &Gone) -> String {
    let Gone { agent, item } = gone;
    let after = agents::taken_over_by(punch, item, &agents::seat(site, agent)).map_or_else(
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
    let gone = agents::gone_unsaid(site, &run, &crate::shift::shift_log::text(site));
    if gone.is_empty() {
        return String::new();
    }
    let punch = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .unwrap_or_default();
    gone.iter()
        .map(|(agent, said)| {
            crate::shift::shift_log::note_stamped(site, said);
            line(site, &punch, agent)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
