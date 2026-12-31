//! Where a start stops to offer a fresh session, and what it refuses first, whatever its owner would
//! answer.

use crate::checkout::work_target;
use crate::host::hosts;
use crate::project::site::Site;
use crate::rules::verdicts::Verdicts;
use crate::shift::deadline;
use crate::system::clock;
use nightshift_domain::punch::is_open_ended;

use super::background::not_started;
use super::branch::{branch_in_place, settings_in_place};
use super::moving::DRY_RUN;
use super::place::{list_in_place, until};
use super::{ok, Run};
use crate::verbs::fresh_offer::{self, Shown};
use crate::verbs::fresh_session::{ChosenAgent, Measured};
use crate::verbs::start_preflight;

/// The exit status of a start that stopped for its owner's answer, with nothing refused.
const OWNER_CHOOSES: u8 = 3;

/// How big the conversation this start runs in is, when that calls for the offer of a fresh session
/// before the shift of `r` changes: it is above the owner's threshold, and the command does not say
/// yet where the shift starts. The conversation is the one of the host `ns` runs under, whichever
/// host the shift is to work on.
fn outgrown(r: &Run) -> Option<Measured> {
    if r.o.background || r.o.for_later || fresh_offer::revival() {
        return None;
    }
    let host = hosts::env_host();
    if stayed_here(r, &host) {
        return None;
    }
    if r.o.no_offer && !holds_here(&host) {
        return None;
    }
    Measured::read(&host, &r.as_started()).filter(Measured::is_above)
}

/// Whether this conversation's hooks hold the owner to the offer, so `--no-offer` counts only
/// after they saw it.
fn holds_here(host: &str) -> bool {
    fresh_offer::holds(host)
}

/// Whether the owner already sent Start again in this conversation, so the start stays here.
fn stayed_here(r: &Run, host: &str) -> bool {
    if !holds_here(host) {
        return false;
    }
    let Some(id) = fresh_offer::conversation_of(host) else {
        return false;
    };
    fresh_offer::shown(&r.site, &id) == Shown::Stay
}

/// Refuses a start in a conversation that has the offer and has not stayed, when this host's
/// hooks hold the owner to that offer.
fn may_answer(r: &Run) -> Result<(), u8> {
    let host = hosts::env_host();
    if r.o.background || r.o.for_later || fresh_offer::revival() || !holds_here(&host) {
        return Ok(());
    }
    let Some(id) = fresh_offer::conversation_of(&host) else {
        return Ok(());
    };
    match fresh_offer::shown(&r.site, &id) {
        Shown::Offered => Err(fresh_offer::refuse_until_stay()),
        Shown::None | Shown::Stay => Ok(()),
    }
}

/// Stops the start with the offer of a fresh session, and how this command takes each answer after
/// `so_far`, what has become of the shift. `checked` are the sites `--background` asks before the
/// shift of `r` moves, if any, whether its agent can be started; it asks once more as it starts the
/// worker. Refuses a start whose agent has nothing to offer: one on another host that cannot be
/// started there.
fn offered(
    r: &Run,
    checked: &[Site],
    size: &Measured,
    agent: Option<&ChosenAgent>,
    so_far: &str,
) -> u8 {
    let works_in =
        work_target::work_target(&r.site).unwrap_or_else(|_| r.site.workspace().to_path_buf());
    let checked = [checked, &[r.as_started()]].concat();
    let offer = match size.offer(&checked, agent, &works_in) {
        Ok(offer) => offer,
        Err(none) => {
            return crate::verbs::refuse(
                &format!("worker {}", none.why),
                Some(&format!("{}, then run this again; {so_far}", none.repair)),
            )
        }
    };
    ok(&offer.to_string());
    ok(&format!("next {so_far}: {}", offer.answers()));
    let host = hosts::env_host();
    if holds_here(&host) {
        if let Some(id) = fresh_offer::conversation_of(&host) {
            let paste = fresh_offer::kept_paste(&r.site, &id).unwrap_or_else(|| {
                let start = hosts::typed_skill(&host, "start");
                if r.o.plan.is_empty() {
                    format!("{start} {}", r.o.shift)
                } else {
                    format!("{start} {}", r.o.plan)
                }
            });
            fresh_offer::record_offered(&r.site, &id, &paste);
        }
    }
    OWNER_CHOOSES
}

