//! Who each agent of a shift works as: the punch list's lines, the project's defaults, the
//! person's characters and the skills they have, resolved by one set of rules for the command line,
//! the plugin and the app. A character and a skill are taken from the person's own once, when the
//! shift first needs them; from then on the shift works with what it took.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::crew::cast::{self, Kept};
use crate::crew::worker;
use crate::host::hosts;
use crate::installed::plugin;
use crate::planning::plan_choice;
use crate::project::site::Site;
use crate::rules::skills;
use crate::shift::shift_records;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::assignment::{Assignment, Chosen};
use nightshift_domain::assignment_places::{Misread, Place, Placed};
use nightshift_domain::assignment_resolve::{Effective, Offer, Origin, Problem, Unready, Unusable};
use nightshift_domain::character::Book;
use nightshift_domain::plan_records;
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_choices;
use nightshift_domain::shift_records::AgentRole;
use nightshift_domain::skill::SkillRef;
use nightshift_domain::worker_choice::launch_choice;
use serde_json::Map;

use crate::app::skills::{Listing, Skills};
use crate::app::{characters, settings};

/// The person's characters and skills as they stand now.
pub(crate) struct Own {
    pub(crate) book: Book,
    pub(crate) skills: Listing,
}

impl Own {
    pub(crate) fn read() -> Result<Self, String> {
        let folder = settings::folder()?;
        let store = crate::system::app_store::AppStore::open(&folder)?;
        Ok(Self {
            book: characters::book_in(&store)?,
            skills: Skills::new(folder)
                .listing()
                .map_err(|e| format!("the skills could not be read: {e}"))?,
        })
    }
}

/// One shift's agents and what they can work as.
pub struct Casting<'a> {
    site: &'a Site,
    kept: Kept,
    own: OnceCell<Result<Own, String>>,
    /// The plugin copy that would launch an agent.
    plugin: OnceCell<Option<PathBuf>>,
    /// Why a connection of a host cannot run an agent, for the ones looked at.
    hosts: RefCell<BTreeMap<String, Option<Unready>>>,
}

/// The lines about one place and who they come to.
pub struct Settled {
    pub lines: Vec<(Origin, Assignment)>,
    pub who: Effective,
}

impl<'a> Casting<'a> {
    /// The shift of `site`, with what it keeps already.
    ///
    /// # Errors
    /// What the shift keeps cannot be read.
    pub fn of(site: &'a Site) -> Result<Self, String> {
        Ok(Self {
            site,
            kept: cast::load(site)?,
            own: OnceCell::new(),
            plugin: OnceCell::new(),
            hosts: RefCell::default(),
        })
    }

    /// Why the agent `seat` names cannot be started on this computer; `None` when it can. Which
    /// models it has is its own to answer.
    pub fn unready(&self, seat: &Seat) -> Option<Unready> {
        let known = self.hosts.borrow().get(&seat.place()).cloned();
        let why = known.unwrap_or_else(|| {
            let plugin = self.plugin.get_or_init(|| {
                plugin::root().or_else(|| crate::app::plugin::locate().map(|copy| copy.root))
            });
            let why = worker::unready(self.site, seat, plugin.as_deref());
            self.hosts.borrow_mut().insert(seat.place(), why.clone());
            why
        });
        why.or_else(|| {
            let part = |v: &Option<String>| v.clone().unwrap_or_default();
            hosts::known(&seat.host)
                .then(|| {
                    launch_choice(
                        &hosts::spelling(&seat.host),
                        &part(&seat.model),
                        &part(&seat.effort),
                        &[],
                    )
                    .err()
                })
                .flatten()
                .map(Unready::NoLaunch)
        })
    }

    fn offer(&self, seat: &Seat) -> Offer {
        self.unready(seat).map_or(Offer::Unknown, Offer::NoHost)
    }

    /// Who coordinates, by the plan's own line among `placed`, the project's default and the agent
    /// `asked` for over them.
    ///
    /// # Errors
    /// As [`Self::effective`].
    pub fn coordinator(
        &self,
        placed: &[Placed],
        asked: Option<&Seat>,
    ) -> Result<Effective, String> {
        self.coordinates(placed, |who| {
            asked.and_then(|asked| command_line(asked, who))
        })
    }

