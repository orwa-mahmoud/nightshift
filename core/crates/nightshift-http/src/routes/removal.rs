//! Deleting a project's Nightshift files: what that would take and leave, and the delete, which only
//! the person's own click makes.

use serde_json::json;

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::removal::{self, PurgeError};

use super::{internal, text_field, Call};
use crate::Answer;

/// Why a purge that did not come from the person's own click is refused.
const NOT_BY_PERSON: &str =
    "only the person's own click in the app deletes a project's Nightshift files";

fn unknown_project() -> Answer {
    Answer::error(status("notFound"), error("unknownProject"), None)
}

/// What a purge of the project `id` would take and what stays.
fn read(id: &str) -> Answer {
    match removal::of(id) {
        Ok(Some(removal)) => Answer::json(status("ok"), &removal),
        Ok(None) => unknown_project(),
        Err(why) => internal("reading what a purge would take", &why),
    }
}

/// Deletes the records the request names and takes their project off the list.
fn purge(call: &Call) -> Answer {
    if !call.by_person {
        return Answer::error(
            status("forbidden"),
            error("forbiddenOrigin"),
            Some(NOT_BY_PERSON),
        );
    }
    let (id, records) = match (
        text_field(call.body, "projectId"),
        text_field(call.body, "records"),
    ) {
        (Ok(id), Ok(records)) => (id, records),
        (Err(a), _) | (_, Err(a)) => return a,
    };
    match removal::purge(&id, &records) {
        Ok(done) => Answer::json(status("ok"), &done),
        Err(PurgeError::NotFound) => unknown_project(),
        Err(PurgeError::Refused { why, removal }) => Answer::json(
            status("conflict"),
            &json!({ "error": error("nsRefused"), "why": why, "removal": removal }),
        ),
        Err(PurgeError::Unreadable(why)) => internal("deleting a project's files", &why),
    }
}

/// The answer when `call` is a removal route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if path == value("REMOVAL_PATHS", "purge") {
        return (call.method == "POST").then(|| purge(call));
    }
    let p = path_match(value("REMOVAL_PATHS", "removal"), path)?;
    (call.method == "GET").then(|| read(&p[0]))
}