/// Whether the shift of `r` keeps an end on record once this start goes on: one still to come, or,
/// for a shift the start does not pick up where it was left (`picked_up`), the one its policy holds,
/// which the start leaves as it is.
fn keeps_an_end(r: &Run, picked_up: bool) -> bool {
    let now = clock::epoch_now();
    deadline::in_file(&r.site).is_some_and(|at| at > now)
        || deadline::in_policy(&r.site).is_some_and(|at| at > now || !picked_up)
}

/// Says, in the words of the preflight that refuses it once this start goes on, that the open-ended
/// work of `r` would have no end then: none on the command, none in its plan, and none it keeps on
/// record. A shift the start picks up is told first of the end that passed and, once worked, how its
/// owner gives it a new one; the readings of any other are set aside. False when the work has an
/// end, or needs none.
fn says_no_end(r: &Run) -> Result<bool, u8> {
    let given = until(r.o)?.is_some() || r.plans_hours(&r.plans_choices()).is_some();
    let picked_up = start_preflight::picks_up(&r.site);
    if given || !is_open_ended(&r.snapshot) || keeps_an_end(r, picked_up) {
        return Ok(false);
    }
    let mut v = Verdicts::default();
    let passed = deadline::in_force(&r.site).filter(|at| *at <= clock::epoch_now());
    if let Some(at) = passed.filter(|_| picked_up) {
        v.warn(&start_preflight::passed_deadline(at));
    }
    let worked = picked_up
        .then(|| start_preflight::worked_shift(&r.site))
        .flatten();
    start_preflight::no_end(&mut v, worked.as_deref());
    Ok(true)
}

/// Refuses, before anything moves, a plan the Start preflight refuses, run without writing. Then
/// stops the start of one it lets through, in a conversation above its owner's threshold, to offer
/// a fresh session on `agent`. An end that has passed, and open-ended work with none, refuse the
/// start whatever the owner would answer, so they are said instead of the offer.
pub(super) fn may_move(probe: &Run, unmoved: &Site, agent: Option<&ChosenAgent>) -> Result<(), u8> {
    let stays = || {
        crate::verbs::refuse(
            "preflight the plan was not started and stays where it waits",
            Some("fix what the preflight named, then run this again"),
        )
    };
    if probe.phase(DRY_RUN).is_none() {
        return Err(stays());
    }
    may_answer(probe)?;
    let Some(size) = outgrown(probe) else {
        return Ok(());
    };
    if says_no_end(probe)? {
        return Err(stays());
    }
    Err(offered(
        probe,
        std::slice::from_ref(unmoved),
        &size,
        agent,
        "the plan has not moved",
    ))
}

/// Stops the start of a shift that is there already, in a conversation above its owner's threshold,
/// to offer a fresh session on `agent`. What the command asks of the shift and it cannot take, a
/// branch, a member's settings or an end that has passed, refuses the start whatever the owner would
/// answer, so it is said instead of the offer, and so are a list that is not this plan's and
/// open-ended work that would have no end, in the order the start meets them once it goes on. What
/// else the preflight refuses is said by the phase that runs once the start goes on.
pub(super) fn may_go_on(r: &Run, agent: Option<&ChosenAgent>) -> Result<(), u8> {
    may_answer(r)?;
    let Some(size) = outgrown(r).filter(|_| r.may_start()) else {
        return Ok(());
    };
    if !r.o.branch.is_empty() {
        branch_in_place(r)?;
    }
    settings_in_place(r)?;
    list_in_place(r)?;
    if says_no_end(r)? {
        return Err(not_started());
    }
    Err(offered(r, &[], &size, agent, "the shift was not started"))
}
