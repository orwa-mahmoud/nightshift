//! The projects' health, and the repairs their findings name.

use serde_json::Value;

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::health::{self, HealthError};

use super::{internal, Call};
use crate::Answer;

/// The answer to a health or retention call: its value, or what went wrong in the words the screens read.
pub(super) fn answer(what: &str, done: Result<Value, HealthError>) -> Answer {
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
    if let Some(h) = path_match(value("HEALTH_PATHS", "clean"), path) {
        let run = nightshift_domain::url_text::query_value(call.url, "run");
        return match call.method {
            "GET" => Some(answer(
                "previewing a cleanup",
                health::clean_preview(&h[0], run.as_deref()),
            )),
            "POST" => {
                let body = serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null);
                let named = body.get("run").and_then(Value::as_str).map(str::to_owned);
                Some(answer(
                    "cleaning up",
                    health::clean_apply(&h[0], named.as_deref()),
                ))
            }
            _ => None,
        };
    }
    if let Some(h) = path_match(value("HEALTH_PATHS", "cleanHistory"), path) {
        return (call.method == "GET")
            .then(|| answer("reading the cleanup history", health::clean_history(&h[0])));
    }
    let h = path_match(value("HEALTH_PATHS", "repairs"), path)?;
    (call.method == "POST").then(|| {
        let body = serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null);
        answer("repairing a project", health::repair(&h[0], &body))
    })
}
