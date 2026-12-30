//! What a plan's line says about one agent: the host it runs on with its model and effort, the
//! character it acts as, and the skills switched on or off for this assignment alone.
//!
//! ```text
//! claude model opus effort high as "Ada" (k3x9) with personal/pdf without 5f2c/web-search
//! cursor model grok as no character
//! as "Ada" (k3x9)
//! ```
//!
//! Each part may be left out, and a part left out is for a wider line or the project to say. A
//! character is named for the person who reads the line and identified by the id in brackets. A
//! skill is its source and its key; one that is not a plain word is written in quotes. The line
//! holds references only, never a character's instructions or a skill's text.

use std::fmt;

use serde_json::{json, Value};

use crate::agent_identity::{Seat, SEAT_PARTS};
use crate::review_limits::UnknownLimits;
use crate::reviewers::UnknownAgreement;
use crate::skill::SkillRef;
use crate::team;

const MODEL: &str = "model";
const EFFORT: &str = "effort";
const AS: &str = "as";
const WITH: &str = "with";
const WITHOUT: &str = "without";
/// What follows `as` when the agent acts as no character.
const NO_CHARACTER: [&str; 2] = ["no", "character"];

/// The character an assignment chooses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chosen {
    /// No character, whatever a wider line says.
    NoCharacter,
    Character {
        id: String,
        /// Its name when it was chosen.
        name: String,
    },
}

/// One skill switched on or off for an assignment, over what its character has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switch {
    pub skill: SkillRef,
    pub on: bool,
}

/// What one line says about its agent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Assignment {
    pub seat: Option<Seat>,
    pub character: Option<Chosen>,
    /// In the order written, each skill once.
    pub skills: Vec<Switch>,
}

/// Why an assignment cannot be read, naming the word at fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreadable {
    /// It says nothing.
    Empty,
    NotOneLine,
    /// `none`, where an agent is needed.
    NoAgent,
    /// A word where the agent belongs, which names none.
    UnknownAgent(String),
    UnknownWord(String),
    /// Nothing follows this word.
    Unfinished(String),
    /// The value after this word is not a name a host accepts.
    BadName {
        word: String,
        value: String,
    },
    /// A model or an effort with no agent before it.
    WithoutAgent(String),
    EffortWithoutModel,
    /// What follows `as` names no character.
    NotACharacter(String),
    /// What follows `with` or `without` is not a source and a key.
    NotASkill(String),
    /// Said more than once.
    Twice(String),
    /// The line that says how several Reviewers agree names no way to.
    Agreement(UnknownAgreement),
    /// The line that limits the rounds of review sets no limit.
    Limits(UnknownLimits),
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("it names no agent and no character"),
            Self::NotOneLine => f.write_str("it is more than one line"),
            Self::NoAgent => f.write_str("\"none\" is no agent"),
            Self::UnknownAgent(w) => write!(f, "{w:?} is not an agent Nightshift knows"),
            Self::UnknownWord(w) => write!(
                f,
                "cannot read {w:?}: after the agent come model, effort, as, with and without"
            ),
            Self::Unfinished(w) => write!(f, "nothing follows {w:?}"),
            Self::BadName { word, value } => write!(f, "{value:?} is not the name of a {word}"),
            Self::WithoutAgent(w) => write!(f, "{w:?} needs an agent before it"),
            Self::EffortWithoutModel => f.write_str("an effort needs a model"),
            Self::NotACharacter(w) => write!(
                f,
                "{w:?} names no character: write as \"Name\" (id), or as no character"
            ),
            Self::NotASkill(w) => write!(f, "{w:?} names no skill: write its source/key"),
            Self::Twice(w) => write!(f, "{w:?} is said twice"),
            Self::Agreement(why) => why.fmt(f),
            Self::Limits(why) => why.fmt(f),
        }
    }
}

impl std::error::Error for Unreadable {}

/// The length of the quoted text `text` opens with, its quotes included; `None` when the quote
/// is never closed.
fn quoted_len(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(at + 1),
            _ => {}
        }
    }
    None
}

