//! The watchman of a shift: whether one watches, and arming or ending it.

use std::path::Path;

use nightshift_domain::shift_records::ShiftState;
use nightshift_infra::said::Said;
use nightshift_infra::site::Site;
use nightshift_infra::watchman_start::NothingToWatch;
use serde_json::Value;

use super::{args, connection_of, object, Invalid};
use crate::app::shifts::{Role, Shift};
use crate::app::verbs;
use crate::app::verbs::VerbError;
use crate::verbs::start_watchman;

/// A request to arm a shift's watchman, checked: the provider connection a revived agent runs
/// on; an empty body is the one the shift was started on.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_watch(body: Option<&Value>) -> Result<Option<String>, Invalid> {
    let Some(body) = body.filter(|b| !b.is_null()) else {
        return Ok(None);
    };
    connection_of(&object(body, &["connection"])?)
}

/// How the running `shift` is watched, by the contract's word; `None` for any other shift, and while
/// a Start is still on its way to arming its watchman.
#[must_use]
pub fn watch_state(project: &Path, shift: &Shift) -> Option<&'static str> {
    if shift.role != Role::Shift || shift.state != ShiftState::Armed {
        return None;
    }
    let site = nightshift_infra::site::Site::open(project, None)
        .ok()?
        .for_shift(&shift.live_name);
    let state = if nightshift_infra::watchman_start::watching(&site).at_work() {
        "watched"
    } else if nightshift_infra::watchman_start::turned_off(&site) {
        "off"
    } else if nightshift_infra::starting::under_way(&site) {
        return None;
    } else {
        "unwatched"
    };
    Some(crate::app::contract::value("SHIFT_WATCH", state))
}

/// The watchman of the running `shift`: the host whose sessions it starts again, which is the one
/// that works the shift, and how many minutes pass between its looks. `None` when nothing watches.
#[must_use]
pub fn watchman_of(project: &Path, shift: &Shift) -> Option<(String, u64)> {
    if shift.role != Role::Shift || shift.state != ShiftState::Armed {
        return None;
    }
    let site = Site::open(project, None).ok()?.for_shift(&shift.live_name);
    if !nightshift_infra::watchman_start::watching(&site).at_work() {
        return None;
    }
    let host = nightshift_infra::shift_records::recorded_host(&site)?;
    let minutes = nightshift_infra::shift_end::rule(&site, "watchMinutes", "NIGHTSHIFT_WATCH");
    Some((host, minutes.parse().ok()?))
}

/// Whether the runtime state of a live `shift` is damaged, so that only Reset takes it further.
#[must_use]
pub fn damaged(project: &Path, shift: &Shift) -> bool {
    shift.role == Role::Shift
        && !shift.live_name.is_empty()
        && Site::open(project, None)
            .is_ok_and(|s| nightshift_infra::stuck_state::damaged(&s.for_shift(&shift.live_name)))
}

/// Since when the running `shift` is at work in the background because the watchman brought its
/// stopped conversation back; `None` when it is not.
#[must_use]
pub fn brought_back(project: &Path, shift: &Shift) -> Option<i64> {
    if shift.role != Role::Shift || shift.state != ShiftState::Armed {
        return None;
    }
    let site = Site::open(project, None).ok()?.for_shift(&shift.live_name);
    nightshift_infra::handover::in_background(&site)
        .filter(nightshift_infra::handover::is_revival)?;
    let since = std::fs::metadata(site.path("lease")?)
        .and_then(|m| m.modified())
        .ok()?;
    since
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
}

/// Why the watchman of a shift did not arm when the app was asked to start it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotArmed {
    /// The shift has nothing to watch, or its watchman did not begin to watch.
    Because(Said),
    /// The verb that starts it did not run, or refused.
    Verb(VerbError),
}

/// Arm the watchman of the running `shift`, on the host that works it.
///
/// # Errors
/// No plugin copy serves that host, the shift has nothing to watch, or the watchman did not arm.
pub fn arm_watchman(
    project: &Path,
    shift: &Shift,
    connection: Option<&str>,
) -> Result<(), NotArmed> {
    let nothing = |why: NothingToWatch| NotArmed::Because(why.said());
    if shift.role != Role::Shift || shift.state != ShiftState::Armed {
        return Err(nothing(NothingToWatch::NotRunning));
    }
    let site = Site::open(project, None)
        .map_err(|e| nothing(NothingToWatch::Unreadable(e.to_string())))?
        .for_shift(&shift.live_name);
    if nightshift_infra::watchman_start::turned_off(&site) {
        return Err(nothing(NothingToWatch::TurnedOff));
    }
    let Some(host) = nightshift_infra::shift_records::recorded_host(&site) else {
        return Err(nothing(NothingToWatch::NobodyWorks));
    };
    // The shift's own record names the connection it was started on; a request may name another.
    let mut env = match connection {
        Some(named) => crate::app::agents::worker_environment(&host, Some(named)),
        None => Ok(Vec::new()),
    }
    .map_err(|why| NotArmed::Because(start_watchman::not_armed(why)))?;
    env.push(("NIGHTSHIFT_SHIFT".to_owned(), shift.live_name.clone()));
    let path = project.to_string_lossy();
    let a = args(&["start-watchman", "--project", &path, "--host", &host]);
    verbs::run_accepted_for(&host, project, &a, &env, |c| c == 0)
        .map(drop)
        .map_err(|e| match e {
            VerbError::Refused { stderr, .. } if verbs::reason(&stderr).is_none() => {
                let why = start_watchman::why_not_armed(&stderr);
                NotArmed::Because(start_watchman::not_armed(why))
            }
            other => NotArmed::Verb(other),
        })
}
