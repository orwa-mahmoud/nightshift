//! The watchman brought back after it stood down over a blocked worker: the owner answered, and the
//! first tool call of that turn in the shift's own conversation takes the block away and starts one
//! watchman on the same armed shift. The conversation is told, with the exact command when it could
//! not be done.

use nightshift_infra::site::Site;
use nightshift_infra::{fence, lease, shift_log, shift_records, watchman_start, worker_block};

use super::Hook;
use crate::verbs::start_watchman;

/// Whether a worker the runtime started still holds the shift.
fn worker_holds(site: &Site) -> bool {
    lease::load(site).is_some_and(|l| !l.nonce.is_empty() && fence::lease_pid_live(&l))
}

/// Bring the watchman back when this tool call is the first of the owner's turn after a blocked
/// stand-down; what to tell the conversation, empty when there is nothing to do.
pub fn after_block(hook: &Hook, site: &Site, session: &str) -> String {
    let Some(nonce) = worker_block::launch(site) else {
        return String::new();
    };
    let worker = std::env::var_os("NIGHTSHIFT_LEASE_NONCE").is_some_and(|n| !n.is_empty());
    let owners = !worker
        && !super::revival()
        && shift_records::session_host(site) == hook.host
        && nightshift_infra::pulse::owner_ok(site, session);
    if !owners || worker_holds(site) || !watchman_start::wanted(site) {
        return String::new();
    }
    // Of the calls of one turn that run at once, the one that takes the block away goes on.
    let mine = {
        let _held = worker_block::lock(site);
        worker_block::lift(site, &nonce)
    };
    if !mine {
        return String::new();
    }
    match start_watchman::arm(site, hook.host) {
        Ok(said) => {
            shift_log::note(
                site,
                &format!("the owner is back in the shift's conversation — {said}"),
            );
            "nightshift: a watchman watches this shift again, so it is revived if this session stops."
                .to_owned()
        }
        Err(why) => {
            let command = watchman_start::command(site, hook.plugin_root.as_deref());
            shift_log::note(
                site,
                &format!("the watchman could not be brought back: {why}. Run {command}"),
            );
            format!("nightshift: nothing watches this shift, so it is not revived if this session stops: {why}. Bring the watchman back with: {command}")
        }
    }
}
