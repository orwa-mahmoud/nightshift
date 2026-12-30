//! `ns see-off`: sees the agents of a stopped shift off. It waits until the command each runs has
//! finished, ends the ones that do not end by themselves, and closes their records. `ns stop-shift`
//! and the clock-out start it in the background while an agent they stopped still works.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use crate::crew::{agents, resources};
use crate::host::turn;
use crate::planning::starting;
use crate::project::site::Site;
use crate::shift::control;
use crate::shift::fence::{self, Occupant};
use crate::shift::leaving::{self, LOOKS_EVERY, TURN_ENDS_WITHIN};
use crate::system::clock;
use crate::system::fs::OnDisk as _;
use crate::system::lock::{PidLock, LONG_WAIT};
use nightshift_domain::agent_line;

/// Since when each agent told to stop runs no command.
type Idle = BTreeMap<String, Instant>;

/// Wait until everyone Nightshift started for the shift `site` selects has left. An agent told to
/// stop is ended once no command of it runs and its turn did not end by itself.
fn wait_for_all(site: &Site) {
    let shift = site.selected_shift().unwrap_or_default();
    let mut idle: Idle = Idle::new();
    loop {
        let mut waits = false;
        for agent in agents::of(site, &shift) {
            let one = site.for_shift(&agent);
            if one.is_live() && stopped(&one) {
                waits |= !leaves(site, &agent, &mut idle);
            }
        }
        waits |= stopped(site) && !coordinator_leaves(site, &mut idle);
        if !waits {
            break;
        }
        clock::sleep(LOOKS_EVERY);
    }
    if fence::site_paused(site) && leaving::staying(site).is_empty() {
        if let Err(why) = resources::release_all(site, &shift) {
            eprintln!("ns: {why}");
        }
    }
}

/// Ends the process of `agent`, by force when it does not go; whether it is gone.
fn ended(site: &Site, agent: &str) -> bool {
    control::end_agent_now(site, agent, control::STOPPED_BY_OWNER).is_ok()
}

fn stopped(site: &Site) -> bool {
    site.path("stop").is_some_and(|stop| stop.is_there())
}

/// Whether the worker `name`, whose records `site` selects, had its time to end by itself.
fn had_its_time(site: &Site, name: &str, idle: &mut Idle) -> bool {
    if leaving::running(site).is_some() {
        idle.remove(name);
        return false;
    }
    let since = *idle.entry(name.to_owned()).or_insert_with(clock::instant);
    !leaving::tells_its_calls(site) || clock::since(since) >= TURN_ENDS_WITHIN
}

/// Whether the stopped agent `agent` is gone, with its records closed; one that had its time is
/// ended first.
fn leaves(site: &Site, agent: &str, idle: &mut Idle) -> bool {
    let one = site.for_shift(agent);
    if agents::running(site, agent) {
        if !had_its_time(&one, agent, idle) {
            return false;
        }
        if !ended(site, agent) {
            return false;
        }
    }
    let _held = one
        .path("lock")
        .and_then(|lock| PidLock::acquire(&lock, LONG_WAIT));
    // It may have clocked out itself meanwhile.
    if !one.is_live() {
        return true;
    }
    let reason = one
        .path("stop")
        .and_then(|stop| crate::system::fs::read_to_string(stop).ok())
        .and_then(|text| text.lines().next().map(str::to_owned))
        .unwrap_or_default();
    let reason = reason.split(" · ").next().unwrap_or_default();
    match control::agent_close(site, agent) {
        Ok(()) => control::log_agent(site, agent, "stopped", reason),
        Err(e) => eprintln!("ns: {} was not closed: {e}", agent_line::words(agent)),
    }
    true
}

/// Whether the background Coordinator of the stopped shift is gone and the shift clocked out. A
/// conversation a person opened is theirs, and clocks out as its turn ends.
fn coordinator_leaves(site: &Site, idle: &mut Idle) -> bool {
    match fence::occupant(site) {
        Some(Occupant::Worker(pid)) => {
            if had_its_time(site, "", idle) && !control::end_process(&pid) {
                eprintln!("ns: worker {pid} of the stopped shift did not end");
            }
            false
        }
        Some(_) => true,
        None => clocked_out(site),
    }
}

/// Clock the stopped shift out, once no Start of it is under way: one that began meanwhile has the
/// shift, and nothing of it is ended. `false` while a Start still prepares it.
fn clocked_out(site: &Site) -> bool {
    let Ok(_start) = starting::hold(site) else {
        return false;
    };
    let is_left = stopped(site) && site.is_live() && fence::occupant(site).is_none();
    if is_left && turn::unattended(site) {
        super::stop_shift::end_unattended(site);
    }
    true
}

/// `ns see-off <workspace> <shift>`.
pub fn run(args: &[String]) -> u8 {
    let [workspace, shift] = args else {
        eprintln!("see-off: usage: ns see-off <workspace> <shift>");
        return 2;
    };
    match Site::open(Path::new(workspace), Some(shift.clone())) {
        Ok(site) => {
            wait_for_all(&site);
            0
        }
        Err(e) => {
            eprintln!("see-off: the site at {workspace} did not open: {e}");
            1
        }
    }
}
