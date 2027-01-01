//! The sessions every agent keeps on the computer, and the room Nightshift's own work takes beside them.

use serde_json::{json, Value};

use nightshift_application::app::agent_sessions::{self, Asked, OpenError, ShowError, Which};
use nightshift_application::app::contract::{error, status, value};
use nightshift_application::app::health;

use nightshift_domain::url_text::query_value;

use super::health::answer;
use super::{body, internal, text_field, Call};
use crate::{Answer, Shared};

fn all() -> Answer {
    match agent_sessions::all() {
        Ok(found) => Answer::json(status("ok"), &found),
        Err(e) => internal("reading the agents' sessions", &e),
    }
}

fn show(body: &[u8]) -> Answer {
    let (agent, id) = match named(body) {
        Ok(named) => named,
        Err(answer) => return answer,
    };
    match agent_sessions::show(&agent, &id) {
        Ok(()) => Answer::json(status("ok"), &Value::Null),
        Err(why) => failed("showing a session in its folder", &why),
    }
}

/// The agent and the session a request names.
fn named(body: &[u8]) -> Result<(String, String), Answer> {
    Ok((text_field(body, "agent")?, text_field(body, "id")?))
}

fn failed(what: &str, why: &ShowError) -> Answer {
    match why {
        ShowError::NotFound => Answer::not_found(),
        ShowError::Failed(e) => internal(what, e),
    }
}

fn said(shared: &Shared, url: &str) -> Answer {
    let asked = |name: &str| query_value(url, name).unwrap_or_default();
    let (before, after) = (query_value(url, "before"), query_value(url, "after"));
    let which = match (&before, &after) {
        (Some(at), _) => Which::Before(at),
        (None, Some(at)) => Which::After(at),
        (None, None) => Which::Last,
    };
    let (chat, room) = (&shared.chat, &shared.control_room);
    match agent_sessions::said(&asked("agent"), &asked("id"), which, chat, room) {
        Ok(said) => Answer::json(status("ok"), &said),
        Err(why) => failed("reading a session", &why),
    }
}

fn open(shared: &Shared, body: &[u8]) -> Answer {
    let (agent, id) = match named(body) {
        Ok(named) => named,
        Err(answer) => return answer,
    };
    let refused = |key: &str| Answer::error(status("conflict"), error(key), None);
    match agent_sessions::open(&agent, &id, &shared.chat, &shared.control_room) {
        Ok(chat) => Answer::json(status("ok"), &json!({ "sessionId": chat.id })),
        Err(OpenError::NotFound) => Answer::not_found(),
        Err(OpenError::Running) => refused("sessionRuns"),
        Err(OpenError::FolderGone) => refused("sessionFolderGone"),
        Err(OpenError::NotOffered) => refused("sessionNotOpened"),
        Err(OpenError::Failed(e)) => internal("opening a session as a chat", &e),
        Err(OpenError::Chat(e)) => super::chat::failed(e),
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
pub(super) fn route(shared: &Shared, call: &Call) -> Option<Answer> {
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
        "GET" if is("said") => Some(said(shared, call.url)),
        "POST" if is("open") => Some(open(shared, call.body)),
        "POST" if is("trash") => Some(take_out(&body(call))),
        "GET" if is("nightshift") => Some(of_nightshift(false)),
        "POST" if is("nightshift") => Some(of_nightshift(true)),
        _ => None,
    }
}
