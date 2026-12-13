//! Chat sessions, the catalog the open screen reports and its receipts, and the two MCP
//! endpoints: a session's own, reachable only with its token, and the catalog's, behind the app's
//! key.

use serde_json::{json, Value};

use nightshift_application::app::chat::line::{line_json, LineChange, Went};
use nightshift_application::app::chat::{Change, ChatError, OpenDoor, Part};
use nightshift_application::app::contract::{error, path_match, status, text, value, values};
use nightshift_application::app::mcp;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::chat::Purpose;

use super::{internal, Call};
use crate::{Answer, Shared};

const BEARER: &str = "Bearer ";

fn failed(e: ChatError) -> Answer {
    match e {
        ChatError::Unknown(_) => Answer::error(status("notFound"), error("notFound"), None),
        ChatError::Invalid(why) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        ChatError::Store(why) => internal("keeping a chat session", &why),
        // The window that asked is shown the line as it stands, to make its change again.
        ChatError::Stale(line) => Answer::json(
            status("conflict"),
            &json!({ "error": error("lineChanged"), "queue": line }),
        ),
    }
}

/// One change to a conversation's line, from a request's body: `op` names it.
fn line_change(b: &Value) -> Result<LineChange, Answer> {
    let text = |key: &str| {
        b.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| invalid(&format!("{key} is required")))
    };
    Ok(match b.get("op").and_then(Value::as_str).unwrap_or("") {
        "add" => LineChange::Add {
            text: text("text")?,
        },
        "edit" => LineChange::Edit {
            id: text("id")?,
            text: text("text")?,
        },
        "remove" => LineChange::Remove { id: text("id")? },
        "move" => LineChange::Move {
            id: text("id")?,
            to: b
                .get("to")
                .and_then(Value::as_u64)
                .and_then(|to| usize::try_from(to).ok())
                .ok_or_else(|| invalid("to is a place in the line, counted from 0"))?,
        },
        "clear" => LineChange::Clear,
        "mode" => LineChange::Mode(text("mode")?),
        "send-now" => LineChange::SendNow { id: text("id")? },
        "settle" => LineChange::Settle {
            id: text("id")?,
            again: b.get("again").and_then(Value::as_bool) == Some(true),
        },
        other => {
            return Err(invalid(&format!(
                "op {other} is not one of {}",
                values("QUEUE_OPS").join(", ")
            )))
        }
    })
}

fn queue(shared: &Shared, id: &str, call: &Call) -> Answer {
    let b = body(call);
    let change = match line_change(&b) {
        Ok(change) => change,
        Err(a) => return a,
    };
    let based_on = b.get("revision").and_then(Value::as_i64);
    match shared.chat.change_line(id, change, based_on) {
        Ok((line, went)) => Answer::json(
            status("ok"),
            &json!({
                "queue": line_json(&line),
                "went": went.map(|w| match w { Went::Now => "now", Went::Next => "next" }),
            }),
        ),
        Err(e) => failed(e),
    }
}

fn invalid(why: &str) -> Answer {
    Answer::error(status("badRequest"), error("invalidRequest"), Some(why))
}

fn body(call: &Call) -> Value {
    serde_json::from_slice(call.body).unwrap_or(Value::Null)
}

fn one_of(table: &str, v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .filter(|s| values(table).contains(s))
        .map(str::to_owned)
}

/// A field that is text when given; `Err` names it.
fn optional_text(b: &Value, key: &str) -> Result<Option<String>, Answer> {
    match b.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone()).filter(|s| !s.is_empty())),
        Some(_) => Err(invalid(&format!("{key} must be text"))),
    }
}

fn start(shared: &Shared, call: &Call) -> Answer {
    let b = body(call);
    let Some(host) = b.get("host").and_then(Value::as_str) else {
        return invalid("host is required");
    };
    let Some(purpose) = b
        .get("purpose")
        .and_then(Value::as_str)
        .and_then(Purpose::from_key)
    else {
        return invalid(&format!(
            "purpose must be one of {}",
            values("SESSION_PURPOSES").join(", ")
        ));
    };
    let fields = (|| {
        Ok((
            optional_text(&b, "connection")?,
            optional_text(&b, "model")?,
            optional_text(&b, "effort")?,
            optional_text(&b, "projectId")?,
            optional_text(&b, "runId")?,
        ))
    })();
    let (connection, model, effort, project, run) = match fields {
        Ok(f) => f,
        Err(a) => return a,
    };
    let seat = Seat {
        host: host.to_owned(),
        connection,
        model,
        effort,
    };
    match shared.chat.start_on(&seat, purpose, project, run) {
        Ok(s) => Answer::json(status("ok"), &s.to_json()),
        Err(e) => failed(e),
    }
}

