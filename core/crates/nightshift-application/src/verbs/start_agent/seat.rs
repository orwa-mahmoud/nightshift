//! Who the agent being started is: its host, model and effort, the character it acts as and its
//! skills, from the item's lines, what the command names and the project's defaults.

use crate::crew::agents;
use crate::crew::cast::{
    self, CONNECTION_FIELD, EFFORT_FIELD, HOST_FIELD, MODEL_FIELD, PLACE_FIELD,
};
use crate::crew::review_rounds;
use crate::host::hosts;
use crate::project::site::Site;
use crate::shift::shift_records;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::assignment::Assignment;
use nightshift_domain::assignment_pick::{character_id, words, Asked, Before};
use nightshift_domain::assignment_places::{Misread, Place, Placed};
use nightshift_domain::assignment_resolve::Effective;
use nightshift_domain::shift_records::{agent_name, AgentRole, BUILDER};

use super::options::Opts;
use crate::casting::{self, Casting};

fn worded(v: &str) -> Option<String> {
    Some(v.to_owned()).filter(|v| !v.is_empty())
}

/// The host and the connection `o` came to, with `model` at `effort`.
pub(super) fn named(o: &Opts, model: &str, effort: &str) -> Seat {
    Seat {
        connection: worded(&o.connection),
        ..Seat::legacy(&o.host, Some(model), Some(effort))
    }
}

