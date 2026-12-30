//! The person's characters: made from nothing or from an editable example, changed, retired and
//! never deleted, chosen as the person's default, for a project, a conversation or a council
//! participant, and their work as it was recorded at the time. Characters and the person's and
//! projects' choices are kept in the app's store in the person's own app folder, never in a
//! project; a conversation's and a participant's choice is kept with that conversation and that
//! council.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use serde_json::{json, Value};

use crate::host::hosts;
use crate::system::app_store::{AppStore, CharacterChoice, Lazy, Records};
use nightshift_domain::character::{self as domain, Book, Character, Scope, Work, WorkKind};
use nightshift_domain::chosen_skills::Chosen;
use nightshift_domain::skill::SkillRef;

use super::chat::{CharacterSource, Chat, ChatError};
use super::contract::values;
use super::council::{CouncilError, Councils, Renaming};
use super::projects::Ids;
use super::skills::{SkillError, Skills};

/// Why a characters request did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CharacterError {
    /// No such character, project, conversation, council or participant.
    Unknown(String),
    /// The request cannot be done as asked, in words a person reads.
    Invalid(String),
    /// A record cannot be read or written.
    Store(String),
}

fn from_chat(e: ChatError) -> CharacterError {
    match e {
        ChatError::Unknown(id) => CharacterError::Unknown(id),
        ChatError::Invalid(why) => CharacterError::Invalid(why),
        other => CharacterError::Store(format!("{other:?}")),
    }
}

fn from_council(e: CouncilError) -> CharacterError {
    match e {
        CouncilError::Unknown(id) => CharacterError::Unknown(id),
        CouncilError::Invalid(why) => CharacterError::Invalid(why),
        CouncilError::Busy => {
            CharacterError::Invalid("a round is going on in that council".to_owned())
        }
        CouncilError::Store(why) => CharacterError::Store(why),
    }
}

/// A choice of character in one scope; `character: None` clears it, so a wider choice applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub scope: Scope,
    /// The project, conversation or participant the choice is for; none for the person's own.
    pub target: Option<String>,
    /// For a participant: its council.
    pub council: Option<String>,
    pub character: Option<String>,
}

fn from_skills(e: SkillError) -> CharacterError {
    match e {
        SkillError::Unknown(what) => CharacterError::Invalid(format!("there is no skill {what}")),
        SkillError::Invalid(why) | SkillError::NameNeeded(why) | SkillError::NotASkill(why) => {
            CharacterError::Invalid(why)
        }
        SkillError::Store(why) => CharacterError::Store(why),
    }
}

/// The records a screen of characters shows, as the store keeps them.
#[derive(Debug, Default, PartialEq, Eq)]
struct Held {
    characters: Vec<(String, String)>,
    choices: Vec<CharacterChoice>,
    libraries: Vec<(String, String)>,
}

impl Held {
    fn read(store: &AppStore) -> Result<Self, String> {
        Ok(Self {
            characters: store.all(Records::Characters)?,
            choices: store.character_choices()?,
            libraries: store.all(Records::SkillLibraries)?,
        })
    }
}

/// Every character of the person.
pub struct Characters {
    chat: Arc<Chat>,
    councils: Arc<Councils>,
    skills: Arc<Skills>,
    store: Lazy,
    /// The records at the last look.
    seen: Mutex<Held>,
}

/// An example a change names must be one of the contract's.
fn check_example(change: &Value) -> Result<(), CharacterError> {
    match change.get("example") {
        Some(Value::String(e)) if !values("CHARACTER_EXAMPLES").contains(&e.as_str()) => {
            Err(CharacterError::Invalid(format!(
                "{e} is not an example: the examples are {}",
                values("CHARACTER_EXAMPLES").join(", ")
            )))
        }
        _ => Ok(()),
    }
}

fn record(c: &Character) -> Result<String, CharacterError> {
    serde_json::to_string(&c.to_json()).map_err(|e| CharacterError::Store(e.to_string()))
}

