//! The control room: what runs on the whole computer and whom it belongs to, and what the person is told of it.

use nightshift_application::app::alerts;
use nightshift_application::app::contract::{error, status, value};
use nightshift_application::app::control_room::Stop;
use nightshift_domain::alerts::Kind;
use nightshift_domain::url_text::query_value;
use serde_json::Value;

use super::{internal, Call};
use crate::{Answer, Shared};

fn refused(why: &str) -> Answer {
    Answer::error(status("badRequest"), error("invalidRequest"), Some(why))
}

fn told(answer: Result<Value, String>) -> Answer {
    match answer {
        Ok(told) => Answer::json(status("ok"), &told),
        Err(e) => internal("reading what the person is told of", &e),
    }
}

const NO_KIND: &str = "kind names what is told";

fn put_aside(shared: &Shared, body: &Value) -> Answer {
    let kind = body["kind"].as_str().and_then(Kind::from_key);
    let days = body["days"].as_u64().filter(|days| *days > 0);
    match (kind, days) {
        (Some(kind), Some(days)) => told(alerts::put_aside(&shared.control_room, kind, days)),
        (None, _) => refused(NO_KIND),
        (_, None) => refused("days is a whole number above 0"),
    }
}

/// The answer when `call` is about the alerts.
fn alert_route(shared: &Shared, call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    let is = |key: &str| path == value("ALERT_PATHS", key);
    let room = &shared.control_room;
    match call.method {
        "GET" if is("now") => Some(told(alerts::now(room))),
        "GET" if is("sessions") => {
            let kind = query_value(call.url, "kind").and_then(|kind| Kind::from_key(&kind));
            let of = |kind| told(alerts::sessions(room, kind));
            Some(kind.map_or_else(|| refused(NO_KIND), of))
        }
        "POST" if is("aside") => {
            let body = serde_json::from_slice(call.body).unwrap_or(Value::Null);
            Some(put_aside(shared, &body))
        }
        "POST" if is("back") => Some(told(alerts::bring_back(room))),
        _ => None,
    }
}

pub(super) fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    match call.method {
        "GET" if path == value("CONTROL_ROOM_PATHS", "now") => {
            Some(Answer::json(status("ok"), &shared.control_room.now()))
        }
        "POST" if path == value("CONTROL_ROOM_PATHS", "stop") => {
            let body = serde_json::from_slice(call.body).unwrap_or(Value::Null);
            Some(match Stop::parse(&body) {
                Ok(asked) => Answer::json(status("ok"), &shared.control_room.stop(asked)),
                Err(why) => refused(&why),
            })
        }
        _ => alert_route(shared, call),
    }
}
