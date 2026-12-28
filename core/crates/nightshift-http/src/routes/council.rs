//! Planning councils: start one on a project's plan, change its settings, let participants join
//! and leave, say something to it, stop a round, and record the owner's decisions.

use serde_json::{json, Value};

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::council::{CouncilError, Councils, Joining, Message, Renaming};
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::council::{context_of, Action, Context};

use super::{internal, Call};
use crate::{Answer, Shared};

/// Who asks when a request names nobody else: the person at the app.
const OWNER: &str = "owner";

fn failed(e: CouncilError) -> Answer {
    match e {
        CouncilError::Unknown(_) => Answer::not_found(),
        CouncilError::Invalid(why) => invalid(&why),
        CouncilError::Busy => Answer::error(
            status("conflict"),
            error("invalidRequest"),
            Some("a round is going on in this council: stop it or wait for it to end"),
        ),
        CouncilError::Store(why) => internal("keeping a planning council", &why),
    }
}

fn invalid(why: &str) -> Answer {
    Answer::error(status("badRequest"), error("invalidRequest"), Some(why))
}

fn body(call: &Call) -> Value {
    serde_json::from_slice(call.body).unwrap_or(Value::Null)
}

/// The list of text `key` holds, `None` when it is left out.
fn texts(v: &Value, key: &str) -> Result<Option<Vec<String>>, Answer> {
    let list = match v.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(list) => list.as_array(),
    };
    list.and_then(|all| {
        all.iter()
            .map(|t| t.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
    })
    .map(Some)
    .ok_or_else(|| invalid(&format!("{key} is a list of text")))
}

/// What a participant is told, by its contract key.
fn context(v: &Value) -> Result<Context, Answer> {
    v.as_str().and_then(context_of).ok_or_else(|| {
        invalid(&format!(
            "context is one of {}",
            nightshift_application::app::contract::values("COUNCIL_CONTEXTS").join(", ")
        ))
    })
}

/// One participant from a request: a seat, and its optional label, groups and context.
fn joining(v: &Value) -> Result<Joining, Answer> {
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let host = s("host").ok_or_else(|| invalid("each participant names its agent as host"))?;
    let context = match v.get("context") {
        None | Some(Value::Null) => None,
        Some(c) => Some(context(c)?),
    };
    Ok(Joining {
        seat: Seat {
            host,
            connection: s("connection"),
            model: s("model"),
            effort: s("effort"),
        },
        label: s("label"),
        groups: texts(v, "groups")?.unwrap_or_default(),
        context,
        character: match v.get("character") {
            None | Some(Value::Null) => None,
            Some(Value::String(c)) if !c.is_empty() => Some(c.clone()),
            Some(_) => return Err(invalid("character is a character's id")),
        },
    })
}

fn start(shared: &Shared, call: &Call) -> Answer {
    let b = body(call);
    let (Some(project), Some(plan)) = (
        b.get("projectId").and_then(Value::as_str),
        b.get("planKey").and_then(Value::as_str),
    ) else {
        return invalid("a council names its projectId and planKey");
    };
    let mut participants = Vec::new();
    for p in b
        .get("participants")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match joining(p) {
            Ok(j) => participants.push(j),
            Err(a) => return a,
        }
    }
    match shared
        .councils
        .start(project, plan, &participants, b.get("settings"))
    {
        Ok(id) => shared
            .councils
            .detail(&id)
            .map_or_else(failed, |d| Answer::json(status("created"), &d)),
        Err(e) => failed(e),
    }
}

fn message(shared: &Shared, id: &str, call: &Call) -> Answer {
    let b = body(call);
    let Some(text) = b
        .get("text")
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
    else {
        return invalid("a message to the council needs some text");
    };
    let action = match b.get("action").and_then(Value::as_str) {
        None => Action::Ask,
        Some(a) => match Action::of(a) {
            Some(a) => a,
            None => {
                return invalid(&format!(
                    "action is one of {}",
                    nightshift_application::app::contract::values("COUNCIL_ACTIONS").join(", ")
                ))
            }
        },
    };
    let to = match texts(&b, "to") {
        Ok(to) => to,
        Err(refused) => return refused,
    };
    let said = Message {
        text: text.to_owned(),
        action,
        to,
        by: OWNER.to_owned(),
    };
    match shared.councils.say(id, &said) {
        Ok(question) => Answer::json(status("accepted"), &json!({ "question": question })),
        Err(e) => failed(e),
    }
}

