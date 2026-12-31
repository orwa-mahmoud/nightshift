//! The hook of a host that says when it is about to shorten a conversation, and nothing once it has. The
//! conversation that works the shift is given its contract and gates again with its next step.

use crate::host::pulse;

use super::Hook;

pub fn run(hook: &Hook) -> u8 {
    if let Some(site) = hook.at_work() {
        if pulse::owner_ok(&site, &hook.input.session_id) {
            super::shortened(&site);
        }
    }
    0
}
