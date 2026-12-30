//! The watchman set right from a hook of the shift's own conversation, which its agent runs outside
//! the sandbox it holds commands in. After a watchman stood down over a blocked worker and the owner
//! answered, the first tool call of that turn takes the block away and starts one watchman on the
//! same armed shift. After a command inside the sandbox started one, which cannot bring the agent
//! back from there, the next call starts one outside in its place. The conversation is told, with
//! the exact command when it could not be done.

use crate::crew::worker_block;
use crate::host::hosts;
use crate::project::site::Site;
use crate::shift::fence;
use crate::shift::lease;
use crate::shift::shift_log;
use crate::shift::shift_records;
use crate::shift::watchman_start;

use super::Hook;
use crate::verbs::start_watchman;

/// Whether a worker the runtime started still holds the shift.
fn worker_holds(site: &Site) -> bool {
    lease::load(site).is_some_and(|l| !l.nonce.is_empty() && fence::lease_pid_live(&l))
}

/// Whether the hook fired in the shift's own conversation.
fn own(hook: &Hook, site: &Site, session: &str) -> bool {
    shift_records::session_host(site) == hook.host && crate::host::pulse::owner_ok(site, session)
}

/// Bring the watchman back when this tool call is the first of the owner's turn after a blocked
/// stand-down; what to tell the conversation, empty when there is nothing to do.
pub fn after_block(hook: &Hook, site: &Site, session: &str) -> String {
    let Some(nonce) = worker_block::launch(site) else {
        return String::new();
    };
    let worker =
        crate::system::env::var_os("NIGHTSHIFT_LEASE_NONCE").is_some_and(|n| !n.is_empty());
    let owners = !worker && !super::revival() && own(hook, site, session);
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
    arm(
        hook,
        site,
        "the owner is back in the shift's conversation",
        "a watchman watches this shift again, so it is revived if this session stops.",
    )
}

/// Start a watchman outside the sandbox when the one on record runs inside it; what to tell the
/// conversation, empty when there is nothing to do.
pub fn out_of_sandbox(hook: &Hook, site: &Site, session: &str) -> String {
    let penned = site
        .path("watchman")
        .is_some_and(|file| watchman_start::penned(&file).is_some());
    if !penned
        || hosts::sandbox().is_some()
        || !own(hook, site, session)
        || !watchman_start::wanted(site)
    {
        return String::new();
    }
    arm(
        hook,
        site,
        "the watchman was started inside the agent's sandbox and moves outside it",
        "the watchman runs outside the sandbox now, so this shift is revived if this session stops. What start-watchman warned of no longer holds.",
    )
}

/// Start the shift's watchman, logged as `why`; what to tell the conversation: `done`, or that
/// nothing watches the shift and the command that brings its watchman back.
fn arm(hook: &Hook, site: &Site, why: &str, done: &str) -> String {
    match start_watchman::arm(site, hook.host) {
        Ok(said) => {
            shift_log::note(site, &format!("{why} — {said}"));
            format!("nightshift: {done}")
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
