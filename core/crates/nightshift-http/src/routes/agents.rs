//! The agents page: which agents there are, each one's facts, its connections and their models,
//! its keys and its plugin. A key travels only in its request's body, into the keychain; no answer
//! or log line carries it.

use super::body;
use super::refused;
use serde_json::Value;

use nightshift_application::app::agents::{self, AgentError};
use nightshift_application::app::contract::{error, path_match, status, value};

use super::{internal, Call};
use crate::Answer;

fn answered(what: &str, result: Result<Value, AgentError>) -> Answer {
    match result {
        Ok(v) => Answer::json(status("ok"), &v),
        Err(AgentError::Invalid(reason, why)) => Answer::json(
            status("badRequest"),
            &serde_json::json!({ "error": error("invalidRequest"), "reason": reason, "detail": why }),
        ),
        Err(AgentError::Failed(why)) => internal(what, &why),
    }
}

/// Save or remove the key of `connection` on `host`.
fn key(call: &Call, host: &str, connection: &str) -> Option<Answer> {
    match call.method {
        "PUT" => Some(match body(call).get("key").and_then(Value::as_str) {
            Some(key) => answered(
                "saving an agent's key",
                agents::save_key(host, connection, key),
            ),
            None => refused("key is required"),
        }),
        "DELETE" => Some(answered(
            "removing an agent's key",
            agents::remove_key(host, connection),
        )),
        _ => None,
    }
}

/// A setting that is text, or null to clear it; `Err` when it is neither.
fn text_or_null(body: &Value, key: &str) -> Result<Option<String>, Answer> {
    match body.get(key) {
        Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        _ => Err(refused(&format!("{key} must be text, or null to clear it"))),
    }
}

/// What a person chooses for an agent: which one a schedule takes, its connection, its program.
fn chosen(call: &Call, path: &str) -> Option<Answer> {
    if call.method != "PUT" {
        return None;
    }
    if path == value("AGENT_PATHS", "scheduleDefault") {
        return Some(match text_or_null(&body(call), "seat") {
            Ok(seat) => answered(
                "setting the schedule default",
                agents::set_schedule_default(seat.as_deref()),
            ),
            Err(answer) => answer,
        });
    }
    if let Some(h) = path_match(value("AGENT_PATHS", "defaultConnection"), path) {
        return Some(match text_or_null(&body(call), "connection") {
            Ok(connection) => answered(
                "choosing an agent's default connection",
                agents::set_default_connection(&h[0], connection.as_deref()),
            ),
            Err(answer) => answer,
        });
    }
    if let Some(h) = path_match(value("AGENT_PATHS", "program"), path) {
        return Some(match text_or_null(&body(call), "path") {
            Ok(path) => answered(
                "naming an agent's program",
                agents::set_program(&h[0], path.as_deref()),
            ),
            Err(answer) => answer,
        });
    }
    None
}

/// What a person writes about an agent: its choices, its connections and their models.
fn configured(call: &Call, path: &str) -> Option<Answer> {
    if let Some(answer) = chosen(call, path) {
        return Some(answer);
    }
    if let Some(h) = path_match(value("AGENT_PATHS", "connectionKey"), path) {
        return key(call, &h[0], &h[1]);
    }
    if let Some(h) = path_match(value("AGENT_PATHS", "model"), path) {
        return match call.method {
            "PUT" => Some(answered(
                "writing a model's settings",
                agents::put_model(&h[0], &h[1], &h[2], &body(call)),
            )),
            "DELETE" => Some(answered(
                "removing a model's settings",
                agents::remove_model(&h[0], &h[1], &h[2]),
            )),
            _ => None,
        };
    }
    if let Some(h) = path_match(value("AGENT_PATHS", "connection"), path) {
        return match call.method {
            "PUT" => Some(answered(
                "writing a connection",
                agents::put_connection(&h[0], &h[1], &body(call)),
            )),
            "POST" => Some(answered(
                "adding an agent's sign-in",
                agents::add_sign_in(&h[0], &h[1]),
            )),
            "DELETE" => Some(answered(
                "removing a connection",
                agents::remove_connection(&h[0], &h[1]),
            )),
            _ => None,
        };
    }
    None
}

/// The answer when `call` is an agents route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let answer = routed(call);
    // A change to an agent shows on its next reading, once it is written. Confirming a model
    // writes the kept list the next reading must use, so that list stays.
    let confirming = call.method == "POST"
        && path_match(
            value("AGENT_PATHS", "confirmModel"),
            crate::path_of(call.url),
        )
        .is_some();
    if answer.is_some() && call.method != "GET" && !confirming {
        agents::forget_answers();
    }
    answer
}

fn routed(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if path == value("AGENT_PATHS", "agents") && call.method == "GET" {
        return Some(Answer::json(status("ok"), &agents::overview()));
    }
    if let Some(answer) = configured(call, path) {
        return Some(answer);
    }
    if let Some(h) = path_match(value("AGENT_PATHS", "key"), path) {
        // An agent's own key is the key of its API-key connection.
        return key(call, &h[0], value("CONNECTION_IDS", "apiKey"));
    }
    if let (true, Some(h)) = (
        call.method == "POST",
        path_match(value("AGENT_PATHS", "plugin"), path),
    ) {
        return Some(answered(
            "installing the plugin",
            agents::install_plugin(&h[0], &body(call)),
        ));
    }
    if let (true, Some(h)) = (
        call.method == "POST",
        path_match(value("AGENT_PATHS", "try"), path),
    ) {
        return Some(answered(
            "trying an agent",
            agents::try_agent(&h[0], &body(call)),
        ));
    }
    if let (true, Some(h)) = (
        call.method == "POST",
        path_match(value("AGENT_PATHS", "confirmModel"), path),
    ) {
        return Some(answered(
            "confirming a model an agent lists",
            agents::confirm_model(&h[0], &body(call)),
        ));
    }
    if let (true, Some(h)) = (
        call.method == "POST",
        path_match(value("AGENT_PATHS", "signIn"), path),
    ) {
        return Some(answered(
            "signing an agent in",
            agents::sign_in(&h[0], &body(call)),
        ));
    }
    if let (true, Some(h)) = (
        call.method == "GET",
        path_match(value("AGENT_PATHS", "agent"), path),
    ) {
        return Some(answered("reading an agent", agents::agent(&h[0])));
    }
    None
}
