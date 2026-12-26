//! History retention from the Maintenance screen: its preview, the removal of the approved
//! candidates, export and restore.

use serde_json::Value;

use nightshift_application::app::contract::{path_match, value};
use nightshift_application::app::retention::{self, RetentionAsk};

use super::health::answer;
use super::Call;
use crate::Answer;

fn body(call: &Call) -> Value {
    serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null)
}

/// What the query of a retention preview asks.
fn ask_of(url: &str) -> RetentionAsk {
    RetentionAsk {
        condensed: nightshift_domain::url_text::query_value(
            url,
            value("RETENTION_QUERY", "condensed"),
        )
        .is_some(),
        logs: nightshift_domain::url_text::query_value(url, value("RETENTION_QUERY", "logs"))
            .is_some(),
        shift: nightshift_domain::url_text::query_value(url, value("RETENTION_QUERY", "shift"))
            .filter(|s| !s.is_empty()),
    }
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
        "GET" => Some(answer(
            "previewing retention",
            retention::preview(&h[0], &ask_of(call.url)),
        )),
        "POST" => Some(answer(
            "applying retention",
            retention::apply(&h[0], &body(call)),
        )),
        _ => None,
    }
}
