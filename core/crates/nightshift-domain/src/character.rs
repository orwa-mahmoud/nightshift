//! Characters: optional, persistent identities a person gives the agents they work with, which one
//! applies where, and what an agent acting as one is told. A character shapes how its agent is
//! addressed and asked to work; it confers no privilege, and nothing here chooses a host, a
//! connection, a model or a right.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::agent_identity::Seat;
use crate::fits;
use crate::skill::SkillRef;

/// The kind a conversation's character event is kept under.
pub const EVENT_KIND: &str = "character";

/// What an agent is told when the conversation leaves a character for none.
pub const NO_CHARACTER: &str = "From here on you act as no particular character: set aside the name, instructions and skills you were given for one earlier.";

/// Where a character is chosen. The narrowest choice made applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The person's own default, everywhere.
    Person,
    /// Every conversation of one project.
    Project,
    /// One conversation.
    Session,
    /// One participant of a planning council.
    Participant,
}

impl Scope {
    /// The contract's key for the scope.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Project => "project",
            Self::Session => "session",
            Self::Participant => "participant",
        }
    }

    /// The scope its contract key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "person" => Self::Person,
            "project" => Self::Project,
            "session" => Self::Session,
            "participant" => Self::Participant,
            _ => return None,
        })
    }
}

/// A skill a character has: which one, by its source and key, and whether it is in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterSkill {
    pub skill: SkillRef,
    /// A skill kept but not enabled is not offered to the agent.
    pub enabled: bool,
}

impl CharacterSkill {
    fn from_json(v: &Value) -> Option<Self> {
        let text = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
        };
        Some(Self {
            skill: SkillRef {
                source: text("source")?,
                key: text("key")?,
            },
            enabled: v.get("enabled")?.as_bool()?,
        })
    }

    /// As the app contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "source": self.skill.source, "key": self.skill.key, "enabled": self.enabled })
    }
}

/// One character, as the person made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    /// Stable: independent of its name, model, host, provider and every session it is used in.
    pub id: String,
    pub name: String,
    /// How it thinks and works: the one text the agent is told when it acts as this character.
    pub instructions: String,
    pub avatar: String,
    /// Seats it prefers, as suggestions the person applies; none is applied by the character.
    pub preferred_seats: Vec<Seat>,
    /// Its skills, each by source and key, in the order the person gave them.
    pub skills: Vec<CharacterSkill>,
    /// The example it was started from, when it was.
    pub example: Option<String>,
    /// A retired character applies to no new work; everything it did keeps its name.
    pub retired: bool,
    pub created_at: String,
}

/// A field of a character change that cannot take the value it was given, and why.
fn refused(field: &str, why: &str) -> String {
    format!("{field} {why}")
}

fn text_of(field: &str, v: &Value) -> Result<String, String> {
    v.as_str()
        .map(str::to_owned)
        .ok_or_else(|| refused(field, "must be text"))
}

/// Text that ends a sentence: as written when it ends in a stop, else with one added.
fn sentence(text: &str) -> String {
    let t = text.trim();
    if t.ends_with(['.', '!', '?']) {
        t.to_owned()
    } else {
        format!("{t}.")
    }
}

/// The fields a character kept before it had one text: its description, specialties and style.
const EARLIER_FIELDS: [&str; 3] = ["description", "specialties", "style"];

