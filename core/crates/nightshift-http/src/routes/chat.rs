//! Chat sessions, the catalog the open screen reports and its receipts, and the two MCP
//! endpoints: a session's own, reachable only with its token, and the catalog's, behind the app's
//! key.

use serde_json::{json, Value};

use nightshift_application::app::chat::line::{LineChange, Went};
use nightshift_application::app::chat::{
    Change, ChatError, OpenDoor, Part, PlanningChange, Summary,
};
use nightshift_application::app::contract::{error, path_match, status, text, value, values};
use nightshift_application::app::mcp;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::chat::Purpose;
use nightshift_domain::delegation::AskBefore;
use nightshift_domain::skill::SkillRef;

use super::delegations::by_person;
use super::{internal, Call};
use crate::{Answer, Shared};

const BEARER: &str = "Bearer ";

fn failed(e: ChatError) -> Answer {
    match e {
        ChatError::Unknown(_) => Answer::not_found(),
        ChatError::Invalid(why) => {
            Answer::error(status("badRequest"), error("invalidRequest"), Some(&why))
        }
        ChatError::Answering => {
            Answer::error(status("conflict"), error("conversationAnswering"), None)
        }
        ChatError::Store(why) => internal("keeping a chat session", &why),
        // The window that asked is shown the line as it stands, to make its change again.
        ChatError::Stale(line) => Answer::json(
            status("conflict"),
            &json!({ "error": error("lineChanged"), "queue": line }),
        ),
        // The composer keeps the message, and shows each attachment that could not go.
        ChatError::Refused(attachments) => Answer::json(
            status("conflict"),
            &json!({ "error": error("attachmentsRefused"), "attachments": attachments }),
        ),
        ChatError::TooLarge(attachment) => Answer::json(
            status("payloadTooLarge"),
            &json!({ "error": error("attachmentsRefused"), "attachments": [attachment] }),
        ),
    }
}

/// The attachment ids a body names under `key`; none when it names none.
fn attachment_ids(b: &Value, key: &str) -> Result<Option<Vec<String>>, Answer> {
    match b.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| {
                i.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| invalid(&format!("{key} lists attachment ids as text")))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err(invalid(&format!("{key} is a list of attachment ids"))),
    }
}

/// Whether a request is an upload: a file posted to a session's attachments as itself. A JSON
/// body there names a record instead.
#[must_use]
pub fn is_upload(method: &str, url: &str, content_type: &str) -> bool {
    method == "POST"
        && content_type != "application/json"
        && path_match(value("CHAT_PATHS", "attachments"), crate::path_of(url)).is_some()
}

/// Take an upload as it arrives, the file named by the query.
pub fn upload(
    shared: &Shared,
    url: &str,
    content_type: &str,
    length: Option<u64>,
    body: &mut dyn std::io::Read,
) -> Answer {
    let Some(id) = path_match(value("CHAT_PATHS", "attachments"), crate::path_of(url))
        .and_then(|mut holes| holes.pop())
    else {
        return Answer::not_found();
    };
    let param = text("ATTACHMENT_NAME_PARAM");
    let Some(name) =
        nightshift_domain::url_text::query_value(url, param).filter(|n| !n.trim().is_empty())
    else {
        return invalid(&format!(
            "an upload names its file with the {param} query parameter"
        ));
    };
    match shared.chat.upload(&id, &name, content_type, length, body) {
        Ok(view) => Answer::json(status("created"), &view),
        Err(e) => {
            // The rest of a refused upload is read and dropped, so the browser hears the answer
            // rather than a connection cut while it was still sending.
            if let Err(read) = std::io::copy(body, &mut std::io::sink()) {
                eprintln!("ns ui: the rest of a refused upload to {id} could not be read: {read}");
            }
            failed(e)
        }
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
            attachments: attachment_ids(b, "attachments")?.unwrap_or_default(),
        },
        "edit" => LineChange::Edit {
            id: text("id")?,
            text: text("text")?,
            attachments: attachment_ids(b, "attachments")?,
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
                "queue": shared.chat.line_view(id, &line),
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
            optional_text(&b, "shiftId")?,
        ))
    })();
    let (connection, model, effort, project, shift) = match fields {
        Ok(f) => f,
        Err(a) => return a,
    };
    let seat = Seat {
        host: host.to_owned(),
        connection,
        model,
        effort,
    };
    let asks = match b.get("askBefore").map(ask_before).transpose() {
        Ok(asks) => asks,
        Err(a) => return a,
    };
    let planning = match planning_change(&b) {
        Ok(planning) => planning,
        Err(a) => return a,
    };
    if let Err(e) = shared.chat.check_planning(&seat.host, &planning, &[]) {
        return failed(e);
    }
    let started = || {
        let started = shared.chat.start_on(&seat, purpose, project, shift)?;
        if planning == PlanningChange::default() {
            return Ok(started);
        }
        shared.chat.plan_with(&started.id, planning)
    };
    let Some(asks) = asks else {
        return summary(started());
    };
    by_person(call, || {
        summary(started().and_then(|s| shared.chat.ask_before(&s.id, asks)))
    })
}

fn summary(done: Result<Summary, ChatError>) -> Answer {
    done.map_or_else(failed, |s| Answer::json(status("ok"), &s.to_json()))
}

/// Which changes a conversation asks about, by the contract's name.
fn ask_before(v: &Value) -> Result<AskBefore, Answer> {
    v.as_str().and_then(AskBefore::from_key).ok_or_else(|| {
        invalid(&format!(
            "askBefore is one of {}",
            values("APPROVAL_POLICIES").join(", ")
        ))
    })
}

