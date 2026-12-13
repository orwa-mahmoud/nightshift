//! The projects' health, and the repairs their findings name.

use serde_json::Value;

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::health::{self, HealthError};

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

/// The answer when `call` is a health route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if path == value("HEALTH_PATHS", "all") {
        return (call.method == "GET")
            .then(|| answer("reading the projects' health", health::all()));
    }
    if let Some(h) = path_match(value("HEALTH_PATHS", "project"), path) {
        return (call.method == "GET")
            .then(|| answer("reading a project's health", health::one(&h[0])));
    }
    let h = path_match(value("HEALTH_PATHS", "repairs"), path)?;
    (call.method == "POST").then(|| {
        let body = serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null);
        answer("repairing a project", health::repair(&h[0], &body))
    })
}