/// The agent the command names, the custom one as a host of its own.
fn asked(o: &Opts) -> Option<Seat> {
    let host = worded(&o.host).or_else(|| worded(&o.custom))?;
    Some(Seat {
        host,
        connection: worded(&o.connection),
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

/// Who the agent being started is, settled before anything is written.
pub(super) struct Settled {
    who: Effective,
    /// The character it acts as and its skills, as its record and the shift log name them; empty
    /// for neither.
    pub acts: String,
    /// The plan's words its place came from; empty when the plan names nobody for it.
    pub words: String,
}

impl Settled {
    /// Take the character and the skills it works with into the shift.
    pub(super) fn keep(&self, site: &Site) -> Result<(), String> {
        for note in Casting::of(site)?.keep(&self.who)? {
            println!("warn character-kept {note}");
            crate::shift::shift_log::note_once(site, &note);
        }
        Ok(())
    }
}

/// What the agent `name` was given when it was started before, as its record keeps it.
fn given(site: &Site, name: &str) -> Option<Before> {
    let field = |key: &str| site.layout().agent_field(name, key);
    Some(Before {
        seat: Seat {
            host: field(HOST_FIELD)?,
            connection: field(CONNECTION_FIELD),
            model: field(MODEL_FIELD),
            effort: field(EFFORT_FIELD),
        },
        words: field(PLACE_FIELD).unwrap_or_default(),
    })
}

/// The agent whose record says what it was given; for a review, the last one its Reviewer gave.
fn same_agent(site: &Site, shift: &str, o: &Opts, (receipt, reviewer): (&str, usize)) -> String {
    let role = match o.role() {
        AgentRole::Review(_) => AgentRole::Review(
            review_rounds::last_of(site, (shift, &o.item), receipt, reviewer).unwrap_or(1),
        ),
        role => role,
    };
    agent_name(shift, role, &o.item)
}

/// What the Coordinator runs on, which an agent nobody names runs on too.
fn coordinators(site: &Site, casting: &Casting, placed: &[Placed]) -> Result<Seat, String> {
    let main = casting.coordinates_now(placed)?;
    Ok(casting::seat_of(&main)
        .unwrap_or_else(|| Seat::legacy(&shift_records::session_host(site), None, None)))
}

/// Settle who the agent is: `o` gets the host, connection, model and effort it runs on. An agent started again
/// stays what it was given, until the plan's words for its place change or the command names
/// another. A character or a skill that cannot be used is refused, and nothing takes its place. A
/// review is that of the Reviewer `reviewer`, of the item whose receipt is `receipt`.
pub(super) fn settle(
    site: &Site,
    o: &mut Opts,
    (receipt, reviewer): (&str, usize),
) -> Result<Settled, u8> {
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
    let cast_now = Casting::of(site).map_err(unread)?;
    let role = o.role();
    let project = cast::project_seat(
        site,
        if role.reads_only() {
            cast::rules_role(Place::Reviewer(reviewer))
        } else {
            BUILDER
        },
    );
    let seat = asked(o);
    let before = given(site, &same_agent(site, &shift, o, (receipt, reviewer)));
    let seat_of = |p: &Placed| {
        cast_now
            .effective(&p.lines, &project)
            .ok()
            .and_then(|who| who.assignment().seat)
    };
    let asks = Asked {
        role,
        reviewer,
        item: &o.item,
        seat: seat.as_ref(),
        before: before.as_ref(),
        at_work: &|entry| at_work(site, &shift, entry),
        seat_of: &seat_of,
    };
    let place = asks.pick(&placed);
    let words = place.map_or_default(words);
    let mut lines = place.map_or_default(|p| p.lines.clone());
    let own = coordinators(site, &cast_now, &placed).map_err(unread)?;
    let first = cast_now
        .settled(&lines, &project, seat.is_none().then_some(&own))
        .map_err(unread)?;
    let mut who = first.who;
    lines = first.lines;
    // The place may be the same and the command name another agent for it.
    let stays = before
        .as_ref()
        .filter(|b| b.words == words && asks.goes_on(b));
    let base = match &stays {
        Some(before) => Some(before.seat.clone()),
        None => casting::seat_of(&who),
    };
    let runs_on = runs_on(o, seat, base);
    if let Some(seat) = &runs_on {
        lines.insert(0, casting::says(seat.clone()));
        who = cast_now.effective(&lines, &project).map_err(unread)?;
    }
    let problems: Vec<String> = who.character_problems().map(ToString::to_string).collect();
    if !problems.is_empty() {
        return Err(refuse(
            &format!("character {}", problems.join("; ")),
            "hand the item to its fallback or work it yourself, and park the line for the owner to change",
        ));
    }
    // What it was given stays to the letter; a new agent also gets what its character prefers.
    let runs_on = if stays.is_some() {
        runs_on
    } else {
        casting::seat_of(&who)
    };
    if let Some(seat) = runs_on {
        take(o, seat)?;
    }
    let acts = cast::acting(&who.assignment());
    Ok(Settled {
        acts: if acts.shapes_its_agent() {
            acts.to_string()
        } else {
            String::new()
        },
        who,
        words,
    })
}

/// What the agent runs on: `asked`, what the command names, over `base`, what it was given or its
/// place says. A model or an effort named alone goes over the host of `base`.
fn runs_on(o: &Opts, asked: Option<Seat>, base: Option<Seat>) -> Option<Seat> {
    let names_a_part = !o.model.is_empty() || !o.effort.is_empty();
    let asked = asked.or_else(|| {
        base.as_ref().filter(|_| names_a_part).map(|base| Seat {
            host: base.host.clone(),
            connection: base.connection.clone(),
            model: worded(&o.model),
            effort: worded(&o.effort),
        })
    });
    match (asked, base) {
        (Some(asked), Some(base)) => Some(casting::over(&asked, &base)),
        (asked, base) => asked.or(base),
    }
}

/// Put the agent `seat` names in `o`: a host, or a custom agent, which takes no model or effort.
fn take(o: &mut Opts, seat: Seat) -> Result<(), u8> {
    if o.custom.is_empty() && (!o.host.is_empty() || hosts::known(&seat.host)) {
        o.host = seat.host;
        o.connection = seat.connection.unwrap_or_default();
        o.model = seat.model.unwrap_or_default();
        o.effort = seat.effort.unwrap_or_default();
        return Ok(());
    }
    o.custom = seat.host;
    super::options::check_custom(o)
}