/// A part of a change: absent when it stays, null for the host's own default, else text.
fn changed(b: &Value, key: &str) -> Result<Part, Answer> {
    match b.get(key) {
        None => Ok(Part::Keep),
        Some(Value::String(v)) if !v.is_empty() => Ok(Part::Set(v.clone())),
        Some(Value::Null | Value::String(_)) => Ok(Part::HostDefault),
        Some(_) => Err(invalid(&format!(
            "{key} must be text, or null for the host's default"
        ))),
    }
}

fn change(shared: &Shared, id: &str, call: &Call) -> Answer {
    let b = body(call);
    let host = match b.get("host") {
        None => None,
        Some(Value::String(h)) => Some(h.clone()),
        Some(_) => return invalid("host must be text"),
    };
    let parts = (|| {
        Ok((
            changed(&b, "connection")?,
            changed(&b, "model")?,
            changed(&b, "effort")?,
        ))
    })();
    let (connection, model, effort) = match parts {
        Ok(p) => p,
        Err(a) => return a,
    };
    let to = Change {
        host,
        connection,
        model,
        effort,
    };
    if to == Change::default() {
        return invalid("name a host, a connection, a model or an effort");
    }
    match shared.chat.change(id, to) {
        Ok(s) => Answer::json(status("ok"), &s.to_json()),
        Err(e) => failed(e),
    }
}

fn answer(shared: &Shared, id: &str, call: &Call) -> Answer {
    let b = body(call);
    let Some(request) = b.get("requestId").and_then(Value::as_str) else {
        return invalid("requestId is required");
    };
    let Some(decision) = one_of("PERMISSION_DECISIONS", b.get("decision")) else {
        return invalid("decision must be allow or deny");
    };
    let answers = b.get("answers").cloned();
    if answers.as_ref().is_some_and(|a| {
        !a.as_object()
            .is_some_and(|o| o.values().all(Value::is_string))
    }) {
        return invalid("answers must map each question to the chosen answer");
    }
    let message = b.get("message").and_then(Value::as_str).map(str::to_owned);
    match shared.chat.answer(
        id,
        request,
        decision == value("PERMISSION_DECISIONS", "allow"),
        answers,
        message,
    ) {
        Ok(()) => Answer::no_content(),
        Err(e) => failed(e),
    }
}

fn session_route(shared: &Shared, call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("CHAT_PATHS", key), path).map(|h| h[0].clone());
    let (get, post) = (call.method == "GET", call.method == "POST");
    if let Some(id) = at("messages").filter(|_| post) {
        let b = body(call);
        let Some(text) = b.get("text").and_then(Value::as_str) else {
            return Some(invalid("text is required"));
        };
        // While the agent is busy the message waits in the line, whoever sent it.
        return Some(match shared.chat.say(&id, text) {
            Ok(queued) => Answer::json(
                status("accepted"),
                &json!({ "accepted": true, "queued": queued }),
            ),
            Err(e) => failed(e),
        });
    }
    if let Some(id) = at("queue").filter(|_| post) {
        return Some(queue(shared, &id, call));
    }
    if let Some(id) = at("answers").filter(|_| post) {
        return Some(answer(shared, &id, call));
    }
    if let Some(id) = at("stop").filter(|_| post) {
        return Some(
            shared
                .chat
                .stop_session(&id)
                .map_or_else(failed, |()| Answer::no_content()),
        );
    }
    if let Some(id) = at("compact").filter(|_| post) {
        return Some(
            shared
                .chat
                .compact(&id)
                .map_or_else(failed, |()| Answer::no_content()),
        );
    }
    if let Some(id) = at("rewind").filter(|_| post) {
        let b = body(call);
        let (Some(seq), Some(text)) = (
            b.get("seq").and_then(Value::as_i64),
            b.get("text").and_then(Value::as_str),
        ) else {
            return Some(invalid("seq and text are required"));
        };
        return Some(match shared.chat.rewind(&id, seq, text) {
            Ok((session, how)) => Answer::json(
                status("ok"),
                &json!({ "session": session.to_json(), "how": value("REWIND_WAYS", how) }),
            ),
            Err(e) => failed(e),
        });
    }
    if let Some(id) = at("transcript").filter(|_| get) {
        return Some(shared.chat.transcript(&id).map_or_else(failed, |t| {
            Answer::bytes(status("ok"), "text/markdown; charset=utf-8", t.into_bytes())
        }));
    }
    let id = at("session")?;
    match call.method {
        "GET" => Some(
            shared
                .chat
                .detail(&id)
                .map_or_else(failed, |d| Answer::json(status("ok"), &d)),
        ),
        "PATCH" => Some(change(shared, &id, call)),
        _ => None,
    }
}