/// The parts of `text` between any of `marks` or `words`, leaving those inside quotes alone.
pub(crate) fn split<'a>(text: &'a str, marks: &[char], words: &[&str]) -> Vec<&'a str> {
    let (mut parts, mut from, mut at) = (Vec::new(), 0, 0);
    // A quote opens only where a word does.
    let mut opens = true;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        if let Some(n) = (opens && c == '"').then(|| quoted_len(rest)).flatten() {
            at += n;
            continue;
        }
        let cut = if marks.contains(&c) {
            Some(c.len_utf8())
        } else {
            words
                .iter()
                .find(|w| rest.starts_with(**w))
                .map(|w| w.len())
        };
        if let Some(n) = cut {
            parts.push(&text[from..at]);
            at += n;
            from = at;
            opens = true;
        } else {
            at += c.len_utf8();
            opens = c.is_whitespace();
        }
    }
    parts.push(&text[from..]);
    parts
}

/// One word of a line, or a quoted text read.
enum Token<'a> {
    Word(&'a str),
    Quoted(String),
}

impl Token<'_> {
    fn text(&self) -> &str {
        match self {
            Self::Word(w) => w,
            Self::Quoted(t) => t,
        }
    }

    /// The word, when it is not in quotes.
    fn bare(&self) -> Option<&str> {
        match self {
            Self::Word(w) => Some(w),
            Self::Quoted(_) => None,
        }
    }
}

fn unescaped(inner: &str) -> String {
    let (mut out, mut escaped) = (String::new(), false);
    for c in inner.chars() {
        if c == '\\' && !escaped {
            escaped = true;
        } else {
            out.push(c);
            escaped = false;
        }
    }
    out
}

fn tokens(spec: &str) -> Vec<Token<'_>> {
    let (mut out, mut rest) = (Vec::new(), spec.trim_start());
    while !rest.is_empty() {
        let quoted = rest.starts_with('"').then(|| quoted_len(rest)).flatten();
        let end = quoted
            .or_else(|| rest.find(char::is_whitespace))
            .unwrap_or(rest.len());
        out.push(match quoted {
            Some(n) => Token::Quoted(unescaped(&rest[1..n - 1])),
            None => Token::Word(&rest[..end]),
        });
        rest = rest[end..].trim_start();
    }
    out
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A skill as a line writes it: bare when it is one plain word, else in quotes.
#[must_use]
pub fn skill_words(s: &SkillRef) -> String {
    let words = format!("{}/{}", s.source, s.key);
    let plain = words.ends_with(char::is_alphanumeric)
        && words
            .chars()
            .all(|c| c.is_alphanumeric() || "/._:@+-".contains(c));
    if plain {
        words
    } else {
        quoted(&words)
    }
}

/// The switches of `skills`, each skill once: the first of a skill stays, and later ones of the same
/// skill are left out.
#[must_use]
pub fn once(skills: impl IntoIterator<Item = Switch>) -> Vec<Switch> {
    let mut out = Vec::new();
    for switch in skills {
        if !out.iter().any(|held: &Switch| held.skill == switch.skill) {
            out.push(switch);
        }
    }
    out
}

/// The skills `words` list, as a line switches them: `with SOURCE/KEY` and `without SOURCE/KEY`.
///
/// # Errors
/// They are not only that, in words a person reads.
pub fn switches(words: &str) -> Result<Vec<Switch>, String> {
    match Assignment::read(words, &|_| false, &|_| false) {
        Ok(Assignment {
            character: None,
            skills,
            ..
        }) => Ok(skills),
        Err(
            e @ (Unreadable::Twice(_) | Unreadable::NotASkill(_) | Unreadable::Unfinished(_)),
        ) => Err(e.to_string()),
        _ => Err(format!(
            "{words:?} lists no skills: write with SOURCE/KEY for each one that is on, and without SOURCE/KEY for one it keeps switched off"
        )),
    }
}

