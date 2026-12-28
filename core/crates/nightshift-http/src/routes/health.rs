//! The projects' health, the repairs their findings name, and the bug form a problem fills.

use serde_json::Value;

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::health::{self, HealthError};
use nightshift_application::app::problem_report::{self, ReportError};
use nightshift_application::app::running;

use super::{internal, no_copy, Call};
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
        Err(HealthError::NoCopy(why)) => no_copy(&why),
        Err(HealthError::Refused { why, words }) => {
            let (status, code) = (status("conflict"), error("nsRefused"));
            words.map_or_else(
                || Answer::error(status, code, Some(&why)),
                |words| Answer::explained(status, code, &why, &words),
            )
        }
        Err(HealthError::Unreadable(why)) => internal(what, &why),
    }
}

fn report_answer(done: Result<Value, ReportError>) -> Answer {
    match done {
        Ok(v) => Answer::json(status("ok"), &v),
        Err(ReportError::NotFound) => {
            Answer::error(status("notFound"), error("unknownProject"), None)
        }
        Err(ReportError::Invalid(why)) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        Err(ReportError::Unreadable(why)) => internal("writing a problem report", &why),
    }
}

/// The shift a cleanup's body names; `None` for every shift of the project.
fn cleaned_shift(body: &[u8]) -> Result<Option<String>, ()> {
    if body.is_empty() {
        return Ok(None);
    }
    let body: Value = serde_json::from_slice(body).map_err(drop)?;
    let fields = body.as_object().ok_or(())?;
    if fields.keys().any(|k| k != "shift") {
        return Err(());
    }
    match fields.get("shift") {
        None => Ok(None),
        Some(Value::String(name)) => Ok(Some(name.clone())),
        Some(_) => Err(()),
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
    if let Some(h) = path_match(value("HEALTH_PATHS", "storage"), path) {
        return match call.method {
            "GET" => Some(answer(
                "reading a project's storage",
                health::storage(&h[0]),
            )),
            "POST" => {
                let body = serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null);
                Some(answer(
                    "clearing build output",
                    health::clear_build(&h[0], &body),
                ))
            }
            _ => None,
        };
    }
    if let Some(h) = path_match(value("HEALTH_PATHS", "clean"), path) {
        let shift = nightshift_domain::url_text::query_value(call.url, "shift");
        return match call.method {
            "GET" => Some(answer(
                "previewing a cleanup",
                health::clean_preview(&h[0], shift.as_deref()),
            )),
            "POST" => {
                // A cleanup takes every shift when it names none, so a body it cannot read whole is
                // refused instead of read as naming none.
                let Ok(named) = cleaned_shift(call.body) else {
                    return Some(Answer::error(
                        status("badRequest"),
                        error("invalidRequest"),
                        None,
                    ));
                };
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
    if let Some(h) = path_match(value("HEALTH_PATHS", "worktrees"), path) {
        return match call.method {
            "GET" => Some(answer("reading the worktrees", health::worktrees(&h[0]))),
            "POST" => {
                let body = serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null);
                Some(answer(
                    "removing a worktree",
                    health::remove_worktree(&h[0], &body),
                ))
            }
            _ => None,
        };
    }
    if let Some(h) = path_match(value("HEALTH_PATHS", "running"), path) {
        return match call.method {
            "GET" => Some(answer("reading what runs", running::of(&h[0]))),
            "POST" => {
                let body = serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null);
                Some(answer(
                    "shutting a program down",
                    running::stop(&h[0], &body),
                ))
            }
            _ => None,
        };
    }
    if let Some(h) = path_match(value("HEALTH_PATHS", "support"), path) {
        return (call.method == "POST")
            .then(|| answer("saving a support file", health::support_file(&h[0])));
    }
    if let Some(h) = path_match(value("HEALTH_PATHS", "problemReports"), path) {
        return (call.method == "POST").then(|| {
            let body = serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null);
            report_answer(problem_report::write(&h[0], &body))
        });
    }
    let h = path_match(value("HEALTH_PATHS", "repairs"), path)?;
    (call.method == "POST").then(|| {
        let body = serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null);
        answer("repairing a project", health::repair(&h[0], &body))
    })
}