/// A kept record's one instructions text: a record written before characters had one text has
/// its description, its instructions, its specialties and its style, in that order, each
/// paragraph only when it says something, so the person reads and edits all of it in one place.
fn instructions_of(record: &Map<String, Value>) -> Result<String, String> {
    if !EARLIER_FIELDS.iter().any(|k| record.contains_key(*k)) {
        return record
            .get("instructions")
            .map_or_else(|| Ok(String::new()), |v| text_of("instructions", v));
    }
    let text = |k: &str| {
        record
            .get(k)
            .map_or_else(|| Ok(String::new()), |v| text_of(k, v))
            .map(|t| t.trim().to_owned())
    };
    let specialties = match record.get("specialties") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .and_then(|all| {
                all.iter()
                    .map(|s| s.as_str().map(str::trim))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or_else(|| refused("specialties", "must be a list of text"))?
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
    };
    let style = text("style")?;
    let parts = [
        text("description")?,
        text("instructions")?,
        if specialties.is_empty() {
            String::new()
        } else {
            sentence(&format!("Specialties: {}", specialties.join(", ")))
        },
        if style.is_empty() {
            String::new()
        } else {
            sentence(&format!("Style: {style}"))
        },
    ];
    Ok(parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n"))
}

impl Character {
    /// A character made from `change`, under `id` and made at `at`. One started from an example
    /// and given no name is named after the example.
    ///
    /// # Errors
    /// A field that cannot take its value, or no name, by its name.
    pub fn create(id: &str, at: &str, change: &Value) -> Result<Self, String> {
        let blank = Self {
            id: id.to_owned(),
            name: String::new(),
            instructions: String::new(),
            avatar: String::new(),
            preferred_seats: Vec::new(),
            skills: Vec::new(),
            example: None,
            retired: false,
            created_at: at.to_owned(),
        };
        let mut made = blank.with(change)?;
        if change.get("name").is_none() {
            if let Some(example) = &made.example {
                made.name.clone_from(example);
            }
        }
        made.checked()
    }

    /// This character with each field `change` names set, and the rest as they are.
    ///
    /// # Errors
    /// A field that is not one, or cannot take its value, by its name; or a name left blank.
    pub fn changed(&self, change: &Value) -> Result<Self, String> {
        self.clone().with(change)?.checked()
    }

    fn with(mut self, change: &Value) -> Result<Self, String> {
        let fields = change
            .as_object()
            .ok_or_else(|| "a character change is an object".to_owned())?;
        for (key, v) in fields {
            match key.as_str() {
                "name" => text_of(key, v)?.trim().clone_into(&mut self.name),
                "instructions" => self.instructions = text_of(key, v)?,
                "avatar" => self.avatar = text_of(key, v)?,
                "preferredSeats" => {
                    self.preferred_seats = v
                        .as_array()
                        .and_then(|all| all.iter().map(Seat::from_json).collect::<Option<Vec<_>>>())
                        .ok_or_else(|| {
                            refused(key, "must be a list of seats, each naming its host")
                        })?;
                }
                "skills" => self.skills = skills_of(v)?,
                "example" => {
                    self.example = match v {
                        Value::Null => None,
                        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
                        _ => return Err(refused(key, "must be an example's name or null")),
                    };
                }
                "retired" => {
                    self.retired = v
                        .as_bool()
                        .ok_or_else(|| refused(key, "must be true or false"))?;
                }
                other => return Err(format!("{other} is not a field of a character")),
            }
        }
        Ok(self)
    }

    /// A name that is a line of text, not blank: it heads the character's notes in a transcript.
    fn checked(self) -> Result<Self, String> {
        if self.name.is_empty() {
            return Err(refused("name", "is required and cannot be blank"));
        }
        if self.name.contains(['\n', '\r']) {
            return Err(refused("name", "must be one line"));
        }
        Ok(self)
    }

    /// The skills it has that are in use, in its order.
    pub fn enabled_skills(&self) -> impl Iterator<Item = &SkillRef> {
        self.skills.iter().filter(|s| s.enabled).map(|s| &s.skill)
    }

    /// The character as the app contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id, "name": self.name, "instructions": self.instructions,
            "avatar": self.avatar,
            "preferredSeats": self.preferred_seats.iter().map(Seat::to_json).collect::<Vec<_>>(),
            "skills": self.skills.iter().map(CharacterSkill::to_json).collect::<Vec<_>>(),
            "example": self.example, "retired": self.retired, "createdAt": self.created_at,
        })
    }

    /// A character from its kept record. A record kept before characters had one text has its
    /// description, specialties and style read into its instructions.
    ///
    /// # Errors
    /// The record lacks its id or when it was made, or a field cannot be read, by its name.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let id = v
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "a character's record lacks its id".to_owned())?;
        let at = v
            .get("createdAt")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("the character {id} lacks when it was made"))?;
        let record = v.as_object().cloned().unwrap_or_default();
        let mut rest: Map<String, Value> = record
            .iter()
            .filter(|(k, _)| {
                !matches!(k.as_str(), "id" | "createdAt") && !EARLIER_FIELDS.contains(&k.as_str())
            })
            .map(|(k, f)| (k.clone(), f.clone()))
            .collect();
        let instructions =
            instructions_of(&record).map_err(|e| format!("the character {id}: {e}"))?;
        rest.insert("instructions".to_owned(), Value::String(instructions));
        Self::create(id, at, &Value::Object(rest)).map_err(|e| format!("the character {id}: {e}"))
    }
}

