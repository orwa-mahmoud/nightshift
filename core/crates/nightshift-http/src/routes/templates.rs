//! A project's own copies of the files the plugin ships: the history rules in use, and a change to
//! them.

use serde_json::{json, Value};

use nightshift_application::app::contract::{path_match, status, value};
use nightshift_application::app::plans::PlansError;
use nightshift_application::app::templates;

use super::plans::{failed, project, with_body};
use super::Call;
use crate::Answer;

/// The rules in use, or what went wrong while doing `what`.
fn answer(what: &str, rules: Result<Value, PlansError>) -> Answer {
    rules.map_or_else(
        |e| failed(what, e),
        |rules| Answer::json(status("ok"), &json!({ "rules": rules })),
    )
}

/// The answer when `call` is a route of the project's own copies; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let holes = path_match(
        value("TEMPLATE_PATHS", "historyRules"),
        crate::path_of(call.url),
    )?;
    let p = match project(&holes[0]) {
        Ok(p) => p,
        Err(a) => return Some(a),
    };
    match call.method {
        "GET" => Some(answer(
            "reading the history rules",
            templates::history_rules(&p, None),
        )),
        "POST" => Some(with_body(call, |b| {
            answer(
                "changing the history rules",
                templates::history_rules(&p, Some(&b)),
            )
        })),
        _ => None,
    }
}