/// Every character `store` keeps, oldest first, with the person's and the projects' choices.
///
/// # Errors
/// A character or a choice cannot be read.
pub fn book_in(store: &AppStore) -> Result<Book, String> {
    let mut characters = store
        .all(Records::Characters)?
        .iter()
        .map(|(id, text)| {
            serde_json::from_str::<Value>(text)
                .map_err(|e| format!("the character {id} is not JSON: {e}"))
                .and_then(|v| Character::from_json(&v))
        })
        .collect::<Result<Vec<_>, _>>()?;
    characters.sort_by(|a, b| (&a.created_at, &a.id).cmp(&(&b.created_at, &b.id)));
    let mut book = Book {
        characters,
        person: None,
        projects: BTreeMap::new(),
    };
    let ids = Ids::read();
    for c in store.character_choices()? {
        let character = c.character.clone().unwrap_or_default();
        match Scope::from_key(&c.scope) {
            Some(Scope::Person) => book.person = Some(character),
            Some(Scope::Project) => match ids.replaced(&c.target) {
                // The project's own choice stands before one made for another folder of it.
                Some(project) => {
                    book.projects.entry(project).or_insert(character);
                }
                None => {
                    book.projects.insert(c.target, character);
                }
            },
            _ => {
                return Err(format!(
                    "a choice of character in the scope {} is not one the app keeps",
                    c.scope
                ))
            }
        }
    }
    Ok(book)
}

/// A character made from `change` under an id `book` does not have.
fn made(book: &Book, change: &Value) -> Result<Character, CharacterError> {
    check_example(change)?;
    let mut id = crate::record::ids::random_id();
    while book.find(&id).is_some() {
        id = crate::record::ids::random_id();
    }
    Character::create(&id, &crate::system::clock::utc_millis(), change)
        .map_err(CharacterError::Invalid)
}

/// Every skill `now` has that `was` did not is one `skills` offers. One it already had is kept as
/// it is even when its source is gone, so the person sees it missing and decides.
fn check_added_skills(
    skills: &Skills,
    was: Option<&Character>,
    now: &Character,
) -> Result<(), CharacterError> {
    let had = |s: &&domain::CharacterSkill| {
        was.is_some_and(|w| w.skills.iter().any(|o| o.skill == s.skill))
    };
    let added: Vec<_> = now.skills.iter().filter(|s| !had(s)).collect();
    if added.is_empty() {
        return Ok(());
    }
    let listing = skills.listing().map_err(from_skills)?;
    match added.iter().find(|s| listing.find(&s.skill).is_none()) {
        Some(s) => Err(CharacterError::Invalid(listing.no_skill(&s.skill))),
        None => Ok(()),
    }
}

/// The most letters and digits a character's mark holds; an emoji holds none.
const MARK_LETTERS: usize = 2;

/// A mark `now` has that `was` did not fits the round sign beside its name.
fn check_new_mark(was: Option<&Character>, now: &Character) -> Result<(), CharacterError> {
    let is_kept = was.is_some_and(|w| w.avatar == now.avatar);
    if is_kept || now.avatar.chars().filter(|c| c.is_alphanumeric()).count() <= MARK_LETTERS {
        return Ok(());
    }
    Err(CharacterError::Invalid(format!(
        "{:?} is too long for a character's mark: give one emoji, or one or two letters",
        now.avatar
    )))
}

/// Every agent `now` prefers that `was` did not is one Nightshift knows. One it already preferred
/// is kept as it is, so the person sees it and decides.
fn check_added_seats(was: Option<&Character>, now: &Character) -> Result<(), CharacterError> {
    let had = |host: &str| was.is_some_and(|w| w.preferred_seats.iter().any(|s| s.host == host));
    now.preferred_seats
        .iter()
        .find(|s| !had(&s.host) && !hosts::known(&s.host))
        .map_or(Ok(()), |s| {
            Err(CharacterError::Invalid(hosts::no_host(&s.host)))
        })
}

fn put(store: &AppStore, c: &Character) -> Result<(), CharacterError> {
    store
        .put(Records::Characters, &c.id, &record(c)?)
        .map_err(CharacterError::Store)
}

/// Make a character in `store` from `change`, from an example or from nothing, with skills that
/// `skills` offers.
///
/// # Errors
/// A field that cannot take its value, an example that is not one, an agent there is none of, a
/// skill no source offers, no name, or a store that cannot be read or written.
pub fn create_in(
    store: &AppStore,
    skills: &Skills,
    change: &Value,
) -> Result<Character, CharacterError> {
    let made = made(&book_in(store).map_err(CharacterError::Store)?, change)?;
    check_new_mark(None, &made)?;
    check_added_seats(None, &made)?;
    check_added_skills(skills, None, &made)?;
    put(store, &made)?;
    Ok(made)
}

