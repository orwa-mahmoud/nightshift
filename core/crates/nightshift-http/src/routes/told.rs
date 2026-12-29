//! What each agent is told: the lists of a conversation and of a shift, every saved memory, and one
//! of their files read, changed or deleted.

use serde_json::{json, Value};

use nightshift_application::app::contract::{error, path_match, status, text, value};
use nightshift_application::app::told::ToldError;
use nightshift_domain::url_text::query_value;

use super::shifts::ready_project;
use super::{body, internal, refused, Call};
use crate::{Answer, Shared};

fn failed(e: ToldError) -> Answer {
    match e {
        ToldError::NotFound => Answer::not_found(),
        ToldError::Invalid(why) => refused(&why),
        ToldError::Changed => Answer::error(status("conflict"), error("fileChanged"), None),
        ToldError::Unreadable(why) => internal("reading what an agent is told", &why),
    }
}

fn answered(done: Result<Value, ToldError>) -> Answer {
    done.map_or_else(failed, |v| Answer::json(status("ok"), &v))
}

/// The routes of what each agent is told.
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let told = &shared.told;
    let path = crate::path_of(call.url);
    if path == value("TOLD_PATHS", "memories") {
        return (call.method == "GET").then(|| Answer::json(status("ok"), &told.memories()));
    }
    if path == value("TOLD_PATHS", "file") {
        let named = query_value(call.url, text("TOLD_FILE_PARAM"));
        return match call.method {
            "GET" => Some(named.map_or_else(Answer::not_found, |p| answered(told.file(&p)))),
            "DELETE" => Some(named.map_or_else(Answer::not_found, |p| {
                answered(told.delete(&p).map(|()| json!({})))
            })),
            "PUT" => {
                let change = body(call);
                let field = |key: &str| change.get(key).and_then(Value::as_str);
                Some(match (field("path"), field("text"), field("was")) {
                    (Some(path), Some(text), Some(was)) => answered(told.save(path, text, was)),
                    _ => refused("a change names its path, text and was"),
                })
            }
            _ => None,
        };
    }
    if let Some(holes) = path_match(value("TOLD_PATHS", "session"), path) {
        return (call.method == "GET").then(|| answered(told.of_session(&holes[0])));
    }
    let holes = path_match(value("TOLD_PATHS", "shift"), path)?;
    (call.method == "GET").then(|| {
        ready_project(&holes[0]).map_or_else(
            |refusal| refusal,
            |project| answered(told.of_shift(&project, &holes[1])),
        )
    })
}