/// A character's skills from a change: each names its source, its key and whether it is enabled,
/// and no skill is named twice.
fn skills_of(v: &Value) -> Result<Vec<CharacterSkill>, String> {
    let all = v
        .as_array()
        .and_then(|all| {
            all.iter()
                .map(CharacterSkill::from_json)
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| {
            refused(
                "skills",
                "must be a list of skills, each naming its source, its key and whether it is enabled",
            )
        })?;
    let mut seen = std::collections::BTreeSet::new();
    for s in &all {
        if !seen.insert(&s.skill) {
            return Err(refused(
                "skills",
                &format!(
                    "names the skill {} of {} twice",
                    s.skill.key, s.skill.source
                ),
            ));
        }
    }
    Ok(all)
}

/// A skill as an agent is offered it: its key, the source it comes from, what it is for, and the
/// `SKILL.md` that holds its instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub key: String,
    pub source: String,
    pub description: String,
    pub file: String,
}

/// What an agent is told when it starts to act as `c`: its name, its instructions when it has
/// them, and the skills it is offered, each once.
#[must_use]
pub fn brief(c: &Character, skills: &[Offered]) -> String {
    let mut parts = vec![format!("From here on you act as {}.", c.name)];
    if !c.instructions.trim().is_empty() {
        parts.push(c.instructions.trim().to_owned());
    }
    if !skills.is_empty() {
        let mut list = vec![
            "You have these skills. When the work calls for one, read its instructions in the SKILL.md named beside it first; the files they mention are in that file's folder.".to_owned(),
        ];
        list.extend(skills.iter().map(|s| {
            format!(
                "- {} ({}): {} — {}",
                s.key,
                s.source,
                s.description.trim(),
                s.file
            )
        }));
        parts.push(list.join("\n"));
    }
    parts.join("\n\n")
}

/// What an agent of a shift is told of the character `name` it works as, beside its role: the
/// character's `instructions`, and each skill of this assignment by its key and what it is for.
/// A skill's own text is not there: `command` reads one, given the skill's source and key. Empty
/// when the assignment has neither a character nor a skill.
#[must_use]
pub fn shift_brief(
    name: Option<&str>,
    instructions: &str,
    skills: &[(SkillRef, String)],
    command: &str,
) -> String {
    let mut parts = Vec::new();
    if let Some(name) = name {
        parts.push(format!("In this shift you act as {name}. That says how you think and work; your role, your item, the contract and what you may change stay as they are."));
        if !instructions.trim().is_empty() {
            parts.push(instructions.trim().to_owned());
        }
    }
    if !skills.is_empty() {
        let mut list = vec![format!("You have these skills for this assignment. When the work calls for one, read its instructions first with `{command} <source/key>`; a file they mention is read with the same command and the file's path after the key. Leave the others unread.")];
        list.extend(skills.iter().map(|(skill, description)| {
            format!(
                "- {}: {}",
                crate::assignment::skill_words(skill),
                description.split_whitespace().collect::<Vec<_>>().join(" ")
            )
        }));
        parts.push(list.join("\n"));
    }
    parts.join("\n\n")
}

/// The person's characters and the choices they made beyond a single conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book {
    pub characters: Vec<Character>,
    /// The person's own default.
    pub person: Option<String>,
    /// The person's choice for each project, by project id.
    pub projects: BTreeMap<String, String>,
}

impl Book {
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&Character> {
        self.characters.iter().find(|c| c.id == id)
    }

