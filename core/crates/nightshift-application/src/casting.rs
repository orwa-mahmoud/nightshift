//! Who each agent of a shift works as: the punch list's lines, the project's defaults, the
//! person's characters and the skills they have, resolved by one set of rules for the command line,
//! the plugin and the app. A character and a skill are taken from the person's own once, when the
//! shift first needs them; from then on the shift works with what it took.

use std::cell::OnceCell;

use nightshift_domain::assignment::{Assignment, Chosen};
use nightshift_domain::assignment_places::{Misread, Place, Placed};
use nightshift_domain::assignment_resolve::{Effective, Origin, Unusable};
use nightshift_domain::character::Book;
use nightshift_domain::plan_records::{HostSeat, RoleSeat};
use nightshift_domain::shift_records::AgentRole;
use nightshift_domain::skill::SkillRef;
use nightshift_infra::cast::{self, Kept};
use nightshift_infra::site::Site;
use nightshift_infra::skills;

use crate::app::skills::{Listing, Skills};
use crate::app::{characters, settings};

/// The person's characters and skills as they stand now.
struct Own {
    book: Book,
    skills: Listing,
}

impl Own {
    fn read() -> Result<Self, String> {
        let folder = settings::folder()?;
        let store = nightshift_infra::app_store::AppStore::open(&folder)?;
        Ok(Self {
            book: characters::book_in(&store)?,
            skills: Skills::new(folder)
                .listing()
                .map_err(|e| format!("the skills could not be read: {e:?}"))?,
        })
    }
}

/// One shift's agents and what they can work as.
pub struct Casting<'a> {
    site: &'a Site,
    kept: Kept,
    own: OnceCell<Result<Own, String>>,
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
        })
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
        project: &RoleSeat,
    ) -> Result<Effective, String> {
        let is_shaped = lines.iter().any(|(_, said)| said.shapes_its_agent());
        let mut book = Book {
            characters: self.kept.characters.clone(),
            ..Book::default()
        };
        if !is_shaped {
            return Ok(cast::effective(lines, project, &book, &|_| Ok(())));
        }
        let own = match self.own() {
            Ok(own) => Some(own),
            // Everything these lines name is with the shift already.
            Err(why) => {
                let offered = |s: &SkillRef| self.kept.offers(s);
                let who = cast::effective(lines, project, &book, &offered);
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
        Ok(cast::effective(lines, project, &book, &offered))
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
pub fn seat_of(who: &Effective) -> Option<HostSeat> {
    who.assignment().seat
}

/// `seat` with what the command asks for over it. Another host starts from its own model and
/// effort, and another model from its own effort.
#[must_use]
pub fn over(asked: &HostSeat, seat: &HostSeat) -> HostSeat {
    let is_same_host = asked.host == seat.host;
    let had = seat.model.clone().filter(|_| is_same_host);
    let model = asked.model.clone().or(had);
    let had = seat
        .effort
        .clone()
        .filter(|_| is_same_host && model == seat.model);
    HostSeat {
        host: asked.host.clone(),
        effort: asked.effort.clone().or(had),
        model,
    }
}

/// The line the command itself says, over what the plan's lines came to; `None` when it says
/// nothing else than they do.
#[must_use]
pub fn command_line(asked: &HostSeat, plan: &Effective) -> Option<(Origin, Assignment)> {
    let planned = seat_of(plan);
    let seat = match &planned {
        Some(planned) => over(asked, planned),
        None => asked.clone(),
    };
    (planned.as_ref() != Some(&seat)).then(|| says(seat))
}

/// The line that names `seat` and nothing else, as the command says it.
#[must_use]
pub fn says(seat: HostSeat) -> (Origin, Assignment) {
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

/// Every agent the punch list `text` names, as each would work: the one answer the command line
/// and the app show before a start. `site` is the project, or the shift when it has started.
///
/// # Errors
/// A line names a character or a skill, and the person's cannot be read.
pub fn all(site: &Site, text: &str) -> Result<(Vec<Seen>, Vec<Misread>), String> {
    let casting = Casting::of(site)?;
    let (placed, misread) = cast::places_in(site, text);
    let seen = placed
        .into_iter()
        .map(|place| {
            let project = cast::project_seat(site, cast::rules_role(place.place));
            let who = casting.effective(&place.lines, &project)?;
            Ok(Seen { place, who })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((seen, misread))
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
        Place::Reviewer => of_item(AgentRole::Review(1)),
        Place::Candidate(n) => of_item(AgentRole::Candidate(number(n))),
        Place::Judge(n) => of_item(AgentRole::Judge(number(n))),
        Place::Fallback(n) => format!("{}, fallback {n}", of_item(AgentRole::Builder)),
    }
}