/// Change the character `id` in `store`: each field `change` names is set, the rest stay. Its id
/// stays, so everything it did keeps pointing at it; what was recorded keeps the name it had then.
/// A retired character is kept and takes no new work.
///
/// # Errors
/// No such character, a field that cannot take its value, an added agent there is none of, an
/// added skill no source offers, or a store that cannot be read or written.
pub fn change_in(
    store: &AppStore,
    skills: &Skills,
    id: &str,
    change: &Value,
) -> Result<Character, CharacterError> {
    check_example(change)?;
    let book = book_in(store).map_err(CharacterError::Store)?;
    let was = book
        .find(id)
        .ok_or_else(|| CharacterError::Unknown(id.to_owned()))?;
    let changed = was.changed(change).map_err(CharacterError::Invalid)?;
    check_new_mark(Some(was), &changed)?;
    check_added_seats(Some(was), &changed)?;
    check_added_skills(skills, Some(was), &changed)?;
    put(store, &changed)?;
    Ok(changed)
}

impl Characters {
    /// The characters kept in `app_folder`, read by `chat`'s conversations and by `councils`,
    /// with the skills `skills` holds.
    #[must_use]
    pub fn new(
        chat: &Arc<Chat>,
        councils: &Arc<Councils>,
        skills: &Arc<Skills>,
        app_folder: PathBuf,
    ) -> Arc<Self> {
        let characters = Arc::new(Self {
            chat: Arc::clone(chat),
            councils: Arc::clone(councils),
            skills: Arc::clone(skills),
            store: Lazy::new(app_folder),
            seen: Mutex::default(),
        });
        let source: Weak<dyn CharacterSource> =
            Arc::downgrade(&characters) as Weak<dyn CharacterSource>;
        chat.resolve_characters(source);
        characters
    }

    /// Read the characters kept from earlier runs of the app, and let every conversation see
    /// which one applies to it.
    ///
    /// # Errors
    /// A character or a choice cannot be read.
    pub fn load(&self) -> Result<(), CharacterError> {
        self.is_news()?;
        self.chat.refresh_characters().map_err(from_chat)
    }

    /// Look at the characters, the choices and the libraries again: whether one is other than at
    /// the last look, whoever changed it, the app or `ns character`. Every conversation then sees
    /// which character applies to it.
    ///
    /// # Errors
    /// A record cannot be read.
    pub fn look_again(&self) -> Result<bool, CharacterError> {
        let news = self.is_news()?;
        if news {
            self.chat.refresh_characters().map_err(from_chat)?;
        }
        Ok(news)
    }

    /// Whether the records are other than at the last look, which this one becomes.
    fn is_news(&self) -> Result<bool, CharacterError> {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let now = self.with_store(Held::read)?;
        let news = *seen != now;
        *seen = now;
        Ok(news)
    }

    fn with_store<T>(
        &self,
        work: impl FnOnce(&AppStore) -> Result<T, String>,
    ) -> Result<T, CharacterError> {
        self.store.with(work).map_err(CharacterError::Store)
    }

    /// Every character, oldest first, with the person's and the projects' choices.
    ///
    /// # Errors
    /// A character or a choice cannot be read.
    pub fn book(&self) -> Result<Book, CharacterError> {
        self.with_store(book_in)
    }

    /// Every character and the person's choices, as the contract's `CharactersResponse` shapes
    /// them.
    ///
    /// # Errors
    /// A character or a choice cannot be read.
    pub fn list(&self) -> Result<Value, CharacterError> {
        let book = self.book()?;
        Ok(json!({
            "characters": book.characters.iter().map(Character::to_json).collect::<Vec<_>>(),
            "personDefault": book.person,
            "projects": book.projects,
        }))
    }

    /// Make a character; see [`create_in`].
    ///
    /// # Errors
    /// Those of [`create_in`].
    pub fn create(&self, change: &Value) -> Result<Character, CharacterError> {
        self.with_store(|store| Ok(create_in(store, &self.skills, change)))?
    }

    /// Change a character, and let every conversation see it; see [`change_in`].
    ///
    /// # Errors
    /// Those of [`change_in`].
    pub fn change(&self, id: &str, change: &Value) -> Result<Character, CharacterError> {
        let changed = self.with_store(|store| Ok(change_in(store, &self.skills, id, change)))??;
        self.chat.refresh_characters().map_err(from_chat)?;
        Ok(changed)
    }

