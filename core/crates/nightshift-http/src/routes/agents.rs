//! The agents page: which agents there are, each one's facts, its key and its plugin. A key
//! travels only in its request's body, into the keychain; no answer or log line carries it.

use serde_json::Value;

use nightshift_application::app::agents::{self, AgentError};
use nightshift_application::app::contract::{error, path_match, status, value};

use super::{internal, Call};
use crate::Answer;

fn answered(what: &str, result: Result<Value, AgentError>) -> Answer {
    match result {
        Ok(v) => Answer::json(status("ok"), &v),
        Err(AgentError::Invalid(why)) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        Err(AgentError::Failed(why)) => internal(what, &why),
    }
}

/// The answer when `call` is an agents route; `None` when it is not one.
#[must_use]
pub fn route(call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if path == value("AGENT_PATHS", "agents") && call.method == "GET" {
        return Some(Answer::json(status("ok"), &agents::overview()));
    }
    if let Some(h) = path_match(value("AGENT_PATHS", "key"), path) {
        return match call.method {
            "PUT" => {
                let body: Value = serde_json::from_slice(call.body).unwrap_or(Value::Null);
                Some(match body.get("key").and_then(Value::as_str) {
                    Some(key) => answered("saving an agent's key", agents::save_key(&h[0], key)),
                    None => Answer::error(
                        status("badRequest"),
                        error("invalidRequest"),
                        Some("key is required"),
                    ),
                })
            }
            "DELETE" => Some(answered(
                "removing an agent's key",
                agents::remove_key(&h[0]),
            )),
            _ => None,
        };
    }
    if let (true, Some(h)) = (
        call.method == "POST",
        path_match(value("AGENT_PATHS", "plugin"), path),
    ) {
        return Some(answered(
            "installing the plugin",
            agents::install_plugin(&h[0]),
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
