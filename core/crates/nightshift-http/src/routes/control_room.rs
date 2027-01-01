//! The control room: what runs on the whole computer and whom it belongs to.

use nightshift_application::app::contract::{error, status, value};
use nightshift_application::app::control_room::Stop;
use serde_json::Value;

use super::Call;
use crate::{Answer, Shared};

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
                Err(why) => {
                    Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
                }
            })
        }
        _ => None,
    }
}
