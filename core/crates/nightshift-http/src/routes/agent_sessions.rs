//! The sessions every agent keeps on the computer, and the room Nightshift's own work takes beside them.

use serde_json::Value;

use nightshift_application::app::agent_sessions::{self, Asked, ShowError};
use nightshift_application::app::contract::{error, status, value};
use nightshift_application::app::health;

use super::health::answer;
use super::{body, internal, text_field, Call};
use crate::Answer;

fn all() -> Answer {
    match agent_sessions::all() {
        Ok(found) => Answer::json(status("ok"), &found),
        Err(e) => internal("reading the agents' sessions", &e),
    }
}

fn show(body: &[u8]) -> Answer {
    let asked = text_field(body, "agent").and_then(|agent| Ok((agent, text_field(body, "id")?)));
    let (agent, id) = match asked {
        Ok(asked) => asked,
        Err(answer) => return answer,
    };
    match agent_sessions::show(&agent, &id) {
        Ok(()) => Answer::json(status("ok"), &Value::Null),
        Err(ShowError::NotFound) => Answer::error(status("notFound"), error("notFound"), None),
        Err(ShowError::Failed(e)) => internal("showing a session in its folder", &e),
    }
}

fn take_out(asked: &Value) -> Answer {
    match Asked::parse(asked).map(|asked| agent_sessions::take_out(&asked)) {
        Ok(Ok(told)) => Answer::json(status("ok"), &told),
        Ok(Err(e)) => internal("taking out sessions of agents", &e),
        Err(why) => Answer::error(status("badRequest"), error("invalidRequest"), Some(&why)),
    }
}

/// The answer when `call` is a route of the agents' sessions; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    let is = |key: &str| path == value("AGENT_SESSION_PATHS", key);
    let of_nightshift = |again| {
        answer(
            "reading the room Nightshift's work takes",
            health::storage_of_all(again),
        )
    };
    match call.method {
        "GET" if is("all") => Some(all()),
        "POST" if is("show") => Some(show(call.body)),
        "POST" if is("trash") => Some(take_out(&body(call))),
        "GET" if is("nightshift") => Some(of_nightshift(false)),
        "POST" if is("nightshift") => Some(of_nightshift(true)),
        _ => None,
    }
}
