//! A worker that ended blocked, as the watchman meets it: the work is looked at once more, since it
//! may have moved after the worker was told to park, or after it was let go. What moved takes the
//! block away and recovery goes on. Agents of the shift still at work are waited for. Only a shift
//! that stands still is left, and then the watchman's pid file goes with the decision, so the
//! owner's next turn finds no watchman and brings one back.

use crate::crew::worker_block::{self, Standing};
use crate::shift::shift_records;
use crate::shift::watchman_start;

use super::host::WatchHost;
use super::watched::Watch;

/// What the block means for this wake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Block {
    /// None, or none any more.
    Clear,
    /// No revival while agents of the shift are at work: they may yet move it.
    Holds,
    /// The shift stands still: the watch ends.
    StandsDown,
}

pub(super) fn look(w: &Watch, h: &dyn WatchHost) -> Block {
    // A lift another process made first leaves the same shift: no block.
    let lift = |nonce: &str| {
        let _ = worker_block::lift(&w.site, nonce);
        Block::Clear
    };
    match worker_block::standing(&w.site) {
        Standing::Clear => Block::Clear,
        Standing::Outdated(nonce) => lift(&nonce),
        Standing::Moved(nonce, what) => {
            w.log(&format!(
                "watchman: new work in {what} since the last worker ended blocked — recovery goes on"
            ));
            lift(&nonce)
        }
        Standing::AgentsAtWork(_) => Block::Holds,
        Standing::Blocked(nonce) => {
            let host = shift_records::session_host(&w.site);
            let limited = crate::host::host_adapter::for_host(&host)
                .is_some_and(|a| a.limit_turn_ended(&w.limit_record(h), false));
            if limited {
                return lift(&nonce);
            }
            stand_down(w, &nonce)
        }
    }
}

/// End the watch of a shift blocked since the launch `nonce`. The block and the pid file are read
/// and let go under the site lock, so an owner's turn that takes the block away either keeps this
/// watchman or finds none.
fn stand_down(w: &Watch, nonce: &str) -> Block {
    {
        let _held = worker_block::lock(&w.site);
        if worker_block::launch(&w.site).as_deref() != Some(nonce) {
            return Block::Clear;
        }
        w.let_go();
    }
    w.note("stand-down", "the last worker ended blocked");
    w.log(&format!(
        "watchman: the last worker ended blocked and parked why — standing down until the owner's next turn in the shift's conversation brings a watchman back, or: {}",
        watchman_start::command(&w.site, Some(&w.root))
    ));
    Block::StandsDown
}
