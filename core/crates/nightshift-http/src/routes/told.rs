//! What each agent is told: the lists of a conversation and of a shift, every saved memory, and one
//! of their files read, changed or deleted.

use serde_json::{json, Value};

use nightshift_application::app::contract::{error, path_match, status, text, value};
use nightshift_application::app::told::{Of, Scope, ToldError};
use nightshift_domain::agent_identity::Seat;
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

/// Start the review a body asks for, or say how much it would read.
fn review(shared: &Shared, call: &Call, is_start: bool) -> Answer {
    let asked = body(call);
    let text_at = |key: &str| asked.get(key).and_then(Value::as_str).map(str::to_owned);
    let of = match (
        text_at("sessionId"),
        text_at("projectId"),
        text_at("shiftId"),
    ) {
        (Some(id), _, _) => Of::Session(id),
        (None, Some(project_id), Some(shift)) => match ready_project(&project_id) {
            Ok(project) => Of::Shift {
                project,
                project_id,
                shift,
            },
            Err(refusal) => return refusal,
        },
        _ => return refused("a review names a sessionId, or a projectId and a shiftId"),
    };
    let scope = Scope {
        of,
        every_agent: asked.get("everyAgent").and_then(Value::as_bool) == Some(true),
    };
    let Some(host) = text_at("host") else {
        return refused("host is required");
    };
    if !is_start {
        return answered(shared.told.review_size(&scope, &host));
    }
    let (Some(title), Some(language)) = (text_at("title"), text_at("language")) else {
        return refused("title and language must be text");
    };
    let seat = Seat {
        host,
        connection: text_at("connection"),
        model: text_at("model"),
        effort: text_at("effort"),
    };
    answered(
        shared
            .told
            .review(&scope, &seat, &title, &language)
            .map(|id| json!({ "sessionId": id })),
    )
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
    if path == value("TOLD_PATHS", "reviewSize") || path == value("TOLD_PATHS", "reviews") {
        let is_start = path == value("TOLD_PATHS", "reviews");
        return (call.method == "POST").then(|| review(shared, call, is_start));
    }
    if let Some(holes) = path_match(value("TOLD_PATHS", "review"), path) {
        return (call.method == "GET").then(|| answered(told.review_of(&holes[0])));
    }
    if let Some(holes) = path_match(value("TOLD_PATHS", "accept"), path) {
        return (call.method == "POST").then(|| {
            body(call).get("key").and_then(Value::as_str).map_or_else(
                || refused("key must be text"),
                |key| answered(told.accept(&holes[0], key)),
            )
        });
    }
    let holes = path_match(value("TOLD_PATHS", "shift"), path)?;
    (call.method == "GET").then(|| {
        ready_project(&holes[0]).map_or_else(
            |refusal| refusal,
            |project| answered(told.of_shift(&project, &holes[1])),
        )
    })
}
