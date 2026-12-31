//! What a fresh session is told when it takes over a shift: which shift it is, where it works, the
//! item in hand and the records to read first. It is made only from the shift's own files and is
//! the same few lines however long the earlier conversation was. Nothing of that conversation
//! is carried: no session id, no transcript, no summary of it.

use std::fmt::Write as _;

use nightshift_domain::agent_line;
use nightshift_domain::punch::{self, Item};

use crate::crew::agents;
use crate::project::site::Site;

/// The line the brief opens with, so a reader, and a test, can tell where it starts.
pub const OPENS: &str = "Handoff from the shift's records:";

/// The shift's agents on the items `open`, named by role and item: those at work, then the others.
/// The Coordinator's own subagents end with its session, so none of them is at work for the one
/// that takes over.
fn on_items(site: &Site, open: &[Item]) -> (String, String) {
    let shift = site.selected_shift().unwrap_or_default();
    let mut agents = agents::of(site, &shift);
    agents.retain(|agent| {
        let item = site.layout().agent_field(agent, "item");
        open.iter().any(|i| item.as_ref() == Some(&i.id))
    });
    let (at_work, ended): (Vec<String>, Vec<String>) = agents
        .into_iter()
        .partition(|a| agents::subagent(site, a).is_none() && agents::running(site, a));
    let named = |agents: &[String]| {
        let words: Vec<String> = agents.iter().map(|a| agent_line::words(a)).collect();
        words.join(", ")
    };
    (named(&at_work), named(&ended))
}

/// The brief for the site's shift. A record the layout does not keep is left out.
#[must_use]
pub fn brief(site: &Site) -> String {
    let shown = |key: &str| site.path(key).map(|p| p.display().to_string());
    let run = site.selected_shift().unwrap_or_default();
    let mut out = format!("{OPENS}\n");
    let _ = writeln!(
        out,
        "- Shift: {} of the project at {}.",
        if run.is_empty() { "the shift" } else { &run },
        site.workspace().display()
    );
    if let Ok(target) = crate::checkout::work_target::work_target(site) {
        let _ = writeln!(
            out,
            "- Work in: {} (the work already there is this shift's; keep it).",
            target.display()
        );
    }
    let punch = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .unwrap_or_default();
    match (shown("punch-list"), shown("shift-items")) {
        (Some(contract), Some(items)) => {
            let _ = writeln!(
                out,
                "- Punch list: the contract is {contract}, and each item is a file of its own in {items}"
            );
        }
        (Some(list), None) => {
            let _ = writeln!(
                out,
                "- Punch list, with the contract above its items: {list}"
            );
        }
        (None, _) => {}
    }
    let open: Vec<_> = punch::items(&punch)
        .into_iter()
        .enumerate()
        .filter(|(nth, i)| punch::item_is_open_work(&punch, *nth, i))
        .map(|(_, i)| i)
        .collect();
    let in_hand =
        crate::shift::active::item(site).and_then(|label| open.iter().find(|i| i.label == label));
    if let Some(item) = in_hand {
        let receipt = crate::receipt::receipts::path(
            site,
            &item.label,
            (!item.id.is_empty()).then_some(item.id.as_str()),
        );
        let _ = writeln!(
            out,
            "- Item in hand: {} Its receipt, with the progress so far and what is left: {}",
            item.label,
            receipt.display()
        );
    }
    let (at_work, ended) = on_items(site, &open);
    if !at_work.is_empty() {
        let _ = writeln!(
            out,
            "- At work already: {at_work}. Leave their items to them, and wait for them with `ns wait-agents`."
        );
    }
    if !ended.is_empty() {
        let _ = writeln!(
            out,
            "- No longer at work, with the item still open: {ended}. Look at the receipt and the branch of each before its item is worked again."
        );
    }
    if let Some(left) = crate::shift::closing::left_to_write(site) {
        let _ = writeln!(out, "- What still holds the shift: {}", left.trim_end());
    }
    if let Some(rules) = shown("rules") {
        let _ = writeln!(out, "- Rules: {rules}");
    }
    if let Some(messages) = shown("messages") {
        let _ = writeln!(
            out,
            "- The owner's messages, to honour before anything else: {messages}"
        );
    }
    if let Some(parked) = shown("parked") {
        let _ = writeln!(out, "- The shift's decisions, those the person made in the chat among them: {parked}. Read the ones that are answered, and follow them.");
    }
    out.push_str(
        "Read the contract and the gates, the item in hand and its receipt first, then check the work in the folder against the receipt before changing anything: the last session may have stopped mid-edit, and a step whose result you cannot see is checked where it lands before it is done again. Open a finished receipt, a log, another shift or an agent's records only when the next step needs it. The earlier conversation is not part of this handoff and is not needed to carry on; if one specific question is left that the records cannot answer, `ns recall --find \"<words>\"` returns a short excerpt of this shift's earlier session, when this computer still has it.",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::OPENS;

    #[test]
    fn the_brief_opens_with_its_own_line() {
        assert!(OPENS.ends_with(':'));
    }
}
