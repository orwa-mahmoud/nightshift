//! A project's sharing and the person's room: previews for anyone the app lets in, and every
//! change (an apply, a cleaning, a promotion, the room's own history) only on the
//! person's own click.

use super::body;
use serde_json::Value;

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::sharing::{self, SharingError};

use super::{internal, no_copy, Call};
use crate::{Answer, Shared};

/// Why a sharing change that did not come from the person's own click is refused.
const NOT_BY_PERSON: &str =
    "only the person's own click in the app changes sharing, cleans records or promotes one";

fn answer(what: &str, done: Result<Value, SharingError>) -> Answer {
    match done {
        Ok(v) => Answer::json(status("ok"), &v),
        Err(SharingError::NotFound) => {
            Answer::error(status("notFound"), error("unknownProject"), None)
        }
        Err(SharingError::Invalid(why)) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        Err(SharingError::NoCopy(why)) => no_copy(&why),
        Err(SharingError::Unreadable(why)) => internal(what, &why),
    }
}

/// A change carried out only when the person clicked it themselves.
fn by_person(
    call: &Call,
    what: &str,
    change: impl FnOnce() -> Result<Value, SharingError>,
) -> Answer {
    if call.by_person {
        answer(what, change())
    } else {
        Answer::error(
            status("forbidden"),
            error("forbiddenOrigin"),
            Some(NOT_BY_PERSON),
        )
    }
}

/// Change what `project` shares, or say what the change would do.
fn change(call: &Call, project: &str) -> Answer {
    let b = body(call);
    let declines = b.get("declineSigning").and_then(Value::as_bool) == Some(true);
    if sharing::applies(&b) || declines {
        by_person(call, "changing a project's sharing", || {
            sharing::change(project, &b)
        })
    } else {
        answer("previewing a sharing change", sharing::change(project, &b))
    }
}

/// The answer when `call` is a sharing or room route; `None` when it is not one.
#[must_use]
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    let at = |name: &str| path_match(value("SHARING_PATHS", name), path);
    if let Some(p) = at("sharing") {
        return (call.method == "GET")
            .then(|| answer("reading a project's sharing", sharing::state(&p[0])));
    }
    if let Some(p) = at("change") {
        return (call.method == "POST").then(|| change(call, &p[0]));
    }
    if let Some(p) = at("clean") {
        return (call.method == "POST").then(|| {
            by_person(call, "cleaning shared records", || {
                sharing::clean(&p[0], &body(call))
            })
        });
    }
    if let Some(p) = at("conversation") {
        return (call.method == "GET").then(|| {
            answer(
                "reading how to open a conversation",
                sharing::conversation(&p[0], &p[1]),
            )
        });
    }
    if let Some(p) = at("room") {
        return (call.method == "GET")
            .then(|| answer("reading the person's room", sharing::room(&p[0])));
    }
    if let Some(p) = at("promote") {
        return (call.method == "POST").then(|| {
            let b = body(call);
            if sharing::applies(&b) {
                by_person(call, "promoting a room record", || {
                    sharing::promote(&p[0], &b)
                })
            } else {
                answer("previewing a promotion", sharing::promote(&p[0], &b))
            }
        });
    }
    if let Some(p) = at("takeOut") {
        return (call.method == "POST").then(|| {
            answer(
                "starting the conversation that takes files out of Git",
                sharing::take_out(&shared.chat, &p[0], &body(call)),
            )
        });
    }
    let p = at("roomHistory")?;
    (call.method == "POST").then(|| {
        by_person(call, "giving the room its own history", || {
            sharing::room_history(&p[0])
        })
    })
}