fn catalog_route(shared: &Shared, call: &Call, path: &str) -> Option<Answer> {
    if path == value("CHAT_PATHS", "catalogEntries") && call.method == "PUT" {
        let b = body(call);
        let (Some(screen), Some(list)) = (
            b.get("screenId").and_then(Value::as_str),
            b.get("descriptors").and_then(Value::as_array),
        ) else {
            return Some(invalid("screenId and a list of descriptors are required"));
        };
        shared.chat.bridge().report(screen, list.clone());
        return Some(Answer::no_content());
    }
    if path == value("CHAT_PATHS", "catalogReceipts") && call.method == "POST" {
        let b = body(call);
        let (Some(id), Some(receipt)) = (
            b.get("callId").and_then(Value::as_str),
            b.get("receipt").filter(|r| r.is_object()),
        ) else {
            return Some(invalid("callId and receipt are required"));
        };
        return Some(
            shared
                .chat
                .bridge()
                .resolve(id, receipt.clone())
                .map_or_else(|e| invalid(&e), |()| Answer::no_content()),
        );
    }
    None
}

/// An MCP request's answer: JSON-RPC in, JSON-RPC out; a body of notifications only is accepted.
fn mcp_answer(door: &dyn mcp::Door, permission: bool, call: &Call) -> Answer {
    if call.method != "POST" {
        return Answer::bytes(
            status("methodNotAllowed"),
            "text/plain; charset=utf-8",
            Vec::new(),
        );
    }
    let Ok(message) = serde_json::from_slice::<Value>(call.body) else {
        return Answer::json(
            status("badRequest"),
            &json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } }),
        );
    };
    match mcp::handle(door, permission, &message) {
        Some(reply) => Answer::json(status("ok"), &reply),
        None => Answer::bytes(status("accepted"), "text/plain; charset=utf-8", Vec::new()),
    }
}

/// A session's own MCP endpoint: the session's token, never the app's key.
fn session_mcp(shared: &Shared, call: &Call, path: &str) -> Option<Answer> {
    let id = path_match(value("CHAT_PATHS", "mcp"), path)?.remove(0);
    let token = call
        .authorization
        .and_then(|a| a.strip_prefix(BEARER))
        .map_or("", str::trim);
    if !shared.chat.token_matches(&id, token) {
        return Some(Answer::error(
            status("unauthorized"),
            error("unauthorized"),
            None,
        ));
    }
    Some(mcp_answer(&shared.chat.door(&id), true, call))
}

/// The answer when `call` is a chat, catalog or MCP route; `None` when it is not one.
#[must_use]
pub fn route(shared: &Shared, call: &Call) -> Option<Answer> {
    let path = crate::path_of(call.url);
    if path == value("CHAT_PATHS", "sessions") {
        return match call.method {
            "GET" => Some(Answer::json(
                status("ok"),
                &json!({ "hosts": nightshift_application::app::chat::Chat::hosts(), "sessions": shared.chat.list().iter().map(nightshift_application::app::chat::Summary::to_json).collect::<Vec<_>>() }),
            )),
            "POST" => Some(start(shared, call)),
            _ => None,
        };
    }
    if path.starts_with(value("CHAT_PATHS", "mcpPrefix")) {
        return session_mcp(shared, call, path);
    }
    if path == text("CATALOG_MCP_PATH") {
        return Some(mcp_answer(
            &OpenDoor(std::sync::Arc::clone(shared.chat.bridge())),
            false,
            call,
        ));
    }
    catalog_route(shared, call, path).or_else(|| session_route(shared, call, path))
}
