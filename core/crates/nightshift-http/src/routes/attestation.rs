//! Attributed actions: each project's actions as verification finds them, the claims in the
//! person's name that do not verify, the roster's keys, and the disputes and key changes the
//! person makes with their own click.

use serde_json::Value;

use nightshift_application::app::attestation::{self, AttestationError};
use nightshift_application::app::contract::{error, path_match, status, value};

use super::{internal, no_copy, Call};
use crate::Answer;

/// Why a change that did not come from the person's own click is refused.
const NOT_BY_PERSON: &str =
    "only the person's own click in the app signs a dispute or changes a key";

fn answer(what: &str, done: Result<Value, AttestationError>) -> Answer {
    match done {
        Ok(v) => Answer::json(status("ok"), &v),
        Err(AttestationError::NotFound) => {
            Answer::error(status("notFound"), error("unknownProject"), None)
        }
        Err(AttestationError::Invalid(why)) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        Err(AttestationError::NoCopy(why)) => no_copy(&why),
        Err(AttestationError::Failed(why)) => internal(what, &why),
    }
}

/// A change made only when the person clicked it themselves.
fn by_person(call: &Call, change: impl FnOnce(&Value) -> Answer) -> Answer {
    if !call.by_person {
        return Answer::error(
            status("forbidden"),
            error("forbiddenOrigin"),
            Some(NOT_BY_PERSON),
        );
    }
    change(&serde_json::from_slice::<Value>(call.body).unwrap_or(Value::Null))
}

/// The answer when `call` is an attestation route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if let Some(p) = path_match(value("ATTESTATION_PATHS", "verify"), path) {
        return (call.method == "GET")
            .then(|| answer("verifying a project's actions", attestation::verify(&p[0])));
    }
    if let Some(p) = path_match(value("ATTESTATION_PATHS", "alerts"), path) {
        return (call.method == "GET")
            .then(|| answer("reading a person's alerts", attestation::alerts(&p[0])));
    }
    if let Some(p) = path_match(value("ATTESTATION_PATHS", "dispute"), path) {
        return (call.method == "POST").then(|| {
            by_person(call, |body| {
                answer("recording a dispute", attestation::dispute(&p[0], body))
            })
        });
    }
    let p = path_match(value("ATTESTATION_PATHS", "keys"), path)?;
    match call.method {
        "GET" => Some(answer("reading the keys", attestation::keys(&p[0]))),
        "POST" => Some(by_person(call, |body| {
            answer("changing a key", attestation::change_keys(&p[0], body))
        })),
        _ => None,
    }
}