/// The skill `words` name; a source's id holds no slash, so the first one ends it.
pub(crate) fn skill_of(words: &str) -> Option<SkillRef> {
    let (source, key) = words.split_once('/')?;
    (!source.trim().is_empty() && !key.trim().is_empty()).then(|| SkillRef {
        source: source.to_owned(),
        key: key.to_owned(),
    })
}

/// The id in `(id)`.
fn id_of(word: &str) -> Option<&str> {
    let id = word.strip_prefix('(')?.strip_suffix(')')?;
    (!id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))
    .then_some(id)
}

/// The character named after `as`.
fn chosen<'a>(words: &mut impl Iterator<Item = Token<'a>>) -> Result<Chosen, Unreadable> {
    let first = words
        .next()
        .ok_or_else(|| Unreadable::Unfinished(AS.to_owned()))?;
    let second = words.next();
    let after = second.as_ref().map_or("", Token::text);
    match &first {
        Token::Word(w) if [*w, after] == NO_CHARACTER => Ok(Chosen::NoCharacter),
        Token::Quoted(name) if !name.trim().is_empty() => id_of(after)
            .map(|id| Chosen::Character {
                id: id.to_owned(),
                name: name.clone(),
            })
            .ok_or_else(|| Unreadable::NotACharacter(format!("{name} {after}").trim().to_owned())),
        other => Err(Unreadable::NotACharacter(other.text().to_owned())),
    }
}

impl Assignment {
    /// The skills switched on.
    pub fn skills_on(&self) -> impl Iterator<Item = &SkillRef> {
        self.skills.iter().filter(|s| s.on).map(|s| &s.skill)
    }

    /// The id of the character it names.
    #[must_use]
    pub fn character_id(&self) -> Option<&str> {
        match &self.character {
            Some(Chosen::Character { id, .. }) => Some(id),
            _ => None,
        }
    }

    /// Whether it says anything about a character or a skill.
    #[must_use]
    pub fn shapes_its_agent(&self) -> bool {
        self.character.is_some() || !self.skills.is_empty()
    }

    /// What `spec` says, the words after its line's colon. `known` says whether a word names an
    /// agent, `name_ok` whether a model or effort is a name a host accepts.
    ///
    /// # Errors
    /// A word it cannot place, by that word.
    pub fn read(
        spec: &str,
        known: &dyn Fn(&str) -> bool,
        name_ok: &dyn Fn(&str) -> bool,
    ) -> Result<Self, Unreadable> {
        let spec = spec.trim();
        if spec.contains(['\n', '\r']) {
            return Err(Unreadable::NotOneLine);
        }
        let mut words = tokens(spec).into_iter().peekable();
        let mut out = Self::default();
        let opens_a_part = |t: &Token| matches!(t, Token::Word(AS | WITH | WITHOUT));
        match words.peek().ok_or(Unreadable::Empty)? {
            first if opens_a_part(first) => {}
            Token::Word("none") => return Err(Unreadable::NoAgent),
            Token::Word(w @ (MODEL | EFFORT)) => {
                return Err(Unreadable::WithoutAgent((*w).to_owned()))
            }
            Token::Word(word) if Seat::on(word).is_some_and(|s| known(&s.host)) => {
                out.seat = Seat::on(word);
                words.next();
            }
            other => return Err(Unreadable::UnknownAgent(other.text().to_owned())),
        }
        while let Some(word) = words.next() {
            match word {
                Token::Word(w @ (MODEL | EFFORT)) => {
                    let value = words
                        .next()
                        .ok_or_else(|| Unreadable::Unfinished(w.to_owned()))?;
                    let Some(name) = value.bare().filter(|v| name_ok(v)) else {
                        return Err(Unreadable::BadName {
                            word: w.to_owned(),
                            value: value.text().to_owned(),
                        });
                    };
                    let seat = out
                        .seat
                        .as_mut()
                        .ok_or_else(|| Unreadable::WithoutAgent(w.to_owned()))?;
                    let slot = if w == MODEL {
                        &mut seat.model
                    } else {
                        &mut seat.effort
                    };
                    *slot = Some(name.to_owned());
                }
                Token::Word(AS) => {
                    if out.character.is_some() {
                        return Err(Unreadable::Twice(AS.to_owned()));
                    }
                    out.character = Some(chosen(&mut words)?);
                }
                Token::Word(w @ (WITH | WITHOUT)) => {
                    let named = words
                        .next()
                        .ok_or_else(|| Unreadable::Unfinished(w.to_owned()))?;
                    let skill = skill_of(named.text())
                        .ok_or_else(|| Unreadable::NotASkill(named.text().to_owned()))?;
                    out.switch(skill, w == WITH)?;
                }
                other => return Err(Unreadable::UnknownWord(other.text().to_owned())),
            }
        }
        if out
            .seat
            .as_ref()
            .is_some_and(|s| s.effort.is_some() && s.model.is_none())
        {
            return Err(Unreadable::EffortWithoutModel);
        }
        Ok(out)
    }