    /// That no character has the id `said`, and the ones there are that `meant` says it can be.
    #[must_use]
    pub fn no_character(&self, said: &str, meant: impl Fn(&Character) -> bool) -> String {
        let there = self.characters.iter().filter(|c| meant(c));
        fits::CHARACTER.refusal(said, there.map(|c| fits::titled(&c.id, &c.name)))
    }

    /// The character `id` when it can be chosen for new work.
    ///
    /// # Errors
    /// No such character, or it is retired, in words a person reads.
    pub fn usable(&self, id: &str) -> Result<&Character, String> {
        match self.find(id) {
            None => Err(self.no_character(id, |c| !c.retired)),
            Some(c) if c.retired => Err(format!(
                "{} is retired, and a retired character takes no new work",
                c.name
            )),
            Some(c) => Ok(c),
        }
    }

    /// The character that applies, and where it was chosen: the narrow choice (a conversation's
    /// or a council participant's) when made, else the project's, else the person's own. The
    /// first choice made decides: a character it names that is retired or gone applies to
    /// nothing, and no wider choice stands in for it.
    #[must_use]
    pub fn effective(
        &self,
        narrow: Option<(Scope, &str)>,
        project: Option<&str>,
    ) -> Option<(&Character, Scope)> {
        let (from, id) = narrow
            .or_else(|| {
                project
                    .and_then(|p| self.projects.get(p))
                    .map(|c| (Scope::Project, c.as_str()))
            })
            .or_else(|| self.person.as_deref().map(|c| (Scope::Person, c)))?;
        self.find(id).filter(|c| !c.retired).map(|c| (c, from))
    }
}

/// The character that applies somewhere and where that choice was made; none by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    pub character: Option<String>,
    pub from: Option<Scope>,
}

impl Applied {
    /// What `found`, an effective character, names.
    #[must_use]
    pub fn of(found: Option<(&Character, Scope)>) -> Self {
        found.map_or_else(Self::default, |(c, from)| Self {
            character: Some(c.id.clone()),
            from: Some(from),
        })
    }

    /// As the contract's `EffectiveCharacter` shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "character": self.character, "from": self.from.map(Scope::key) })
    }
}

/// From one point of a conversation, who acts: the character, or none, by its id and its name
/// then, and the host and model it acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acting {
    pub character: Option<String>,
    pub name: Option<String>,
    pub host: String,
    pub model: Option<String>,
}

impl Acting {
    /// As the contract's `character` chat event shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "kind": EVENT_KIND, "character": self.character, "name": self.name, "host": self.host, "model": self.model })
    }

    /// A kept `character` event read back; `None` for any other event.
    #[must_use]
    pub fn from_json(v: &Value) -> Option<Self> {
        if v.get("kind")?.as_str()? != EVENT_KIND {
            return None;
        }
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            character: s("character"),
            name: s("name"),
            host: s("host")?,
            model: s("model"),
        })
    }

    /// Whether it is the same character under the same name as `other`, whatever the seat.
    #[must_use]
    pub fn same_character(&self, other: &Self) -> bool {
        self.character == other.character && self.name == other.name
    }
}

/// What a piece of work a character did is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkKind {
    Session,
    Participant,
}

/// One piece of work a character did, as it was recorded at the time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub kind: WorkKind,
    /// The session's id, or the participant's.
    pub id: String,
    /// The participant's council.
    pub council: Option<String>,
    pub title: String,
    pub host: String,
    pub model: Option<String>,
    /// The character's name when it was chosen there.
    pub name_then: String,
    pub at: String,
}

impl Work {
    /// As the contract's `CharacterWork` shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let kind = match self.kind {
            WorkKind::Session => "session",
            WorkKind::Participant => "participant",
        };
        json!({
            "kind": kind, "id": self.id, "council": self.council, "title": self.title,
            "host": self.host, "model": self.model, "nameThen": self.name_then, "at": self.at,
        })
    }
}

