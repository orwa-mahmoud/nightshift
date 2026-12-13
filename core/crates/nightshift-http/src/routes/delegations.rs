//! Delegations: list them, and grant, change or revoke one by the person's own click; what they
//! decide for one call now; and the places a request in the person's words may mean.

use serde_json::{json, Value};

use nightshift_application::app::contract::{error, path_match, status, value};
use nightshift_application::app::delegations::DelegationError;
use nightshift_application::app::find;
use nightshift_domain::delegation::{Delegation, Request};
use nightshift_domain::url_text::query_value;

use super::{internal, Call};
use crate::{Answer, Shared};

/// The query parameter the find path reads the request from.
const FIND_QUERY: &str = "q";
/// Why a change that did not come from the person's own click is refused.
const NOT_BY_PERSON: &str =
    "only the person's own click in the app grants, changes or revokes a delegation";

fn failed(e: DelegationError) -> Answer {
    match e {
        DelegationError::Unknown(_) => Answer::error(status("notFound"), error("notFound"), None),
        DelegationError::Invalid(why) => invalid(&why),
        DelegationError::Store(why) => internal("keeping the delegations", &why),
    }
}

fn invalid(why: &str) -> Answer {
    Answer::error(status("badRequest"), error("invalidRequest"), Some(why))
}

fn body(call: &Call) -> Value {
    serde_json::from_slice(call.body).unwrap_or(Value::Null)
}

fn one(status_key: &str, done: Result<Delegation, DelegationError>) -> Answer {
    done.map_or_else(failed, |d| {
        Answer::json(status(status_key), &json!({ "delegation": d.to_json() }))
    })
}

/// A grant, change or revoke, done only when the person clicked it themselves.
fn by_person(call: &Call, change: impl FnOnce() -> Answer) -> Answer {
    if call.by_person {
        change()
    } else {
        Answer::error(
            status("forbidden"),
            error("forbiddenOrigin"),
            Some(NOT_BY_PERSON),
        )
    }
}

fn authority(shared: &Shared, call: &Call) -> Answer {
    match Request::from_json(&body(call)) {
        Ok(request) => shared
            .delegations
            .authority(&request)
            .map_or_else(failed, |a| Answer::json(status("ok"), &a.to_json())),
        Err(why) => invalid(&why),
    }
}

fn found(shared: &Shared, call: &Call) -> Answer {
    let Some(request) = query_value(call.url, FIND_QUERY) else {
        return invalid("a request to find something is given as ?q=");
    };
    match find::find(&shared.chat, &shared.councils, &request) {
        Ok(all) => Answer::json(
            status("ok"),
            &json!({ "destinations": all.iter().map(find::Destination::to_json).collect::<Vec<_>>() }),
        ),
        Err(e) => internal("finding what a request means", &e),
    }
}

/// The delegations' and the find routes.
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if path == value("DELEGATION_PATHS", "find") {
        return (call.method == "GET").then(|| found(shared, call));
    }
    if path == value("DELEGATION_PATHS", "authority") {
        return (call.method == "POST").then(|| authority(shared, call));
    }
    if path == value("DELEGATION_PATHS", "delegations") {
        return match call.method {
            "GET" => Some(shared.delegations.list().map_or_else(failed, |all| {
                Answer::json(
                    status("ok"),
                    &json!({ "delegations": all.iter().map(Delegation::to_json).collect::<Vec<_>>() }),
                )
            })),
            "POST" => Some(by_person(call, || {
                one("created", shared.delegations.grant(&body(call)))
            })),
            _ => None,
        };
    }
    let id = path_match(value("DELEGATION_PATHS", "delegation"), path)?.remove(0);
    match call.method {
        "PATCH" => Some(by_person(call, || {
            one("ok", shared.delegations.change(&id, &body(call)))
        })),
        "DELETE" => Some(by_person(call, || {
            one("ok", shared.delegations.revoke(&id))
        })),
        _ => None,
    }
}