    fn switch(&mut self, skill: SkillRef, on: bool) -> Result<(), Unreadable> {
        if self.skills.iter().any(|s| s.skill == skill) {
            return Err(Unreadable::Twice(format!("{}/{}", skill.source, skill.key)));
        }
        self.skills.push(Switch { skill, on });
        Ok(())
    }

    /// The assignment the app shapes as `v`: a seat's `host`, `model` and `effort`, `character` as
    /// its `id` and `name` or the word `none`, and `skills`, each with whether it is `on`. A part
    /// it does not have is not said.
    ///
    /// # Errors
    /// It is not one, in words a person reads.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let word = |v: &Value, key: &str| {
            v[key]
                .as_str()
                .filter(|s| !s.trim().is_empty() && !s.contains(['\n', '\r']))
                .map(str::to_owned)
        };
        let character = match &v["character"] {
            Value::Null => None,
            Value::String(s) if s == "none" => Some(Chosen::NoCharacter),
            c => {
                let id = word(c, "id").filter(|id| id_of(&format!("({id})")).is_some());
                let (Some(id), Some(name)) = (id, word(c, "name")) else {
                    return Err("a character is named by its id and its name, or is none".into());
                };
                Some(Chosen::Character { id, name })
            }
        };
        let mut out = Self {
            seat: None,
            character,
            skills: Vec::new(),
        };
        for s in v["skills"].as_array().into_iter().flatten() {
            let source = word(s, "source").filter(|source| !source.contains('/'));
            let (Some(source), Some(key), Some(on)) = (source, word(s, "key"), s["on"].as_bool())
            else {
                return Err("each skill names its source, its key and whether it is on".into());
            };
            out.switch(SkillRef { source, key }, on)
                .map_err(|e| e.to_string())?;
        }
        let names_a_seat = SEAT_PARTS.iter().any(|k| !v[*k].is_null());
        if names_a_seat || out == Self::default() {
            out.seat = Some(team::seat_of(v)?);
        }
        Ok(out)
    }

    /// As the app shapes it; see [`Self::from_json`].
    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut out = self
            .seat
            .as_ref()
            .map_or_else(|| json!({}), team::seat_json);
        match &self.character {
            None => {}
            Some(Chosen::NoCharacter) => out["character"] = json!("none"),
            Some(Chosen::Character { id, name }) => {
                out["character"] = json!({ "id": id, "name": name });
            }
        }
        if !self.skills.is_empty() {
            out["skills"] = self
                .skills
                .iter()
                .map(|s| json!({ "source": s.skill.source, "key": s.skill.key, "on": s.on }))
                .collect();
        }
        out
    }
}