    /// Who coordinates the shift now: whoever works it already, else as [`Self::coordinator`] says.
    ///
    /// # Errors
    /// As [`Self::effective`].
    pub fn coordinates_now(&self, placed: &[Placed]) -> Result<Effective, String> {
        let is_shift = self.site.selected_shift().is_some_and(|s| !s.is_empty());
        let running = is_shift
            .then(|| shift_records::coordinator_seat(self.site))
            .flatten();
        self.coordinates(placed, |who| {
            running
                .filter(|seat| seat_of(who).as_ref() != Some(seat))
                .map(says)
        })
    }

    fn coordinates(
        &self,
        placed: &[Placed],
        over: impl FnOnce(&Effective) -> Option<(Origin, Assignment)>,
    ) -> Result<Effective, String> {
        let own = placed.iter().find(|p| p.place == Place::Coordinator);
        let mut lines = own.map_or_default(|p| p.lines.clone());
        let project = cast::project_seat(self.site, cast::rules_role(Place::Coordinator));
        let who = self.effective(&lines, &project)?;
        let Some(line) = over(&who) else {
            return Ok(who);
        };
        lines.insert(0, line);
        self.effective(&lines, &project)
    }

    /// Who works as `lines` say. An agent nobody names runs on what the Coordinator runs on.
    ///
    /// # Errors
    /// As [`Self::effective`].
    pub fn settled(
        &self,
        lines: &[(Origin, Assignment)],
        project: &Seat,
        coordinator: Option<&Seat>,
    ) -> Result<Settled, String> {
        let mut lines = lines.to_vec();
        let mut who = self.effective(&lines, project)?;
        if let (None, Some(seat)) = (&who.host, coordinator) {
            let (_, said) = says(seat.clone());
            lines.push((Origin::Coordinator, said));
            who = self.effective(&lines, project)?;
        }
        Ok(Settled { lines, who })
    }

    /// The person's own, read at the first line that names a character or a skill.
    fn own(&self) -> Result<&Own, String> {
        self.own
            .get_or_init(Own::read)
            .as_ref()
            .map_err(|why| format!("your characters could not be read: {why}"))
    }

    /// Who works as `lines` say. What the shift keeps goes before what the person has now.
    ///
    /// # Errors
    /// The lines name a character or a skill, and the person's cannot be read.
    pub fn effective(
        &self,
        lines: &[(Origin, Assignment)],
        project: &Seat,
    ) -> Result<Effective, String> {
        let is_shaped = lines.iter().any(|(_, said)| said.shapes_its_agent());
        let offer = |seat: &Seat| self.offer(seat);
        let mut book = Book {
            characters: self.kept.characters.clone(),
            ..Book::default()
        };
        if !is_shaped {
            return Ok(cast::effective(lines, project, &book, &|_| Ok(()), &offer));
        }
        let own = match self.own() {
            Ok(own) => Some(own),
            // Everything these lines name is with the shift already.
            Err(why) => {
                let offered = |s: &SkillRef| self.kept.offers(s);
                let who = cast::effective(lines, project, &book, &offered, &offer);
                if who.character_problems().next().is_some() {
                    return Err(why);
                }
                None
            }
        };
        if let Some(own) = own {
            let is_new =
                |c: &&nightshift_domain::character::Character| self.kept.character(&c.id).is_none();
            book.characters
                .extend(own.book.characters.iter().filter(is_new).cloned());
        }
        let offered = |s: &SkillRef| {
            self.kept.offers(s).or_else(|missing| {
                let now = own.and_then(|o| o.skills.find(s)).ok_or(missing)?;
                skills::readable(&now.folder).map_err(Unusable::Unreadable)
            })
        };
        Ok(cast::effective(lines, project, &book, &offered, &offer))
    }

    /// Refuses a character or a skill `said` names that neither the shift nor the person has, with
    /// the ones there are, and a character that takes no new work.
    ///
    /// # Errors
    /// Why not, or the person's own cannot be read.
    pub(crate) fn check_named(&self, said: &Assignment) -> Result<(), String> {
        let id = said.character_id();
        if let Some(id) = id.filter(|id| self.kept.character(id).is_none()) {
            self.own()?.book.usable(id)?;
        }
        for skill in said.skills_on() {
            if self.kept.skill(skill).is_some() {
                continue;
            }
            let skills = &self.own()?.skills;
            if skills.find(skill).is_none() {
                return Err(skills.no_skill(skill));
            }
        }
        Ok(())
    }

