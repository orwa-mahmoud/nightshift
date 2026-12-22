//! The person's own characters and skill libraries, which no project keeps: printed, made, changed,
//! retired and brought back, each by the function the app's Characters page goes through.

use std::fmt::Write as _;
use std::sync::Arc;

use serde_json::{json, Map, Value};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::assignment::{skill_words, Assignment, Chosen, Switch, Unreadable};
use nightshift_domain::character::{Character, CharacterSkill};
use nightshift_infra::app_store::AppStore;
use nightshift_infra::hosts;

use crate::app::characters::{self, CharacterError};
use crate::app::settings;
use crate::app::skills::{Listing, SkillError, Skills};

const ALL: &str = "all";
const SHOW: &str = "show";
const NEW: &str = "new";
const CHANGE: &str = "change";
const RETIRE: &str = "retire";
const RESTORE: &str = "restore";
const LIBRARY: &str = "library";
const ADD: &str = "add";
const REMOVE: &str = "remove";

/// What empties a list.
const NONE: &str = "none";

/// Which options go with which word.
pub(super) const OPTIONS: &str = "--name, --mark, --text, --agents and --skills go with new, which needs --name, and with change ID, which needs one of them; --name and --path go with library add; all, show ID, retire ID, restore ID and library remove ID take none";

/// What the command line says of a character or a library.
#[derive(Default)]
pub(super) struct Given {
    pub(super) name: Option<String>,
    pub(super) mark: Option<String>,
    pub(super) text: Option<String>,
    pub(super) agents: Option<String>,
    pub(super) skills: Option<String>,
    pub(super) path: Option<String>,
}

impl Given {
    /// Whether it says anything a character has beside its name.
    fn describes(&self) -> bool {
        [&self.mark, &self.text, &self.agents, &self.skills]
            .iter()
            .any(|v| v.is_some())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.name.is_none() && self.path.is_none() && !self.describes()
    }

    /// The change to a character it asks for, as the app sends one.
    fn change(&self) -> Result<Value, String> {
        let mut change = Map::new();
        for (field, said) in [("name", &self.name), ("avatar", &self.mark)] {
            if let Some(said) = said {
                change.insert(field.to_owned(), json!(said.trim()));
            }
        }
        if let Some(text) = &self.text {
            change.insert("instructions".to_owned(), json!(words_of(text)?.trim()));
        }
        if let Some(agents) = &self.agents {
            change.insert("preferredSeats".to_owned(), seats(agents)?);
        }
        if let Some(said) = &self.skills {
            change.insert("skills".to_owned(), skills(said)?);
        }
        Ok(Value::Object(change))
    }
}

/// Why nothing was done.
pub(super) enum Wrong {
    Usage,
    Refused(String),
}

/// `text`, or what standard input holds when it is `-`.
fn words_of(text: &str) -> Result<String, String> {
    if text == "-" {
        std::io::read_to_string(std::io::stdin()).map_err(|e| format!("reading the text: {e}"))
    } else {
        Ok(text.to_owned())
    }
}

/// The agents `said` prefers, first the most preferred, with a comma between two.
fn seats(said: &str) -> Result<Value, String> {
    if said.trim() == NONE {
        return Ok(json!([]));
    }
    said.split(',')
        .map(|one| match Seat::parse(one) {
            Some(seat) if hosts::known(&seat.host) => {
                let (model, effort) = (seat.model.as_deref(), seat.effort.as_deref());
                super::super::check_model(
                    &seat.host,
                    model.unwrap_or_default(),
                    effort.unwrap_or_default(),
                )?;
                Ok(seat.to_json())
            }
            Some(seat) => Err(hosts::no_host(&seat.host)),
            None => Err(format!(
                "{:?} names no agent: write its name, then model NAME and effort LEVEL",
                one.trim()
            )),
        })
        .collect()
}

/// The skills `said` lists in the words a punch list's line switches them with.
fn skills(said: &str) -> Result<Value, String> {
    if said.trim() == NONE {
        return Ok(json!([]));
    }
    match Assignment::read(said, &|_| false, &|_| false) {
        Ok(Assignment {
            character: None,
            skills,
            ..
        }) => Ok(skills
            .into_iter()
            .map(|s| {
                CharacterSkill {
                    skill: s.skill,
                    enabled: s.on,
                }
                .to_json()
            })
            .collect()),
        Err(
            e @ (Unreadable::Twice(_) | Unreadable::NotASkill(_) | Unreadable::Unfinished(_)),
        ) => Err(e.to_string()),
        _ => Err(format!(
            "{said:?} lists no skills: write with SOURCE/KEY for each one that is on, and without SOURCE/KEY for one it keeps switched off"
        )),
    }
}

/// How a punch list's line names `character`.
fn named(character: &Character) -> String {
    Assignment {
        character: Some(Chosen::Character {
            id: character.id.clone(),
            name: character.name.clone(),
        }),
        ..Assignment::default()
    }
    .to_string()
}

fn why_not(store: &AppStore, e: CharacterError) -> String {
    match e {
        CharacterError::Unknown(id) => characters::book_in(store)
            .map_or_else(|unread| unread, |book| book.no_character(&id, |_| true)),
        CharacterError::Invalid(why) | CharacterError::Store(why) => why,
    }
}

fn why_no_library(skills: &Skills, e: SkillError) -> String {
    match e {
        SkillError::Unknown(id) => skills.listing().map_or_else(
            |unread| why_no_library(skills, unread),
            |listing| listing.no_library(&id),
        ),
        SkillError::Invalid(why) | SkillError::Store(why) => why,
    }
}

/// The app's store and the person's skills.
fn open() -> Result<(AppStore, Arc<Skills>), String> {
    let folder = settings::folder()?;
    Ok((AppStore::open(&folder)?, Skills::new(folder)))
}