/// Work, newest first.
#[must_use]
pub fn newest_first(mut work: Vec<Work>) -> Vec<Work> {
    work.sort_by(|a, b| b.at.cmp(&a.at));
    work
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(id: &str, change: &Value) -> Character {
        Character::create(id, "2026-12-13T08:00:00.000Z", change).expect("it is made")
    }

    fn book() -> Book {
        Book {
            characters: vec![
                made("a1", &json!({ "name": "Ada" })),
                made("b2", &json!({ "name": "Bo" })),
                made("c3", &json!({ "name": "Cy" })),
                made("r4", &json!({ "name": "Old", "retired": true })),
            ],
            person: Some("a1".into()),
            projects: BTreeMap::from([("p1".into(), "b2".into()), ("p2".into(), "r4".into())]),
        }
    }

    fn of(found: Option<(&Character, Scope)>) -> Option<(&str, Scope)> {
        found.map(|(c, s)| (c.id.as_str(), s))
    }

    #[test]
    fn the_narrowest_choice_made_applies_and_a_retired_one_resolves_to_none() {
        let b = book();
        assert_eq!(of(b.effective(None, None)), Some(("a1", Scope::Person)));
        assert_eq!(
            of(b.effective(None, Some("p9"))),
            Some(("a1", Scope::Person))
        );
        assert_eq!(
            of(b.effective(None, Some("p1"))),
            Some(("b2", Scope::Project))
        );
        assert_eq!(
            of(b.effective(Some((Scope::Session, "c3")), Some("p1"))),
            Some(("c3", Scope::Session))
        );
        assert_eq!(
            of(b.effective(Some((Scope::Participant, "c3")), None)),
            Some(("c3", Scope::Participant))
        );
        // A retired or unknown character decides, and applies to nothing: the person's default
        // does not stand in for it.
        assert_eq!(of(b.effective(None, Some("p2"))), None);
        assert_eq!(of(b.effective(Some((Scope::Session, "r4")), None)), None);
        assert_eq!(of(b.effective(Some((Scope::Session, "gone")), None)), None);
        assert_eq!(of(Book::default().effective(None, Some("p1"))), None);
        assert_eq!(
            Applied::of(b.effective(None, Some("p1"))).to_json(),
            json!({ "character": "b2", "from": "project" })
        );
        assert_eq!(
            Applied::default().to_json(),
            json!({ "character": null, "from": null })
        );
        assert!(b.usable("r4").is_err() && b.usable("gone").is_err());
        assert_eq!(b.usable("c3").map(|c| c.name.as_str()), Ok("Cy"));
    }

    #[test]
    fn the_brief_names_the_character_its_instructions_and_its_skills_once() {
        let bare = made("x", &json!({ "name": "Ada" }));
        assert_eq!(brief(&bare, &[]), "From here on you act as Ada.");
        let full = made(
            "y",
            &json!({ "name": "Ada", "instructions": "  A careful architect.\n\nName the trade-offs.  " }),
        );
        assert_eq!(
            brief(&full, &[]),
            "From here on you act as Ada.\n\nA careful architect.\n\nName the trade-offs."
        );
        let offered = [Offered {
            key: "pdf".into(),
            source: "Team library".into(),
            description: "Fill PDF forms.".into(),
            file: "/lib/pdf/SKILL.md".into(),
        }];
        let told = brief(&full, &offered);
        assert!(
            told.ends_with("\n- pdf (Team library): Fill PDF forms. — /lib/pdf/SKILL.md"),
            "{told}"
        );
        assert_eq!(told.matches("Name the trade-offs.").count(), 1);
    }

    #[test]
    fn an_older_record_reads_its_description_specialties_and_style_into_its_instructions() {
        let older = json!({
            "id": "o", "createdAt": "2026-12-01T00:00:00.000Z", "name": "Ada",
            "description": "A careful architect.", "instructions": "Name the trade-offs before you choose.",
            "specialties": ["storage", " ", "APIs"], "style": "terse", "avatar": "A",
            "preferredSeats": [], "example": null, "retired": false,
        });
        let read = Character::from_json(&older).expect("it reads");
        assert_eq!(
            read.instructions,
            "A careful architect.\n\nName the trade-offs before you choose.\n\nSpecialties: storage, APIs.\n\nStyle: terse."
        );
        assert_eq!((read.avatar.as_str(), read.skills.len()), ("A", 0));
        // Kept again, it is in the one-text shape, and reads back the same.
        let kept = read.to_json();
        for gone in EARLIER_FIELDS {
            assert!(kept.get(gone).is_none(), "{gone} was kept");
        }
        assert_eq!(Character::from_json(&kept), Ok(read.clone()));
        let only_style =
            json!({ "id": "s", "createdAt": "t", "name": "Bo", "style": "Plain words!" });
        assert_eq!(
            Character::from_json(&only_style).map(|c| c.instructions),
            Ok("Style: Plain words!".to_owned())
        );
        let bad = json!({ "id": "b", "createdAt": "t", "name": "Cy", "specialties": "one" });
        assert!(Character::from_json(&bad).is_err());
    }

    #[test]
    fn a_character_keeps_its_skills_by_source_and_key_and_which_are_enabled() {
        let c = made(
            "k",
            &json!({ "name": "Ada", "skills": [
                { "source": "personal", "key": "pdf", "enabled": true },
                { "source": "lib1", "key": "pdf", "enabled": false },
            ] }),
        );
        assert_eq!(
            c.enabled_skills().collect::<Vec<_>>(),
            [&SkillRef {
                source: "personal".into(),
                key: "pdf".into()
            }]
        );
        assert_eq!(Character::from_json(&c.to_json()), Ok(c.clone()));
        for bad in [
            json!({ "skills": [{ "source": "personal", "key": "pdf" }] }),
            json!({ "skills": [{ "source": "", "key": "pdf", "enabled": true }] }),
            json!({ "skills": [
                { "source": "lib1", "key": "pdf", "enabled": true },
                { "source": "lib1", "key": "pdf", "enabled": false },
            ] }),
            json!({ "skills": {} }),
        ] {
            assert!(c.changed(&bad).is_err(), "{bad} was taken");
        }
    }

    #[test]
    fn a_change_sets_what_it_names_and_is_checked_field_by_field() {
        let from_example = made("e", &json!({ "example": "architect" }));
        assert_eq!(from_example.name, "architect");
        assert_eq!(from_example.example.as_deref(), Some("architect"));
        let renamed = from_example
            .changed(&json!({ "name": "  Ada  ", "instructions": "Plan first." }))
            .expect("it changes");
        assert_eq!((renamed.name.as_str(), renamed.id.as_str()), ("Ada", "e"));
        assert_eq!(renamed.example.as_deref(), Some("architect"));
        assert_eq!(renamed.instructions, "Plan first.");
        for bad in [
            json!({ "name": " " }),
            json!({ "name": "two\nlines" }),
            json!({ "name": 3 }),
            json!({ "specialties": ["a"] }),
            json!({ "description": "d" }),
            json!({ "style": "s" }),
            json!({ "preferredSeats": [{ "model": "m" }] }),
            json!({ "retired": "yes" }),
            json!({ "rank": "chief" }),
            json!([]),
        ] {
            assert!(renamed.changed(&bad).is_err(), "{bad} was taken");
        }
        assert!(
            Character::create("n", "t", &json!({})).is_err(),
            "a name is required"
        );
        let long = "x".repeat(100_000);
        assert!(renamed.changed(&json!({ "instructions": long })).is_ok());
        let seated = renamed
            .changed(&json!({ "preferredSeats": [{ "host": "claude", "connection": null, "model": "opus", "effort": null }] }))
            .expect("it changes");
        assert_eq!(Character::from_json(&seated.to_json()), Ok(seated));
    }

    #[test]
    fn a_character_event_reads_back_and_only_its_character_and_name_tell_a_change() {
        let acting = Acting {
            character: Some("a1".into()),
            name: Some("Ada".into()),
            host: "claude".into(),
            model: None,
        };
        let v = acting.to_json();
        assert_eq!(v["kind"], EVENT_KIND);
        assert_eq!(Acting::from_json(&v), Some(acting.clone()));
        assert_eq!(Acting::from_json(&json!({ "kind": "message" })), None);
        let moved = Acting {
            host: "codex".into(),
            ..acting.clone()
        };
        assert!(acting.same_character(&moved));
        let renamed = Acting {
            name: Some("Ada Two".into()),
            ..acting.clone()
        };
        assert!(!acting.same_character(&renamed));
    }
}
