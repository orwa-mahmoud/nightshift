//! Characters: list and make them, change and retire one, read what one did, and choose one for
//! the person, a project, a conversation or a council participant.

use serde_json::{json, Value};

use nightshift_application::app::characters::{CharacterError, Choice};
use nightshift_application::app::contract::{error, path_match, status, value, values};
use nightshift_domain::character::{Character, Scope, Work};

use super::{internal, Call};
use crate::{Answer, Shared};

fn failed(e: CharacterError) -> Answer {
    match e {
        CharacterError::Unknown(_) => Answer::error(status("notFound"), error("notFound"), None),
        CharacterError::Invalid(why) => invalid(&why),
        CharacterError::Store(why) => internal("keeping the characters", &why),
    }
}

fn invalid(why: &str) -> Answer {
    Answer::error(status("badRequest"), error("invalidRequest"), Some(why))
}

fn body(call: &Call) -> Value {
    serde_json::from_slice(call.body).unwrap_or(Value::Null)
}

fn one(status_key: &str, made: Result<Character, CharacterError>) -> Answer {
    made.map_or_else(failed, |c| {
        Answer::json(status(status_key), &json!({ "character": c.to_json() }))
    })
}

/// A choice from a request: its scope, the target and council it names, and the character or
/// null.
fn choice(b: &Value) -> Result<Choice, Answer> {
    let scope = b
        .get("scope")
        .and_then(Value::as_str)
        .and_then(Scope::from_key)
        .ok_or_else(|| {
            invalid(&format!(
                "scope is one of {}",
                values("CHARACTER_SCOPES").join(", ")
            ))
        })?;
    let text = |k: &str| -> Result<Option<String>, Answer> {
        match b.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if !s.is_empty() => Ok(Some(s.clone())),
            Some(_) => Err(invalid(&format!("{k} is text"))),
        }
    };
    if b.get("character").is_none() {
        return Err(invalid(
            "a choice names its character, or null to clear the choice",
        ));
    }
    Ok(Choice {
        scope,
        target: text("target")?,
        council: text("council")?,
        character: text("character")?,
    })
}

fn listed(shared: &Shared) -> Answer {
    shared
        .characters
        .list()
        .map_or_else(failed, |l| Answer::json(status("ok"), &l))
}

/// The characters' routes.
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if path == value("CHARACTER_PATHS", "characters") {
        return match call.method {
            "GET" => Some(listed(shared)),
            "POST" => Some(one("created", shared.characters.create(&body(call)))),
            _ => None,
        };
    }
    if path == value("CHARACTER_PATHS", "choices") {
        return (call.method == "POST").then(|| match choice(&body(call)) {
            Ok(c) => match shared.characters.choose(&c) {
                Ok(()) => listed(shared),
                Err(e) => failed(e),
            },
            Err(a) => a,
        });
    }
    if let Some(holes) = path_match(value("CHARACTER_PATHS", "work"), path) {
        return (call.method == "GET").then(|| {
            shared.characters.work(&holes[0]).map_or_else(failed, |w| {
                Answer::json(
                    status("ok"),
                    &json!({ "work": w.iter().map(Work::to_json).collect::<Vec<_>>() }),
                )
            })
        });
    }
    let id = path_match(value("CHARACTER_PATHS", "character"), path)?;
    (call.method == "PATCH").then(|| one("ok", shared.characters.change(&id[0], &body(call))))
}
