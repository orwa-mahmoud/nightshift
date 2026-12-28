//! The session-start hook, for a host that fires one with a `source` (Claude Code's
//! `SessionStart`). Only `compact` and `resume` act, and only in the conversation that owns the
//! shift: a `.context-reset` marker for the next clock-out block, so it carries the whole contract
//! again, and one line telling the model to reload the skill, the contract and its receipt.

use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;

use crate::crew::cast;
use crate::crew::subagent_work;
use crate::host::hook_io;
use crate::host::open_calls::Over;
use crate::receipt::receipts;
use crate::shift::active;
use crate::shift::shift_records;
use crate::system::write;

use super::Hook;

pub fn run(hook: &Hook) -> u8 {
    let Some(site) = hook.at_work() else {
        return 0;
    };
    if !site.path("armed").is_some_and(|a| a.holds_file()) {
        return 0;
    }
    if !matches!(hook.input.source.as_str(), "compact" | "resume") {
        return 0;
    }
    let session = &hook.input.session_id;
    let record = shift_records::session_line(&site, 1);
    if record.is_empty() || session.is_empty() || *session != record {
        return 0;
    }
    // A conversation resumed runs in a new process: the calls and subagents of the last one are gone.
    if hook.input.source == "resume" {
        subagent_work::session_over(&site, session);
        super::cut_calls(hook, &site, Over::Session);
    }
    if let Some(reset) = site.path("context-reset") {
        if let Err(e) = write::marker(&reset, "") {
            eprintln!("nightshift: {} was not written: {e}", reset.display());
        }
    }
    let mut line = String::from(
        "nightshift: context was compacted — reload the nightshift skill, the contract of the punch list, and the active receipt under receipts/ before continuing.",
    );
    if let Some(item) = active::item(&site) {
        nightshift_domain::put!(
            line,
            " Receipts: one file per item under {}/; the current item is {item} → {}.md.",
            site.name("receipts"),
            receipts::base(&site, &item, None)
        );
    }
    line.push_str(&cast::reminder(&site));
    Hook::say(&hook_io::context(hook.host, "SessionStart", &line));
    0
}