    /// Make a choice of character in one scope, or clear it.
    ///
    /// # Errors
    /// A character that is gone or retired, a scope without the target it needs, no such
    /// project, conversation, council or participant, or a record that cannot be kept.
    pub fn choose(&self, choice: &Choice) -> Result<(), CharacterError> {
        let target = || {
            choice.target.clone().ok_or_else(|| {
                CharacterError::Invalid(format!(
                    "a choice for a {} names its target",
                    choice.scope.key()
                ))
            })
        };
        // What `replaced` names gives way: the project's choice as another folder of it had it.
        let kept = |target: String, replaced: &[String]| {
            if let Some(c) = &choice.character {
                self.book()?.usable(c).map_err(CharacterError::Invalid)?;
            }
            let choice_for = |target: String, character: Option<String>| CharacterChoice {
                scope: choice.scope.key().to_owned(),
                target,
                council: String::new(),
                character,
            };
            self.with_store(|store| {
                for other in replaced {
                    store.choose_character(&choice_for(other.clone(), None))?;
                }
                store.choose_character(&choice_for(target, choice.character.clone()))
            })?;
            self.chat.refresh_characters().map_err(from_chat)
        };
        match choice.scope {
            Scope::Person => kept(String::new(), &[]),
            Scope::Project => {
                let named = target()?;
                let project = super::projects::by_id(&named)
                    .map_err(CharacterError::Store)?
                    .ok_or_else(|| CharacterError::Invalid(super::find::no_project(&named)))?;
                kept(project.id, &project.other_ids)
            }
            Scope::Session => self
                .chat
                .choose_character(&target()?, choice.character.clone())
                .map(drop)
                .map_err(from_chat),
            Scope::Participant => {
                let council = choice.council.clone().ok_or_else(|| {
                    CharacterError::Invalid("a choice for a participant names its council".into())
                })?;
                self.councils
                    .rename(
                        &council,
                        &target()?,
                        &Renaming {
                            character: Some(choice.character.clone()),
                            ..Renaming::default()
                        },
                    )
                    .map_err(from_council)
            }
        }
    }

    /// The character that applies to a conversation of `project` with `narrow`, its own or a
    /// participant's choice, and where it was chosen.
    ///
    /// # Errors
    /// The characters cannot be read.
    pub fn effective(
        &self,
        project: Option<&str>,
        narrow: Option<(Scope, &str)>,
    ) -> Result<domain::Applied, CharacterError> {
        Ok(domain::Applied::of(self.book()?.effective(narrow, project)))
    }

    /// What a character did, as it was recorded at the time: every conversation that acted as
    /// it, with the name, host and model of each time it began to, and every council participant
    /// given it. Newest first.
    ///
    /// # Errors
    /// No such character, or the records cannot be read.
    pub fn work(&self, id: &str) -> Result<Vec<Work>, CharacterError> {
        if self.book()?.find(id).is_none() {
            return Err(CharacterError::Unknown(id.to_owned()));
        }
        let events =
            self.with_store(|store| store.events_naming(domain::EVENT_KIND, "character", id))?;
        let mut work = Vec::new();
        for (session, kept) in events {
            let acting = serde_json::from_str::<Value>(&kept.json)
                .ok()
                .and_then(|v| domain::Acting::from_json(&v))
                .ok_or_else(|| {
                    CharacterError::Store(format!(
                        "a character event of the conversation {session} cannot be read: {}",
                        kept.json
                    ))
                })?;
            let title = self
                .chat
                .session(&session)
                .map(|s| s.title)
                .map_err(from_chat)?;
            work.push(Work {
                kind: WorkKind::Session,
                id: session,
                council: None,
                title,
                host: acting.host,
                model: acting.model,
                name_then: acting.name.unwrap_or_default(),
                at: kept.at,
            });
        }
        work.extend(self.councils.bound_to(id));
        Ok(domain::newest_first(work))
    }
}

impl CharacterSource for Characters {
    fn book(&self) -> Result<Book, String> {
        Self::book(self).map_err(|e| format!("{e:?}"))
    }

    fn brief(&self, c: &Character) -> Result<String, String> {
        let offered = self
            .skills
            .offered(c.enabled_skills())
            .map_err(|e| format!("reading the skills of {} failed: {e:?}", c.name))?;
        Ok(domain::brief(c, &offered))
    }

    fn chosen(&self, refs: &[SkillRef]) -> Result<Vec<Chosen>, String> {
        self.skills
            .chosen(refs)
            .map_err(|e| format!("reading the chosen skills failed: {e}"))
    }

    fn not_offered(&self, refs: &[SkillRef]) -> Result<Option<String>, String> {
        let listing = self.skills.listing().map_err(|e| e.to_string())?;
        Ok(refs
            .iter()
            .find(|r| listing.find(r).is_none())
            .map(|r| listing.no_skill(r)))
    }
}
