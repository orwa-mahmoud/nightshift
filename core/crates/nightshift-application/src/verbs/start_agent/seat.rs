//! Who the agent being started is: its host, model and effort, the character it acts as and its
//! skills, from the item's lines, what the command names and the project's defaults.

use nightshift_domain::assignment::Assignment;
use nightshift_domain::assignment_pick::{character_id, Asked};
use nightshift_domain::assignment_places::{Misread, Place, Placed};
use nightshift_domain::assignment_resolve::Found;
use nightshift_domain::plan_records::{HostSeat, RoleSeat};
use nightshift_domain::shift_records::{agent_name, AgentRole, BUILDER};
use nightshift_infra::cast;
use nightshift_infra::site::Site;
use nightshift_infra::{agents, hosts, shift_records};

use super::Opts;
use crate::casting::{self, Casting};

fn worded(v: &str) -> Option<String> {
    Some(v.to_owned()).filter(|v| !v.is_empty())
}

/// The agent the command names, the custom one as a host of its own.
fn asked(o: &Opts) -> Option<HostSeat> {
    let host = worded(&o.host).or_else(|| worded(&o.custom))?;
    Some(HostSeat {
        host,
        model: worded(&o.model),
        effort: worded(&o.effort),
    })
}

fn acts_of(site: &Site, agent: &str) -> Option<Assignment> {
    let words = site.layout().agent_field(agent, cast::ACTS_FIELD)?;
    Assignment::read(&words, &|_| false, &|_| false).ok()
}

/// How many of the shift's Builders are at work as the character `entry` names.
fn at_work(site: &Site, shift: &str, entry: &Placed) -> u64 {
    let prefix = format!("{shift}-{BUILDER}-");
    let count = agents::of(site, shift)
        .into_iter()
        .filter(|name| name.starts_with(&prefix) && agents::busy(site, name))
        .filter(|name| {
            let acts = acts_of(site, name);
            acts.as_ref().and_then(Assignment::character_id) == character_id(entry)
        })
        .count();
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Whether the line at fault is one this agent would have worked by.
fn concerns(misread: &Misread, o: &Opts) -> bool {
    let line = match o.role() {
        AgentRole::Builder => &["Builder", "Builders", "Fallback"][..],
        AgentRole::Review(_) => &["Review"],
        AgentRole::Candidate(_) => &["Candidates", "Builder"],
        AgentRole::Judge(_) => &["Judge"],
    };
    let item = misread.item.as_ref().and_then(|i| i.id.as_deref());
    line.contains(&misread.line) && item.is_none_or(|id| id == o.item)
}

/// Settle who the agent is: `o` gets the host, model and effort it runs on, and the character and
/// skills it works with are taken into the shift. Returns those as the agent's record and the shift
/// log name them, empty when it has neither. A character or a skill that cannot be used is
/// refused, and nothing takes its place.
pub(super) fn settle(site: &Site, o: &mut Opts) -> Result<String, u8> {
    let refuse = |why: &str, repair: &str| super::super::refuse(why, Some(repair));
    let shift = site.selected_shift().unwrap_or_default();
    let (placed, misread) = cast::places(site);
    for line in misread.iter().filter(|m| concerns(m, o)) {
        println!("warn plan {line}; the agent is started without what that line says");
    }
    let unread = |why: String| {
        refuse(
            &format!("character {why}"),
            "fix what it names, then run this again",
        )
    };
    let mut cast_now = Casting::of(site).map_err(unread)?;
    let role = o.role();
    let project = cast::project_seat(
        site,
        if role.reads_only() {
            cast::rules_role(Place::Reviewer)
        } else {
            BUILDER
        },
    );
    let seat = asked(o);
    let before = acts_of(site, &agent_name(&shift, role, &o.item));
    let seat_of = |p: &Placed| {
        cast_now
            .effective(&p.lines, &project)
            .ok()
            .and_then(|who| who.assignment().seat)
    };
    let place = Asked {
        role,
        item: &o.item,
        seat: seat.as_ref(),
        before: before.as_ref(),
        at_work: &|entry| at_work(site, &shift, entry),
        seat_of: &seat_of,
    }
    .pick(&placed);
    let mut lines = place.map_or_default(|p| p.lines.clone());
    let mut who = cast_now.effective(&lines, &project).map_err(unread)?;
    if who.host.is_none() && seat.is_none() {
        // Nobody says: an agent runs on the Coordinator's own host.
        let own: RoleSeat = [
            shift_records::session_host(site),
            String::new(),
            String::new(),
        ];
        who = cast_now.effective(&lines, &own).map_err(unread)?;
    }
    if let Some(line) = seat.and_then(|s| casting::command_line(&s, &who)) {
        lines.insert(0, line);
        who = cast_now.effective(&lines, &project).map_err(unread)?;
    }
    let problems: Vec<String> = who.character_problems().map(ToString::to_string).collect();
    if !problems.is_empty() {
        return Err(refuse(
            &format!("character {}", problems.join("; ")),
            "hand the item to its fallback or work it yourself, and park the line for the owner to change",
        ));
    }
    for note in cast_now.keep(&who).map_err(unread)? {
        println!("warn character-kept {note}");
        nightshift_infra::shift_log::note_once(site, &note);
    }
    let value = |f: &Option<Found<String>>| f.as_ref().map_or_default(|f| f.value.clone());
    let host = value(&who.host);
    if o.custom.is_empty() && o.host.is_empty() && !hosts::known(&host) {
        o.custom = host;
    } else if o.custom.is_empty() {
        o.host = host;
    }
    if o.custom.is_empty() {
        o.model = value(&who.model);
        o.effort = value(&who.effort);
    }
    let acts = cast::acting(&who.assignment());
    Ok(if acts.shapes_its_agent() {
        acts.to_string()
    } else {
        String::new()
    })
}