    /// Take what `who` works with into the shift. Returns what the owner should know: what differs
    /// now from what the shift goes on with, and what a skill's copy leaves out.
    ///
    /// # Errors
    /// It cannot be read or written.
    pub fn keep(&mut self, who: &Effective) -> Result<Vec<String>, String> {
        let said = who.assignment();
        if !said.shapes_its_agent() {
            return Ok(Vec::new());
        }
        let mut notes = Vec::new();
        if let Some(Chosen::Character { id, name }) = &said.character {
            let now = self.own().map(|own| own.book.find(id));
            match (self.kept.character(id), now) {
                (None, Ok(Some(c))) => cast::keep_character(self.site, c)?,
                (None, Ok(None)) => return Err(format!("there is no character {name} ({id})")),
                (None, Err(why)) => return Err(why),
                (Some(_), Err(why)) => {
                    notes.push(format!("{why}; this shift goes on with {name} as it began"));
                }
                (Some(_), Ok(None)) => notes.push(format!(
                    "{name} is gone from your characters; this shift goes on with it as it began"
                )),
                (Some(kept), Ok(Some(now))) => {
                    if now.retired {
                        notes.push(format!(
                            "{name} was retired since the shift began; this shift goes on with it"
                        ));
                    } else if now != kept {
                        notes.push(format!(
                            "{name} was changed since the shift began; this shift goes on with it as it was"
                        ));
                    }
                }
            }
        }
        for skill in said.skills_on() {
            let named = format!("{}/{}", skill.source, skill.key);
            let now = self.own().ok().and_then(|own| own.skills.find(skill));
            match (self.kept.skill(skill), now) {
                (None, Some(now)) => {
                    let left_out =
                        cast::keep_skill(self.site, skill, &now.description, &now.folder)?;
                    if !left_out.is_empty() {
                        notes.push(format!(
                            "the skill {named} is read without {}: a link out of the skill, or a hidden, dependency or build folder",
                            left_out.join(", ")
                        ));
                    }
                }
                (None, None) => return Err(format!("the source of the skill {named} does not offer it")),
                (Some(_), None) if self.own().is_ok() => notes.push(format!(
                    "the source of the skill {named} no longer offers it; this shift goes on with the copy it began with"
                )),
                (Some(_), _) => {}
            }
        }
        self.kept = cast::load(self.site)?;
        Ok(notes)
    }
}

/// The agent, the model and the effort `who` came to; `None` when nobody names an agent.
#[must_use]
pub fn seat_of(who: &Effective) -> Option<Seat> {
    who.assignment().seat
}

/// `seat` with what the command asks for over it. Another host starts from its own connection, model
/// and effort, and another model from its own effort.
#[must_use]
pub fn over(asked: &Seat, seat: &Seat) -> Seat {
    let is_same_host = asked.host == seat.host;
    let had = seat.model.clone().filter(|_| is_same_host);
    let model = asked.model.clone().or(had);
    let had = seat
        .effort
        .clone()
        .filter(|_| is_same_host && model == seat.model);
    let connection = asked
        .connection
        .clone()
        .or_else(|| seat.connection.clone().filter(|_| is_same_host));
    Seat {
        host: asked.host.clone(),
        connection,
        effort: asked.effort.clone().or(had),
        model,
    }
}

/// The line the command itself says, over what the plan's lines came to; `None` when it says
/// nothing else than they do.
#[must_use]
pub fn command_line(asked: &Seat, plan: &Effective) -> Option<(Origin, Assignment)> {
    let planned = seat_of(plan);
    let seat = match &planned {
        Some(planned) => over(asked, planned),
        None => asked.clone(),
    };
    (planned.as_ref() != Some(&seat)).then(|| says(seat))
}

/// The line that names `seat` and nothing else, as the command says it.
#[must_use]
pub fn says(seat: Seat) -> (Origin, Assignment) {
    (
        Origin::Command,
        Assignment {
            seat: Some(seat),
            ..Assignment::default()
        },
    )
}

/// Who works one place, and what stands in its way.
pub struct Seen {
    pub place: Placed,
    pub who: Effective,
}