/// A description on one line, between two tabs.
fn one_line(text: &str) -> String {
    text.replace(['\t', '\n'], " ")
}

/// The libraries `listing` has, every skill it offers and what it cannot, or those of the source
/// `only` alone.
fn sources(listing: &Listing, only: Option<&str>) -> String {
    let wanted = |id: &str| only.is_none_or(|only| only == id);
    let mut out = String::new();
    // Writing to a String cannot fail.
    for (id, name, folder) in listing.libraries().filter(|(id, _, _)| wanted(id)) {
        let _ = writeln!(out, "library\t{id}\t{name}\t{}", folder.display());
    }
    for s in listing.skills.iter().filter(|s| wanted(&s.skill.source)) {
        let _ = writeln!(
            out,
            "skill\t{}\t{}",
            skill_words(&s.skill),
            one_line(&s.description)
        );
    }
    for (_, folder, why) in listing.problems().filter(|(id, _, _)| wanted(id)) {
        let _ = writeln!(out, "problem\t{}\t{}", folder.display(), one_line(why));
    }
    out
}

/// Every character, the ones that take new work first, then the libraries and the skills.
fn all() -> Result<String, String> {
    let own = crate::casting::Own::read()?;
    let mut out = String::new();
    for (kind, retired) in [("character", false), ("retired", true)] {
        for c in own.book.characters.iter().filter(|c| c.retired == retired) {
            let _ = writeln!(out, "{kind}\t{}", named(c));
        }
    }
    out.push_str(&sources(&own.skills, None));
    if out.is_empty() {
        out.push_str("There is no character and no skill yet.\n");
    }
    Ok(out)
}

/// One character, each field in the words `change` takes, then its text.
fn show(id: &str) -> Result<String, String> {
    let (store, _) = open()?;
    let book = characters::book_in(&store)?;
    let c = book
        .find(id)
        .ok_or_else(|| book.no_character(id, |_| true))?;
    let or_none = |said: String| {
        if said.is_empty() {
            NONE.to_owned()
        } else {
            said
        }
    };
    let agents: Vec<String> = c.preferred_seats.iter().map(Seat::text).collect();
    let skills = Assignment {
        skills: c
            .skills
            .iter()
            .map(|s| Switch {
                skill: s.skill.clone(),
                on: s.enabled,
            })
            .collect(),
        ..Assignment::default()
    };
    let kind = if c.retired { "retired" } else { "character" };
    Ok(format!(
        "{kind}\t{}\nmark\t{}\nagents\t{}\nskills\t{}\n\n{}\n",
        named(c),
        or_none(c.avatar.clone()),
        or_none(agents.join(", ")),
        or_none(skills.to_string()),
        c.instructions
    ))
}

fn new(given: &Given) -> Result<String, String> {
    let (store, skills) = open()?;
    let made = characters::create_in(&store, &skills, &given.change()?)
        .map_err(|e| why_not(&store, e))?;
    Ok(format!("ok {NEW} {}\n", named(&made)))
}

/// Change the character `id`, and say `word` was done to it.
fn change(word: &str, id: &str, change: &Value) -> Result<String, String> {
    let (store, skills) = open()?;
    let changed =
        characters::change_in(&store, &skills, id, change).map_err(|e| why_not(&store, e))?;
    Ok(format!("ok {word} {}\n", named(&changed)))
}

/// Add the folder `path` as the library `name`, and print what it offers.
fn add_library(name: &str, path: &str) -> Result<String, String> {
    let (_, skills) = open()?;
    let id = skills
        .add_library(&json!({ "name": name, "path": path }))
        .map_err(|e| why_no_library(&skills, e))?;
    let listing = skills.listing().map_err(|e| why_no_library(&skills, e))?;
    Ok(format!(
        "ok {LIBRARY} {ADD} {id}\n{}",
        sources(&listing, Some(&id))
    ))
}

/// Forget the library `id`, and name each character that still has a skill of it.
fn remove_library(id: &str) -> Result<String, String> {
    let (store, skills) = open()?;
    skills
        .remove_library(id)
        .map_err(|e| why_no_library(&skills, e))?;
    let mut out = format!("ok {LIBRARY} {REMOVE} {id}\n");
    for c in &characters::book_in(&store)?.characters {
        for s in c.skills.iter().filter(|s| s.skill.source == id) {
            let _ = writeln!(out, "missing\t{}\t{}", skill_words(&s.skill), named(c));
        }
    }
    Ok(out)
}

/// What `words` do with the person's own characters and libraries; `None` when they are about a
/// shift's agents.
pub(super) fn run(words: &[&str], given: &Given) -> Option<Result<String, Wrong>> {
    let retired = |is: bool| json!({ "retired": is });
    let done = match (words, &given.name, &given.path) {
        ([ALL], ..) if given.is_empty() => all(),
        ([SHOW, id], ..) if given.is_empty() => show(id),
        ([NEW], Some(_), None) => new(given),
        ([CHANGE, id], _, None) if !given.is_empty() => {
            given.change().and_then(|asked| change(CHANGE, id, &asked))
        }
        ([RETIRE, id], ..) if given.is_empty() => change(RETIRE, id, &retired(true)),
        ([RESTORE, id], ..) if given.is_empty() => change(RESTORE, id, &retired(false)),
        ([LIBRARY, ADD], Some(name), Some(path)) if !given.describes() => add_library(name, path),
        ([LIBRARY, REMOVE, id], ..) if given.is_empty() => remove_library(id),
        ([ALL | SHOW | NEW | CHANGE | RETIRE | RESTORE | LIBRARY, ..], ..) => {
            return Some(Err(Wrong::Usage))
        }
        _ => return None,
    };
    Some(done.map_err(Wrong::Refused))
}
