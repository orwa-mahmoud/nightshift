//! The agent a start runs on: what the command names over what the plan says.

use std::path::PathBuf;

use crate::crew::cast;
use crate::crew::worker::CONNECTION_ENV;
use crate::host::accounts;
use crate::host::hosts;
use crate::planning::plans;
use crate::project::site::Site;
use crate::shift::shift_records;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::assignment::Assignment;
use nightshift_domain::assignment_places::{Misread, Place, Placed};
use nightshift_domain::assignment_resolve::Origin;

use super::find::{find, live_copies, live_shift};
use super::moving::{asked, unread};
use super::{ok, opening, usage_error, warn, Opts};
use crate::casting::{over, Casting};
use crate::verbs::fresh_session::{ChosenAgent, ChosenBy};
use crate::verbs::start_agent::CHOICE_REPAIR;

/// The punch list the start is about, and the site that keeps its characters: the waiting plan's,
/// or the started shift's own.
fn named_list(site: &Site, o: &Opts) -> Option<(Site, String)> {
    let read = |file: PathBuf| crate::shift::punch_file::read(&file).ok();
    if let Some(text) = plans::list_of(site, &o.plan).and_then(read) {
        return Some((site.for_shift(""), text));
    }
    let shift = if o.shift.is_empty() {
        plans::started(site, &o.plan).or_else(|| {
            Some(live_copies(site, &o.plan))
                .filter(|c| c.len() == 1)?
                .pop()
        })?
    } else {
        live_shift(site, &o.shift)?
    };
    let own = site.for_shift(&shift);
    let text = own.path("punch-list").and_then(read)?;
    Some((own, text))
}

/// The agent `o` came to, as `by` chose it, beside the conversation of the host `ns` runs under.
fn chosen_agent(by: ChosenBy, o: &Opts) -> Option<ChosenAgent> {
    ChosenAgent::on(asked(o), by, &hosts::env_host())
}

/// The agent a shift goes on with when nobody names another now: `said`, the one its list names, else
/// `ran`, the one that worked it. A list that names a host alone leaves that host the model and the
/// effort it worked on.
pub(crate) fn goes_on_with(said: Option<Seat>, ran: Option<Seat>) -> Option<Seat> {
    match (said, ran) {
        (Some(said), Some(ran))
            if said.model.is_none()
                && said.effort.is_none()
                && said.host == ran.host
                && (said.connection.is_none() || said.connection == ran.connection) =>
        {
            Some(ran)
        }
        (said, ran) => said.or(ran),
    }
}

/// The start with the agent it runs on, the model and the effort the command names checked by what
/// that agent's host listed. Without a background worker nothing takes them, which is said. With it,
/// that agent and what chose it.
pub(super) fn chosen(o: Opts) -> Result<(Opts, Option<ChosenAgent>), u8> {
    let names_model = !o.model.is_empty() || !o.effort.is_empty();
    let (mut o, agent) = with_main(o)?;
    if o.background {
        connects(&mut o)?;
    }
    if !o.background && (names_model || !o.extra.is_empty()) {
        warn("worker --model, --effort and what follows -- are for a worker in the background, and this start has none: the conversation that works the shift keeps its own; add --background to start one with them");
    } else if names_model {
        crate::verbs::check_model(&o.host, &o.model, &o.effort)
            .map_err(|why| crate::verbs::refuse(&format!("worker {why}"), Some(CHOICE_REPAIR)))?;
    }
    Ok((o, agent))
}

/// Work on the connection the shift's worker runs on from here on: the one the start came to, else
/// the one the app hands over with its environment in place, else the host's default. An agent this
/// worker starts may run on another one, so what the app handed over ends here.
fn connects(o: &mut Opts) -> Result<(), u8> {
    let handed = crate::system::env::var(CONNECTION_ENV).unwrap_or_default();
    crate::system::env::remove_var(CONNECTION_ENV);
    if o.connection.is_empty() && !handed.is_empty() {
        accounts::take_on(&o.host, &handed);
        o.connection = handed;
        return Ok(());
    }
    o.environment = crate::verbs::take_on(&o.host, &mut o.connection).map_err(|why| {
        crate::verbs::refuse(
            &format!("worker {why}"),
            Some("choose another connection (--host), then run this again"),
        )
    })?;
    Ok(())
}