/// Every agent the punch list `text` names, as each would work: the one answer the command line,
/// the app and the start itself go by. `site` is the project, or the shift when it has started,
/// `plan` the folder of the plan `text` is of while it waits, whose own rules go before the
/// project's, and `asked` the agent the start is asked to run on.
///
/// # Errors
/// A line names a character or a skill, and the person's cannot be read; or the plan's rules cannot
/// be read.
pub fn all(
    site: &Site,
    plan: Option<&str>,
    text: &str,
    asked: Option<&Seat>,
) -> Result<(Vec<Seen>, Vec<Misread>), String> {
    let casting = Casting::of(site)?;
    let own = plan.map_or_else(|| Ok(Map::new()), |key| plan_choice::own_rules(site, key))?;
    let (placed, misread) = cast::places_in(site, text);
    let main = match asked {
        Some(_) => casting.coordinator(&placed, asked),
        None => casting.coordinates_now(&placed),
    }?;
    let seat = seat_of(&main);
    let mut seen = Vec::new();
    if placed.iter().all(|p| p.place != Place::Coordinator) && asked.is_some() {
        // Its own line cannot be read, and the start names another agent.
        seen.push(Seen {
            place: Placed {
                place: Place::Coordinator,
                item: None,
                lines: Vec::new(),
            },
            who: main.clone(),
        });
    }
    for place in placed {
        let who = if place.place == Place::Coordinator {
            main.clone()
        } else {
            let role = cast::rules_role(place.place);
            let settled = |default: Seat| casting.settled(&place.lines, &default, seat.as_ref());
            match cast::plan_seat(site, &own, role) {
                Some(default) => settled(default)?.who.with_default_of_plan(),
                None => settled(cast::project_seat(site, role))?.who,
            }
        };
        seen.push(Seen { place, who });
    }
    Ok((seen, misread))
}

/// What of the waiting plan in the folder `plan`, whose text is `text`, cannot work as it is
/// written, a sentence each: an agent that cannot be started or whose character cannot be used, a
/// line nobody can read, and a way of finding a winner that finds none. Its Coordinator is not among
/// them: the start itself answers for that one.
///
/// # Errors
/// As [`all`].
pub fn ahead(site: &Site, plan: &str, text: &str, asked: &Seat) -> Result<Vec<String>, String> {
    let (seen, misread) = all(site, Some(plan), text, Some(asked))?;
    let mut out: Vec<String> = misread
        .iter()
        .filter(|m| !m.is_coordinators())
        .map(ToString::to_string)
        .collect();
    out.extend(
        shift_choices::unread(text)
            .into_iter()
            .map(|(line, words)| {
                format!("{line}: {words:?} cannot be read, so the project's own choice stands")
            }),
    );
    for s in seen.iter().filter(|s| s.place.place != Place::Coordinator) {
        let who = words(&s.place);
        let stopped = s
            .who
            .problems
            .iter()
            .filter(|p| matches!(p, Problem::HostUnavailable { .. }));
        out.extend(stopped.map(|p| format!("{who}: {p}")));
    }
    for item in &plan_records::plan("", text, None).items {
        if item.state == ItemState::Open {
            let judged = item.competition.as_ref().and_then(|c| c.strategy().err());
            out.extend(judged.map(|why| format!("item {}, Judging: {why}", item.number)));
        }
    }
    Ok(out)
}

/// The agent of `place` as a sentence names it.
#[must_use]
pub fn words(placed: &Placed) -> String {
    let number = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let of_item = |role: AgentRole| {
        let item = placed.item.as_ref();
        let id = item.and_then(|i| i.id.clone());
        role.of_item(&id.unwrap_or_else(|| item.map_or_default(|i| i.number.to_string())))
    };
    match placed.place {
        Place::Coordinator => "Coordinator".to_owned(),
        Place::AnyBuilder { entry, count } => {
            format!("Builders of the shift, entry {entry} ({count} at once)")
        }
        Place::Builder => of_item(AgentRole::Builder),
        Place::Reviewer(_) => of_item(AgentRole::Review(1)),
        Place::Candidate(n) => of_item(AgentRole::Candidate(number(n))),
        Place::Judge(n) => of_item(AgentRole::Judge(number(n))),
        Place::Fallback(n) => format!("{}, fallback {n}", of_item(AgentRole::Builder)),
    }
}
