//! The session-end hook. The watchman revives a session that dies mid-shift, but a session the
//! owner ended on purpose stays ended: the host's descriptor names which end reasons are the
//! owner's hand on the door, and only the shift's own session ending writes the marker the
//! watchman stands down on. Inert outside an active shift.

use std::path::Path;

use nightshift_domain::state_kind::StateKind;
use nightshift_infra::clock::plain_now;
use nightshift_infra::lease::{self, Allows, Claimant};
use nightshift_infra::open_calls::Over;
use nightshift_infra::site::Site;
use nightshift_infra::{
    closing, hosts, process, pulse, punch_file, state_dir, subagent_work, usage, write,
};

use super::Hook;

/// The ends after which the host's process lives on, in another conversation or an emptied one.
const GOES_ON: [&str; 2] = ["clear", "resume"];

/// The shift's own conversation ended, whoever ended it: so did its turn, with every call it had
/// under way, and the subagents it handed items to.
fn end_turn(hook: &Hook) {
    let session = hook.input.session_id.as_str();
    let Some(site) = hook
        .workspace()
        .filter(|ws| super::live_or_planning(ws))
        .and_then(|ws| hook.site(&ws))
    else {
        return;
    };
    if !pulse::holds(&site, session) {
        return;
    }
    super::cut_calls(hook, &site, Over::Session);
    super::end_turn(&site, session);
    if !GOES_ON.contains(&hook.input.end_reason.as_str()) {
        subagent_work::session_over(&site, session);
    }
}

pub fn run(hook: &Hook) -> u8 {
    end_turn(hook);
    // A watchman-spawned revival's exit is never the owner's hand on the door.
    if super::revival() {
        return 0;
    }
    let session = hook.input.session_id.as_str();
    let Some(workspace) = hook.workspace() else {
        return 0;
    };
    if !super::live_or_planning(&workspace) {
        return 0;
    }
    if matches!(
        state_dir::kind(&workspace),
        StateKind::Malformed | StateKind::Future
    ) {
        return 0;
    }
    let Some(site) = hook.site(&workspace) else {
        return 0;
    };
    super::note_copy(hook, &site);
    let (Some(punch), Some(armed), Some(ended), Some(record), Some(lease_file), Some(end_file)) = (
        site.path("punch-list"),
        site.path("armed"),
        site.path("ended"),
        site.path("session"),
        site.path("lease"),
        site.path("session-end"),
    ) else {
        return 0;
    };
    if !armed.is_file() || !punch.is_file() || state_dir::is_plain_file(&ended) {
        return 0;
    }
    // A failed count is not zero: an unreadable punch list leaves the shift standing. So does a
    // done shift that lacks what the clock-out gate holds it for.
    if punch_file::count(&punch, ' ').unwrap_or(1) == 0 && !closing::done_shift_held(&site) {
        if ended_with_no_stop(hook) && owns_shift(hook, &site, session, (&record, &lease_file)) {
            crate::watchman::session_ended(&site);
        }
        return 0;
    }
    if !owns_shift(hook, &site, session, (&record, &lease_file)) {
        return 0;
    }
    let Some(reason) = owner_reason(hook) else {
        return 0;
    };
    if let Err(e) = write::marker(
        &end_file,
        &format!("{} · clean session end ({reason})\n", plain_now()),
    ) {
        eprintln!("nightshift: {} was not written: {e}", end_file.display());
        return 0;
    }
    // The session is over while the shift is not: what passes until something works again is a
    // gap nobody spent, recorded so the duration line can list it.
    if let Err(e) = usage::pause(&site, "the session ended and the shift was revived", None) {
        eprintln!("nightshift: the pause was not recorded: {e}");
    }
    0
}

/// Whether `session` owns the shift: by the host's own word when it has one, otherwise by the
/// session `record` and the process lease at `lease_file`.
fn owns_shift(
    hook: &Hook,
    site: &Site,
    session: &str,
    (record, lease_file): (&Path, &Path),
) -> bool {
    if let Some(owner) = hook.adapter.session_end_owner(site, session) {
        return owner;
    }
    if state_dir::is_plain_file(record) {
        let first = std::fs::read_to_string(record).unwrap_or_default();
        let first = first.lines().next().unwrap_or("");
        if !first.is_empty() && session != first {
            return false;
        }
    }
    std::fs::symlink_metadata(lease_file).is_err() || lease_holder(hook, site, session)
}

/// Whether this conversation's process holds the process lease.
fn lease_holder(hook: &Hook, site: &Site, session: &str) -> bool {
    let pid = process::ancestor(hook.host, std::process::id()).unwrap_or_default();
    let start = if pid.is_empty() {
        String::new()
    } else {
        process::start_time(&pid)
    };
    let nonce = std::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default();
    let generation = std::env::var("NIGHTSHIFT_LEASE_GENERATION").unwrap_or_default();
    let who = Claimant {
        session,
        host: hook.host,
        pid: &pid,
        start: &start,
        nonce: &nonce,
        generation: &generation,
    };
    lease::allows(site, &who) == Allows::Yes
}

/// Whether the session ended in a way before which this host runs no stop hook, so nothing has
/// clocked a finished shift out.
fn ended_with_no_stop(hook: &Hook) -> bool {
    hosts::field(hook.host, "END_REASONS_WITHOUT_STOP")
        .unwrap_or_default()
        .split_whitespace()
        .any(|reason| reason == hook.input.end_reason)
}

/// The reason the session ended, when it is one the host counts as the owner's own.
fn owner_reason(hook: &Hook) -> Option<String> {
    let reasons = hosts::field(hook.host, "OWNER_END_REASONS").unwrap_or_default();
    let reason = if hook.input.end_reason.is_empty() {
        hosts::field(hook.host, "END_REASON_DEFAULT").unwrap_or_default()
    } else {
        hook.input.end_reason.clone()
    };
    (reasons == "*" || reasons.split_whitespace().any(|r| r == reason)).then_some(reason)
}
