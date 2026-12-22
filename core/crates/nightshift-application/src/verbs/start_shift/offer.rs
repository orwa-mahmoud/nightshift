//! Where a start stops to offer a fresh session, and what it refuses first, whatever its owner would
//! answer.

use nightshift_domain::punch::is_open_ended;
use nightshift_domain::shift_choices::Choices;
use nightshift_infra::site::Site;
use nightshift_infra::{hosts, work_target};

use super::branch::{branch_in_place, settings_in_place};
use super::moving::DRY_RUN;
use super::place::until;
use super::{ok, Opts, Run};
use crate::verbs::fresh_session::{ChosenAgent, Measured};
use crate::verbs::start_preflight;

/// The exit status of a start that stopped for its owner's answer, with nothing refused.
const OWNER_CHOOSES: u8 = 3;

/// How big the conversation this start runs in is, when that calls for the offer of a fresh session
/// before the shift of `site` changes: it is above the owner's threshold, and the command does not
/// say yet where the shift starts. The conversation is the one of the host `ns` runs under, whichever
/// host the shift is to work on.
fn outgrown(o: &Opts, site: &Site) -> Option<Measured> {
    if o.background || o.no_offer {
        return None;
    }
    Measured::read(&hosts::env_host(), site, &o.settings).filter(Measured::is_above)
}

/// Stops the start with the offer of a fresh session, and how this command takes each answer after
/// `so_far`, what has become of the shift.
fn offered(r: &Run, size: &Measured, agent: Option<&ChosenAgent>, so_far: &str) -> u8 {
    let works_in =
        work_target::work_target(&r.site).unwrap_or_else(|_| r.site.workspace().to_path_buf());
    let offer = size.offer(agent, &works_in);
    ok(&offer.to_string());
    ok(&format!("next {so_far}: {}", offer.answers()));
    OWNER_CHOOSES
}

/// Refuses, before anything moves, a plan the Start preflight refuses, run without writing. Then
/// stops the start of one it lets through, in a conversation above its owner's threshold, to offer
/// a fresh session on `agent`. An end that has passed, and open-ended work with none, refuse the
/// start whatever the owner would answer, so they are said instead of the offer.
pub(super) fn may_move(probe: &Run, agent: Option<&ChosenAgent>) -> Result<(), u8> {
    let stays = || {
        crate::verbs::refuse(
            "preflight the plan was not started and stays where it waits",
            Some("fix what the preflight named, then run this again"),
        )
    };
    if probe.phase(DRY_RUN).is_none() {
        return Err(stays());
    }
    let Some(size) = outgrown(probe.o, &probe.site) else {
        return Ok(());
    };
    let has_end =
        until(probe.o)?.is_some() || probe.plans_hours(&Choices::of(&probe.snapshot)).is_some();
    if is_open_ended(&probe.snapshot) && !has_end {
        let [refusal, repair] = start_preflight::NO_END;
        crate::verbs::refuse(refusal, Some(repair));
        return Err(stays());
    }
    Err(offered(probe, &size, agent, "the plan has not moved"))
}

/// Stops the start of a shift that is there already, in a conversation above its owner's threshold,
/// to offer a fresh session on `agent`. What the command asks of the shift and it cannot take, a
/// branch, a member's settings or an end that has passed, refuses the start whatever the owner would
/// answer, so it is said instead of the offer. What the preflight refuses is said by the phase that
/// runs once the start goes on.
pub(super) fn may_go_on(r: &Run, agent: Option<&ChosenAgent>) -> Result<(), u8> {
    let Some(size) = outgrown(r.o, &r.site).filter(|_| r.may_start()) else {
        return Ok(());
    };
    if !r.o.branch.is_empty() {
        branch_in_place(r)?;
    }
    settings_in_place(r)?;
    until(r.o)?;
    Err(offered(r, &size, agent, "the shift was not started"))
}