impl fmt::Display for Assignment {
    /// The words its line holds after the colon, which read back as the same assignment.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seat = self.seat.as_ref().map(Seat::text);
        let character = self.character.as_ref().map(|c| match c {
            Chosen::NoCharacter => format!("{AS} {}", NO_CHARACTER.join(" ")),
            Chosen::Character { id, name } => format!("{AS} {} ({id})", quoted(name)),
        });
        let skills = self.skills.iter().map(|s| {
            let word = if s.on { WITH } else { WITHOUT };
            format!("{word} {}", skill_words(&s.skill))
        });
        let parts: Vec<String> = seat.into_iter().chain(character).chain(skills).collect();
        f.write_str(&parts.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(host: &str) -> bool {
        matches!(host, "claude" | "codex" | "cursor")
    }

    fn read(spec: &str) -> Result<Assignment, Unreadable> {
        Assignment::read(spec, &known, &crate::worker_choice::name_ok)
    }

    fn named(id: &str, name: &str) -> Chosen {
        Chosen::Character {
            id: id.into(),
            name: name.into(),
        }
    }

    fn switch(source: &str, key: &str, on: bool) -> Switch {
        Switch {
            skill: SkillRef {
                source: source.into(),
                key: key.into(),
            },
            on,
        }
    }

    #[test]
    fn a_line_says_its_agent_its_character_and_each_skill_and_reads_back_the_same() {
        let line = "claude model opus effort high as \"Ada\" (k3x9) with personal/pdf without 5f2c/web-search";
        let a = read(line).expect("it reads");
        assert_eq!(a.character, Some(named("k3x9", "Ada")));
        assert_eq!(
            a.skills,
            [
                switch("personal", "pdf", true),
                switch("5f2c", "web-search", false)
            ]
        );
        assert_eq!(a.to_string(), line);
        for line in [
            "cursor",
            "cursor model grok as no character",
            "as \"Ada\" (k3x9)",
            "as no character",
            "without personal/pdf",
        ] {
            let a = read(line).expect("it reads");
            assert_eq!(a.to_string(), line);
            assert_eq!(Assignment::from_json(&a.to_json()), Ok(a));
        }
    }

    #[test]
    fn a_name_or_a_key_of_any_characters_survives_the_line_and_the_lists_around_it() {
        for text in [
            "Ada; codex then claude after me, as \"B\" (b2b2)",
            "C:\\",
            "it's *bold*",
            "عائشة",
            "with none",
        ] {
            let a = Assignment {
                seat: None,
                character: Some(named("k3x9", text)),
                skills: vec![switch("personal", text, false)],
            };
            let line = a.to_string();
            assert_eq!(read(&line), Ok(a.clone()), "{line}");
            assert_eq!(Assignment::from_json(&a.to_json()), Ok(a), "{line}");
            let list = format!("{line}; codex then {line}");
            assert_eq!(
                split(&list, &[';', ','], &[" then ", " after "]),
                [line.as_str(), " codex", line.as_str()]
            );
        }
        assert_eq!(split("a \"b; c", &[';'], &[]), ["a \"b", " c"]);
    }

    #[test]
    fn a_word_that_cannot_be_placed_is_named() {
        let because = |spec: &str| read(spec).expect_err(spec);
        let text = str::to_owned;
        assert_eq!(because(" "), Unreadable::Empty);
        assert_eq!(because("none"), Unreadable::NoAgent);
        assert_eq!(because("vim"), Unreadable::UnknownAgent(text("vim")));
        assert_eq!(
            because("claude modle opus"),
            Unreadable::UnknownWord(text("modle"))
        );
        assert_eq!(
            because("claude as \"Ada\" (k3x9) quietly"),
            Unreadable::UnknownWord(text("quietly"))
        );
        assert_eq!(
            because("claude model"),
            Unreadable::Unfinished(text("model"))
        );
        assert_eq!(
            because("claude effort high"),
            Unreadable::EffortWithoutModel
        );
        assert_eq!(
            because("as \"Ada\" (k3x9) model opus"),
            Unreadable::WithoutAgent(text("model"))
        );
        assert_eq!(
            because("claude as Ada"),
            Unreadable::NotACharacter(text("Ada"))
        );
        assert_eq!(
            because("claude as \"Ada\" with a/b"),
            Unreadable::NotACharacter(text("Ada with"))
        );
        assert_eq!(
            because("claude with pdf"),
            Unreadable::NotASkill(text("pdf"))
        );
        assert_eq!(
            because("claude with a/b without a/b"),
            Unreadable::Twice(text("a/b"))
        );
        assert!(because("claude modle opus").to_string().contains("modle"));
    }
}
