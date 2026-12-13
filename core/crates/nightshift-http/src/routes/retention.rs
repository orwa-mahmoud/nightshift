//! History retention from the Maintenance screen: its preview, the removal of the approved
//! candidates, export and restore.

use serde_json::Value;

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::health::HealthError;
use nightshift_application::app::retention;

use super::{internal, Call};
use crate::Answer;

fn answer(what: &str, done: Result<Value, HealthError>) -> Answer {
    match done {
        Ok(v) => Answer::json(status("ok"), &v),
        Err(HealthError::NotFound) => {
            Answer::error(status("notFound"), error("unknownProject"), None)
        }
        Err(HealthError::Invalid(why)) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        Err(HealthError::Unreadable(why)) => internal(what, &why),
    }
}

fn body(call: &Call) -> Value {
    serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null)
}

/// The answer when `call` is a retention route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if let Some(h) = path_match(value("HEALTH_PATHS", "retentionExport"), path) {
        return (call.method == "POST")
            .then(|| answer("exporting history", retention::export(&h[0], &body(call))));
    }
    if let Some(h) = path_match(value("HEALTH_PATHS", "retentionRestore"), path) {
        return (call.method == "POST")
            .then(|| answer("restoring history", retention::restore(&h[0], &body(call))));
    }
    let h = path_match(value("HEALTH_PATHS", "retention"), path)?;
    match call.method {
        "GET" => Some(answer("previewing retention", retention::preview(&h[0]))),
        "POST" => Some(answer(
            "applying retention",
            retention::apply(&h[0], &body(call)),
        )),
        _ => None,
    }
}
