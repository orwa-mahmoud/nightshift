//! Skills: list every source and its skills, read one with its instructions, make and change the
//! person's own, customize a library's as their own, find and import one from elsewhere on the
//! computer, and add or forget a library.

use serde_json::{json, Value};

use nightshift_application::app::contract::{error, path_match, status, text, value};
use nightshift_application::app::skills::SkillError;
use nightshift_domain::skill::SkillRef;

use super::{internal, Call};
use crate::{Answer, Shared};

fn failed(e: SkillError) -> Answer {
    match e {
        SkillError::Unknown(_) => Answer::not_found(),
        SkillError::Invalid(why) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        SkillError::NameNeeded(why) => {
            Answer::error(status("conflict"), error("skillNameNeeded"), Some(&why))
        }
        SkillError::NotASkill(why) => {
            Answer::error(status("badRequest"), error("notASkill"), Some(&why))
        }
        SkillError::Store(why) => internal("keeping the skills", &why),
    }
}

fn body(call: &Call) -> Value {
    serde_json::from_slice(call.body).unwrap_or(Value::Null)
}

fn answered(status_key: &str, done: Result<Value, SkillError>) -> Answer {
    done.map_or_else(failed, |v| Answer::json(status(status_key), &v))
}

fn one(status_key: &str, done: Result<Value, SkillError>) -> Answer {
    answered(status_key, done.map(|skill| json!({ "skill": skill })))
}

/// The skills' routes.
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let skills = &shared.skills;
    let path = crate::path_of(call.url);
    if path == value("SKILL_PATHS", "skills") {
        return match call.method {
            "GET" => Some(answered("ok", skills.list())),
            "POST" => Some(one("created", skills.create(&body(call)))),
            _ => None,
        };
    }
    if path == value("SKILL_PATHS", "customize") {
        return (call.method == "POST").then(|| one("created", skills.customize(&body(call))));
    }
    if path == value("SKILL_PATHS", "import") {
        let folder =
            nightshift_domain::url_text::query_value(call.url, text("FOUND_SKILLS_FOLDER_PARAM"));
        return match call.method {
            "GET" => Some(answered("ok", skills.found(folder.as_deref()))),
            "POST" => Some(answered("created", skills.import(&body(call)))),
            _ => None,
        };
    }
    if path == value("SKILL_PATHS", "libraries") {
        return (call.method == "POST").then(|| {
            let added = skills.add_library(&body(call));
            answered("created", added.and_then(|_| skills.list()))
        });
    }
    if let Some(holes) = path_match(value("SKILL_PATHS", "library"), path) {
        return (call.method == "DELETE").then(|| {
            let removed = skills.remove_library(&holes[0]);
            answered("ok", removed.and_then(|()| skills.list()))
        });
    }
    let holes = path_match(value("SKILL_PATHS", "skill"), path)?;
    let r = SkillRef {
        source: holes[0].clone(),
        key: holes[1].clone(),
    };
    match call.method {
        "GET" => Some(one("ok", skills.get(&r))),
        "PATCH" => Some(one("ok", skills.change(&r, &body(call)))),
        _ => None,
    }
}