/// How a conversation is to plan, from the fields a body names.
fn planning_change(b: &Value) -> Result<PlanningChange, Answer> {
    let plan_mode = match b.get("planMode") {
        None => None,
        Some(Value::Bool(on)) => Some(*on),
        Some(_) => return Err(invalid("planMode is true or false")),
    };
    let skills = match b.get("skills") {
        None => None,
        Some(Value::Array(all)) => Some(
            all.iter()
                .map(|s| {
                    SkillRef::from_json(s)
                        .ok_or_else(|| invalid("each of skills names its source and its key"))
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Some(_) => return Err(invalid("skills is a list of skills")),
    };
    Ok(PlanningChange { plan_mode, skills })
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
    if let Some(title) = b.get("title") {
        let Some(title) = title
            .as_str()
            .filter(|_| b.as_object().is_some_and(|o| o.len() == 1))
        else {
            return invalid("title is text, and is changed on its own");
        };
        return summary(shared.chat.rename(id, title));
    }
    if let Some(asks) = b.get("askBefore") {
        return match ask_before(asks) {
            Ok(asks) => by_person(call, || summary(shared.chat.ask_before(id, asks))),
            Err(a) => a,
        };
    }
    let planning = match planning_change(&b) {
        Ok(planning) => planning,
        Err(a) => return a,
    };
    if planning != PlanningChange::default() {
        if b.as_object().is_some_and(|o| o.len() != 1) {
            return invalid("planMode and skills are each changed on their own");
        }
        // Out of its plan mode an agent may change files, so only the person's own click turns it.
        let turns_mode = planning.plan_mode.is_some();
        let plan = || summary(shared.chat.plan_with(id, planning));
        return if turns_mode {
            by_person(call, plan)
        } else {
            plan()
        };
    }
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
    summary(shared.chat.change(id, to))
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

/// A session's attachments: a record named in JSON, an attached image to show, one to take off.
/// An upload, which arrives as itself, is taken by [`upload`] before its body is read.
fn attachment_route(shared: &Shared, call: &Call, path: &str) -> Option<Answer> {
    if call.method == "POST" {
        let id = path_match(value("CHAT_PATHS", "attachments"), path)?.remove(0);
        let b = body(call);
        let (Some(record), Some(path)) = (
            b.get("record").and_then(Value::as_str),
            b.get("path").and_then(Value::as_str),
        ) else {
            return Some(invalid("a record attachment names its record and path"));
        };
        return Some(
            shared
                .chat
                .attach_record(&id, record, path, b.get("name").and_then(Value::as_str))
                .map_or_else(failed, |v| Answer::json(status("created"), &v)),
        );
    }
    if let Some(holes) = path_match(value("CHAT_PATHS", "attachment"), path) {
        let (id, attachment) = (holes[0].clone(), holes[1].clone());
        return match call.method {
            "GET" => Some(
                shared
                    .chat
                    .attached_image(&id, &attachment)
                    .map_or_else(failed, |(media, bytes)| {
                        Answer::bytes(status("ok"), &media, bytes)
                    }),
            ),
            "DELETE" => Some(
                shared
                    .chat
                    .detach(&id, &attachment)
                    .map_or_else(failed, |()| Answer::no_content()),
            ),
            _ => None,
        };
    }
    None
}

fn session_route(shared: &Shared, call: &Call, path: &str) -> Option<Answer> {
    let at = |key: &str| path_match(value("CHAT_PATHS", key), path).map(|h| h[0].clone());
    let (get, post) = (call.method == "GET", call.method == "POST");
    if let Some(id) = at("messages").filter(|_| post) {
        let b = body(call);
        let Some(text) = b.get("text").and_then(Value::as_str) else {
            return Some(invalid("text is required"));
        };
        let carried = match attachment_ids(&b, "attachments") {
            Ok(ids) => ids.unwrap_or_default(),
            Err(a) => return Some(a),
        };
        // While the agent is busy the message waits in the line, whoever sent it.
        return Some(match shared.chat.say_with(&id, text, &carried) {
            Ok(queued) => Answer::json(
                status("accepted"),
                &json!({ "accepted": true, "queued": queued }),
            ),
            Err(e) => failed(e),
        });
    }
    if let Some(answer) = attachment_route(shared, call, path) {
        return Some(answer);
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
        "DELETE" if shared.councils.holds(&id) => Some(Answer::error(
            status("conflict"),
            error("conversationInCouncil"),
            None,
        )),
        "DELETE" => Some(
            shared
                .chat
                .delete(&id)
                .map_or_else(failed, |()| Answer::no_content()),
        ),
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
                .resolve(id, receipt.clone(), b.get("held").cloned())
                .map_or_else(|e| invalid(&e), |()| Answer::no_content()),
        );
    }
    if path == value("CHAT_PATHS", "catalogAsks") && call.method == "GET" {
        return Some(Answer::json(
            status("ok"),
            &json!({ "asks": shared.chat.bridge().held(), "sessions": shared.chat.asking() }),
        ));
    }
    let id = path_match(value("CHAT_PATHS", "catalogAsk"), path)?.remove(0);
    if call.method != "POST" {
        return None;
    }
    let Some(given) = one_of("ASK_ANSWERS", body(call).get("answer")) else {
        return Some(invalid("answer must be one the person can give"));
    };
    let allowed = body(call).get("delegation").cloned();
    Some(by_person(call, || {
        let allow = || {
            allowed.map_or(Ok(()), |change| {
                shared.delegations.grant(&change).map(|_| ())
            })
        };
        shared
            .chat
            .bridge()
            .answer(&id, &given, allow)
            .map_or_else(super::delegations::failed, |()| Answer::no_content())
    }))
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