/// The start with the agent the plan's own `Main:` line comes to: the host, the model and the effort
/// the command leaves out. What the command does say wins. With it, that agent and what chose it.
fn with_main(mut o: Opts) -> Result<(Opts, Option<ChosenAgent>), u8> {
    let site = opening(&o)?;
    let named = named_list(&site, &o);
    // A shift that goes on goes on where it was worked.
    let ran = named
        .as_ref()
        .and_then(|(own, _)| shift_records::coordinator_seat(own))
        .filter(|seat| hosts::known(&seat.host));
    let is_named = !o.host.is_empty();
    let names_model = !o.model.is_empty() || !o.effort.is_empty();
    let is_found = named.is_some();
    let main = named.map(|(own, text)| {
        let (placed, misread) = cast::places_in(&own, &text);
        let misread = misread.into_iter().find(Misread::is_coordinators);
        (own, placed, misread)
    });
    let is_said = |placed: &[Placed]| {
        placed
            .iter()
            .any(|p| p.place == Place::Coordinator && !p.lines.is_empty())
    };
    let (own, placed) = match main {
        Some((_, _, Some(misread))) if !is_named => return Err(crate::verbs::refuse(
            &format!("plan {misread}"),
            Some(
                "change that line of the plan, or choose the agent yourself (--host), then run this again",
            ),
        )),
        Some((own, placed, None)) if is_said(&placed) => (own, placed),
        _ if is_named => {
            let agent = chosen_agent(ChosenBy::Command, &o);
            return Ok((o, agent));
        }
        _ => {
            let Some(ran) = ran else {
                if !is_found {
                    // A plan or a shift there is none of is what stands in the way, not its agent.
                    find(&site, &o)?;
                }
                return Err(usage_error(&format!(
                    "--host is required: the plan has no Main line. {}",
                    crate::verbs::hosts_to_pass()
                )));
            };
            let by = if names_model {
                ChosenBy::Command
            } else {
                ChosenBy::Record
            };
            runs_on(&mut o, &ran);
            let agent = chosen_agent(by, &o);
            return Ok((o, agent));
        }
    };
    let casting = Casting::of(&own).map_err(|why| unread(&why))?;
    let named = asked(&o);
    let who = casting
        .coordinator(&placed, is_named.then_some(&named))
        .map_err(|why| unread(&why))?;
    let problems: Vec<String> = who.character_problems().map(ToString::to_string).collect();
    if !problems.is_empty() {
        return Err(crate::verbs::refuse(
            &format!("character {}", problems.join("; ")),
            Some("change the plan's Main line, then run this again"),
        ));
    }
    let mut said = who.assignment();
    let Some(seat) = said.seat.clone() else {
        return Err(usage_error(&format!(
            "--host is required: the plan's Main line names no agent. {}",
            crate::verbs::hosts_to_pass()
        )));
    };
    if !hosts::known(&seat.host) {
        return Err(usage_error(&format!(
            "the plan's Main line names {}, which cannot coordinate a shift. {}",
            seat.host,
            crate::verbs::hosts_to_pass()
        )));
    }
    let ran = ran.filter(|_| !is_named);
    if let Some(seat) = goes_on_with(Some(seat), ran) {
        runs_on(&mut o, &seat);
    }
    if !is_named {
        said.seat = Some(asked(&o));
        ok(&format!("main {said}"));
    }
    let is_commands = names_model || who.host.is_some_and(|host| host.from == Origin::Command);
    // A line that names a host alone leaves the shift the model and the effort it worked on.
    let seat = Some(asked(&o));
    let agent = if is_commands {
        // The line's character works the shift on the agent the command names too.
        chosen_agent(ChosenBy::Command, &o).map(|agent| ChosenAgent {
            said: Assignment { seat, ..said },
            ..agent
        })
    } else {
        Some(ChosenAgent {
            by: ChosenBy::MainLine,
            said: Assignment { seat, ..said },
        })
    };
    Ok((o, agent))
}

/// The start on `seat`, with the model and the effort the command names over the seat's own.
fn runs_on(o: &mut Opts, seat: &Seat) {
    o.host.clone_from(&seat.host);
    let seat = over(&asked(o), seat);
    o.connection = seat.connection.unwrap_or_default();
    o.model = seat.model.unwrap_or_default();
    o.effort = seat.effort.unwrap_or_default();
}