fn participant_change(b: &Value) -> Result<Renaming, Answer> {
    let context = match b.get("context") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(c) => Some(Some(context(c)?)),
    };
    let character = match b.get("character") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(c)) if !c.is_empty() => Some(Some(c.clone())),
        Some(_) => return Err(invalid("character is a character's id, or null")),
    };
    Ok(Renaming {
        label: b.get("label").and_then(Value::as_str).map(str::to_owned),
        groups: texts(b, "groups")?,
        context,
        character,
    })
}

/// The councils' routes.
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if path == value("COUNCIL_PATHS", "councils") {
        return match call.method {
            "GET" => {
                let project = nightshift_domain::url_text::query_value(call.url, "projectId");
                Some(Answer::json(
                    status("ok"),
                    &json!({ "councils": shared.councils.list(project.as_deref()), "defaults": Councils::default_settings() }),
                ))
            }
            "POST" => Some(start(shared, call)),
            _ => None,
        };
    }
    let at = |key: &str| path_match(value("COUNCIL_PATHS", key), path).map(|h| h[0].clone());
    if call.method == "POST" {
        if let Some(answer) = council_action(shared, call, &at) {
            return Some(answer);
        }
    }
    if let Some(holes) = path_match(value("COUNCIL_PATHS", "participant"), path) {
        return participant_route(shared, call, &holes[0], &holes[1]);
    }
    let id = at("council")?;
    match call.method {
        "GET" => Some(
            shared
                .councils
                .detail(&id)
                .map_or_else(failed, |d| Answer::json(status("ok"), &d)),
        ),
        "PATCH" => Some(
            shared
                .councils
                .change(&id, &body(call))
                .map_or_else(failed, |()| Answer::no_content()),
        ),
        "DELETE" => Some(
            shared
                .councils
                .delete(&id)
                .map_or_else(failed, |()| Answer::no_content()),
        ),
        _ => None,
    }
}

/// The answer to a council's posted action, by the path `at` reads its id from: a message, a
/// decision, a stop or a participant joining; `None` when it is none of them.
fn council_action(
    shared: &Shared,
    call: &Call,
    at: &dyn Fn(&str) -> Option<String>,
) -> Option<Answer> {
    if let Some(id) = at("messages") {
        return Some(message(shared, &id, call));
    }
    if let Some(id) = at("decisions") {
        return Some(decide(shared, &id, call));
    }
    if let Some(id) = at("stop") {
        return Some(
            shared
                .councils
                .stop(&id, OWNER)
                .map_or_else(failed, |()| Answer::no_content()),
        );
    }
    let id = at("participants")?;
    Some(match joining(&body(call)) {
        Ok(j) => shared.councils.join(&id, &j).map_or_else(failed, |p| {
            Answer::json(status("created"), &json!({ "participant": p }))
        }),
        Err(a) => a,
    })
}

/// The owner's decision on one of the council's questions, by its number and text.
fn decide(shared: &Shared, id: &str, call: &Call) -> Answer {
    let b = body(call);
    let (Some(question), Some(text)) = (
        b.get("question")
            .and_then(Value::as_u64)
            .and_then(|q| usize::try_from(q).ok()),
        b.get("text")
            .and_then(Value::as_str)
            .filter(|t| !t.trim().is_empty()),
    ) else {
        return invalid("a decision names its question and its text");
    };
    shared
        .councils
        .decide(id, question, OWNER, text)
        .map_or_else(failed, |()| Answer::no_content())
}

/// A participant leaving the council, or a change to its name, groups or context.
fn participant_route(shared: &Shared, call: &Call, id: &str, participant: &str) -> Option<Answer> {
    match call.method {
        "DELETE" => Some(
            shared
                .councils
                .leave(id, participant)
                .map_or_else(failed, |()| Answer::no_content()),
        ),
        "PATCH" => Some(match participant_change(&body(call)) {
            Ok(change) => shared
                .councils
                .rename(id, participant, &change)
                .map_or_else(failed, |()| Answer::no_content()),
            Err(a) => a,
        }),
        _ => None,
    }
}
