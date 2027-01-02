//! The Agent Client Protocol, version 1, as newline JSON-RPC: Cursor's `agent acp` and
//! Antigravity's `agy acp`. The requests the app sends, what a session update means for the
//! screen, and how the person's answers go back.

use serde_json::{json, Map, Value};

use nightshift_domain::chat::{question_ask, Answer, Event, Question, State};
use nightshift_domain::worker_choice::carried_effort;

pub const PROTOCOL_VERSION: u64 = 1;
/// Cursor's own method for putting questions to the person.
pub const ASK_QUESTION_METHOD: &str = "cursor/ask_question";
/// The variable a saved Gemini key travels in, which tells Antigravity to use the Gemini API.
pub const GEMINI_KEY_ENV: &str = "GEMINI_API_KEY";
const CLIENT_NAME: &str = "nightshift";
const CLIENT_VERSION: &str = "0.1.0";

/// Which ACP host a session runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Cursor,
    Antigravity,
}

impl Host {
    /// The name its descriptor goes by.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Cursor => "cursor",
            Self::Antigravity => "antigravity",
        }
    }
}

/// What a request's error says: its message, and the detail some agents keep beside it.
#[must_use]
pub fn error_words(error: &Value) -> String {
    let words = |at: &str| error.pointer(at).and_then(Value::as_str);
    let message = words("/message").unwrap_or("the agent rejected the request");
    match words("/data/message") {
        Some(detail) if detail != message => format!("{message}: {detail}"),
        _ => message.to_owned(),
    }
}

/// Whether a refused resume means the agent no longer has the conversation.
#[must_use]
pub fn conversation_gone(host: Host, error: &str) -> bool {
    match host {
        Host::Cursor => error.contains("Session \"") && error.ends_with("not found"),
        Host::Antigravity => error.contains("Failed to read session"),
    }
}

/// The protocol's error code for a request refused until the agent is signed in.
const AUTH_REQUIRED: i64 = -32000;

/// Whether a request's error says the agent has to be signed in first.
#[must_use]
pub fn needs_sign_in(error: &Value) -> bool {
    error.get("code").and_then(Value::as_i64) == Some(AUTH_REQUIRED)
}

/// The folder a request was refused in because the person has not told the agent to trust it.
/// `words` are the host's refusal words; empty means the host asks no such thing. `cwd` is the
/// folder the session works in, used when the error names none.
#[must_use]
pub fn untrusted_folder(error: &Value, words: &str, cwd: &str) -> Option<String> {
    if words.is_empty() || !error_words(error).contains(words) {
        return None;
    }
    let folder = error
        .pointer("/data/workspacePath")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .unwrap_or(cwd);
    Some(folder.to_owned())
}

/// Cursor's ask mode: questions and answers, with no edits and no commands.
pub const ASK_MODE: &str = "ask";
/// The command line for a session; a saved Gemini key moves Antigravity to the Gemini API. In a
/// folder the app made for itself, Cursor is told to trust it, as there is nothing in it to decide on.
/// A reviewer answers in ask mode, with the sandbox on.
#[must_use]
pub fn arguments(host: Host, gemini_key: bool, own_folder: bool, reviewer: bool) -> Vec<String> {
    match host {
        Host::Cursor => {
            let mut args = Vec::new();
            if own_folder || reviewer {
                args.push("--trust".to_owned());
            }
            if reviewer {
                args.extend(crate::host::hosts::reading_options("cursor"));
            }
            args.push("acp".to_owned());
            args
        }
        Host::Antigravity if gemini_key => vec![
            "--settings".to_owned(),
            json!({ "modelProvider": "gemini" }).to_string(),
            "acp".to_owned(),
            "--stdio".to_owned(),
        ],
        Host::Antigravity => vec!["acp".to_owned(), "--stdio".to_owned()],
    }
}

/// The settings of the folder a Cursor reviewer works in. Cursor reads any file without asking, so what
/// a reviewer must not reach is denied here. A folder's lists take the place of the person's own, and a
/// denial counts before anything allowed.
#[must_use]
pub fn reviewer_settings() -> Value {
    json!({ "permissions": {
        "allow": [],
        "deny": ["Read(**)", "Write(**)", "Shell(*)", "WebFetch(*)", "Mcp(*:*)"],
    } })
}

/// A JSON-RPC request.
#[must_use]
pub fn request(id: u64, method: &str, params: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

/// A JSON-RPC notification.
#[must_use]
pub fn notification(method: &str, params: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

/// The handshake's parameters: no file system and no terminal; Antigravity also takes forms.
#[must_use]
pub fn initialize_params(host: Host) -> Value {
    let mut caps =
        json!({ "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false });
    if host == Host::Antigravity {
        caps["elicitation"] = json!({ "form": {} });
    }
    json!({ "protocolVersion": PROTOCOL_VERSION, "clientCapabilities": caps, "clientInfo": { "name": CLIENT_NAME, "version": CLIENT_VERSION } })
}

/// The session's own MCP server, as `session/new` and its resume take it.
#[must_use]
pub fn mcp_servers(server: &str, url: &str, token: &str) -> Value {
    json!([{ "name": server, "type": "http", "url": url, "headers": [{ "name": "Authorization", "value": format!("Bearer {token}") }] }])
}

/// A new or resumed session's parameters: the MCP servers it is given, and for Antigravity the
/// instructions, which it appends to its system prompt.
#[must_use]
pub fn session_params(
    host: Host,
    cwd: &str,
    servers: &Value,
    resume: Option<&str>,
    instructions: &str,
) -> Value {
    let mut params = json!({
        "cwd": cwd,
        "mcpServers": servers,
    });
    if host == Host::Antigravity {
        params["_meta"] = json!({ "antigravity": { "systemPrompt": { "append": instructions } } });
    }
    if let Some(id) = resume {
        params["sessionId"] = json!(id);
    }
    params
}

/// The parameters that put Cursor's session in ask mode.
#[must_use]
pub fn ask_mode_params(session: &str) -> Value {
    json!({ "sessionId": session, "modeId": ASK_MODE })
}

/// The method that opens a session: new, or the host's way to take an old one up.
#[must_use]
pub fn open_method(host: Host, resume: bool) -> &'static str {
    match (host, resume) {
        (_, false) => "session/new",
        (Host::Cursor, true) => "session/load",
        (Host::Antigravity, true) => "session/resume",
    }
}

#[must_use]
pub fn prompt_params(session: &str, text: &str, images: &[(&str, &str)]) -> Value {
    let mut prompt = vec![json!({ "type": "text", "text": text })];
    prompt.extend(
        images
            .iter()
            .map(|(media, data)| json!({ "type": "image", "mimeType": media, "data": data })),
    );
    json!({ "sessionId": session, "prompt": prompt })
}

/// Whether the agent's reply to `initialize` says its prompts take image blocks. An agent that
/// does not say so takes none, as the protocol reads a capability left out.
#[must_use]
pub fn takes_images(initialized: &Value) -> bool {
    initialized
        .pointer("/agentCapabilities/promptCapabilities/image")
        .and_then(Value::as_bool)
        == Some(true)
}

/// ACP has no system-prompt field; Cursor hears a new session's purpose as its first prompt's lead.
#[must_use]
pub fn with_instructions(text: &str, instructions: &str) -> String {
    if instructions.is_empty() {
        text.to_owned()
    } else {
        format!("{instructions}\n\n{text}")
    }
}

/// The session id a reply names.
#[must_use]
pub fn session_id(result: &Value) -> Option<String> {
    result
        .get("sessionId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// The value a session takes for `wanted`: the id itself when the session lists it, else the
/// session's entry for the same model, named without the effort the id carries. Cursor's ACP takes
/// one entry per model, with the variant its own settings chose, not the ids its CLI lists.
#[must_use]
pub fn session_model(opened: &Value, wanted: &str) -> Option<String> {
    let listed = opened.pointer("/models/availableModels")?.as_array()?;
    let field =
        |entry: &Value, key: &str| entry.get(key).and_then(Value::as_str).map(str::to_owned);
    if listed
        .iter()
        .any(|entry| field(entry, "modelId").as_deref() == Some(wanted))
    {
        return Some(wanted.to_owned());
    }
    let effort = carried_effort(wanted);
    let base = wanted
        .strip_suffix(&format!("-{effort}"))
        .filter(|_| !effort.is_empty())
        .unwrap_or(wanted);
    listed
        .iter()
        .find(|entry| field(entry, "name").as_deref() == Some(base))
        .and_then(|entry| field(entry, "modelId"))
}

fn text_block(content: Option<&Value>) -> String {
    content
        .filter(|c| c.get("type").and_then(Value::as_str) == Some("text"))
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

/// A tool's name: Cursor's title or kind; Antigravity's name.
fn tool_name(host: Host, call: &Value) -> Option<String> {
    let field = |k: &str| {
        call.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    match host {
        Host::Cursor => Some(
            field("title")
                .or_else(|| field("kind"))
                .unwrap_or_else(|| "tool".to_owned()),
        ),
        Host::Antigravity => field("name"),
    }
}

fn tool_input(call: &Value) -> Value {
    call.get("rawInput")
        .or_else(|| call.get("args"))
        .cloned()
        .unwrap_or_else(|| json!({}))
}

fn tool_text(host: Host, content: Option<&Value>) -> String {
    let Some(items) = content.and_then(Value::as_array) else {
        return String::new();
    };
    items
        .iter()
        .map(|i| match host {
            Host::Cursor if i.get("type").and_then(Value::as_str) == Some("content") => {
                text_block(i.get("content"))
            }
            Host::Antigravity if i.get("type").and_then(Value::as_str) == Some("text") => i
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            _ => String::new(),
        })
        .collect()
}

/// What one `session/update` means for the screen. Thoughts, plans and command lists show nothing.
#[must_use]
pub fn update_events(host: Host, params: &Value) -> Vec<Event> {
    let Some(update) = params.get("update").filter(|u| u.is_object()) else {
        return Vec::new();
    };
    let kind = update
        .get("sessionUpdate")
        .and_then(Value::as_str)
        .unwrap_or("");
    match kind {
        "agent_thought_chunk" => return text_event(update, Event::ThinkingDelta),
        "agent_message_chunk" => return text_event(update, Event::TextDelta),
        _ => {}
    }
    let Some(id) = update
        .get("toolCallId")
        .and_then(Value::as_str)
        .filter(|i| !i.is_empty())
        .map(str::to_owned)
    else {
        return Vec::new();
    };
    match kind {
        "tool_call" => tool_call_event(host, update, id).into_iter().collect(),
        "tool_call_update" => tool_result_event(host, update, id).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// A chunk's text as the event `make` builds, nothing when it is empty.
fn text_event(update: &Value, make: fn(String) -> Event) -> Vec<Event> {
    let text = text_block(update.get("content"));
    if text.is_empty() {
        Vec::new()
    } else {
        vec![make(text)]
    }
}

/// A `tool_call` update as the call it starts, when the host names the tool.
fn tool_call_event(host: Host, update: &Value, id: String) -> Option<Event> {
    let name = tool_name(host, update)?;
    let input = match host {
        Host::Cursor => update.get("rawInput").cloned().unwrap_or_else(|| json!({})),
        Host::Antigravity => tool_input(update),
    };
    Some(Event::ToolCall { id, name, input })
}

/// A `tool_call_update` as the call's result, once the call has finished.
fn tool_result_event(host: Host, update: &Value, id: String) -> Option<Event> {
    let status = update.get("status").and_then(Value::as_str).unwrap_or("");
    let finished = match host {
        Host::Cursor => matches!(status, "completed" | "failed"),
        Host::Antigravity => {
            matches!(status, "completed" | "failed" | "error" | "cancelled")
                && tool_name(host, update).is_some()
        }
    };
    if !finished {
        return None;
    }
    let text = tool_text(host, update.get("content"));
    let text = if host == Host::Antigravity && text.is_empty() {
        status.to_owned()
    } else {
        text
    };
    Some(Event::ToolResult {
        id,
        is_error: status != "completed",
        text,
    })
}

/// How a prompt's reply ends the turn, by its stop reason.
#[must_use]
pub fn turn_failed(host: Host, stop_reason: &str) -> bool {
    match host {
        Host::Cursor => stop_reason != "end_turn" && stop_reason != "cancelled",
        Host::Antigravity => stop_reason == "refusal" || stop_reason == "cancelled",
    }
}

/// A permission request: the tool, the arguments the person sees, and the options offered.
#[derive(Debug, Clone, PartialEq)]
pub struct Permission {
    pub tool: String,
    pub input: Value,
    /// `(optionId, kind)`.
    pub options: Vec<(String, String)>,
}

/// The permission a `session/request_permission` asks for.
#[must_use]
pub fn permission(host: Host, params: &Value) -> Option<Permission> {
    let call = params.get("toolCall").filter(|c| c.is_object());
    let options = params
        .get("options")
        .and_then(Value::as_array)
        .map_or_default(|o| {
            o.iter()
                .filter_map(|x| {
                    Some((
                        x.get("optionId")?.as_str()?.to_owned(),
                        x.get("kind")?.as_str()?.to_owned(),
                    ))
                })
                .collect()
        });
    match host {
        Host::Cursor => {
            let call = call?;
            let tool = tool_name(host, call).unwrap_or_else(|| "tool".to_owned());
            let input = call
                .get("rawInput")
                .cloned()
                .unwrap_or_else(|| json!({ "title": tool }));
            Some(Permission {
                tool,
                input,
                options,
            })
        }
        Host::Antigravity => {
            let tool = call
                .and_then(|c| tool_name(host, c))
                .unwrap_or_else(|| "tool".to_owned());
            Some(Permission {
                tool,
                input: call.map_or_else(|| json!({}), tool_input),
                options,
            })
        }
    }
}

/// Whether an agent asks to use one of the app's own tools, which Cursor titles
/// `<server>-<tool>: <tool>` and Antigravity names `mcp_<server>_<tool>`: they read, or hold every
/// write for the person themselves.
#[must_use]
pub fn own_catalog_tool(host: Host, tool: &str, server: &str, catalog_tools: &[&str]) -> bool {
    catalog_tools.iter().any(|t| match host {
        Host::Cursor => tool == format!("{server}-{t}: {t}"),
        Host::Antigravity => tool == format!("mcp_{server}_{t}"),
    })
}

/// The reply to a permission request: a one-time grant or refusal before a standing one; cancelled
/// when the request offers neither.
#[must_use]
pub fn permission_reply(host: Host, options: &[(String, String)], allow: bool) -> Value {
    let (once, always, prefix) = if allow {
        ("allow_once", "allow_always", "allow")
    } else {
        ("reject_once", "reject_always", "reject")
    };
    let pick = options
        .iter()
        .find(|(_, k)| k == once)
        .or_else(|| options.iter().find(|(_, k)| k == always))
        .or_else(|| {
            (host == Host::Antigravity)
                .then(|| options.iter().find(|(_, k)| k.starts_with(prefix)))
                .flatten()
        });
    match pick {
        Some((id, _)) => json!({ "outcome": { "outcome": "selected", "optionId": id } }),
        None => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}

/// Cursor's questions: each one's id, prompt and options by id and label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorQuestion {
    pub id: String,
    pub prompt: String,
    pub options: Vec<(String, String)>,
}

/// The questions a `cursor/ask_question` puts.
#[must_use]
pub fn cursor_questions(params: &Value) -> Option<Vec<CursorQuestion>> {
    let qs: Vec<CursorQuestion> = params
        .get("questions")?
        .as_array()?
        .iter()
        .filter_map(|q| {
            let options: Vec<(String, String)> = q
                .get("options")?
                .as_array()?
                .iter()
                .filter_map(|o| {
                    Some((
                        o.get("id")?.as_str()?.to_owned(),
                        o.get("label")?.as_str()?.to_owned(),
                    ))
                })
                .collect();
            (!options.is_empty()).then(|| {
                Some(CursorQuestion {
                    id: q.get("id")?.as_str()?.to_owned(),
                    prompt: q.get("prompt")?.as_str()?.to_owned(),
                    options,
                })
            })?
        })
        .collect();
    (!qs.is_empty()).then_some(qs)
}

/// Cursor's questions as the one ask a session records. An answer names options by id and has no
/// place for other words.
#[must_use]
pub fn cursor_ask(questions: &[CursorQuestion]) -> (String, Value) {
    question_ask(
        &questions
            .iter()
            .map(|q| Question {
                question: q.prompt.clone(),
                options: q.options.iter().map(|(_, l)| l.clone()).collect(),
                other: false,
            })
            .collect::<Vec<_>>(),
    )
}

/// The reply to Cursor's questions: each chosen option by id, or cancelled.
#[must_use]
pub fn cursor_answers(questions: &[CursorQuestion], answer: &Answer) -> Value {
    let chosen = answer.chosen().unwrap_or_default();
    let picked: Vec<Value> = questions
        .iter()
        .filter_map(|q| {
            let label = chosen
                .iter()
                .find(|(p, _)| *p == q.prompt)
                .map(|(_, a)| a)?;
            let (id, _) = q.options.iter().find(|(_, l)| l == label)?;
            Some(json!({ "questionId": q.id, "selectedOptionIds": [id] }))
        })
        .collect();
    if matches!(answer, Answer::Deny(_)) || picked.is_empty() {
        json!({ "outcome": { "outcome": "cancelled" } })
    } else {
        json!({ "outcome": { "outcome": "answered", "answers": picked } })
    }
}

/// One question in an Antigravity form, with its choices by label and value, and the free-text
/// field beside them when the form has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormQuestion {
    pub key: String,
    pub other_key: Option<String>,
    pub question: String,
    pub choices: Vec<(String, String)>,
}

/// The questions an `elicitation/create` form asks; a `<key>_other` field stays with its question.
#[must_use]
pub fn form_questions(params: &Value) -> Vec<FormQuestion> {
    let Some(props) = params
        .pointer("/requestedSchema/properties")
        .and_then(Value::as_object)
    else {
        return Vec::new();
    };
    props
        .iter()
        .filter(|(k, _)| !k.ends_with("_other"))
        .filter_map(|(key, p)| {
            let title = p.get("title")?.as_str().filter(|t| !t.is_empty())?;
            let choices: Vec<(String, String)> = p
                .get("oneOf")?
                .as_array()?
                .iter()
                .filter_map(|c| {
                    Some((
                        c.get("title")?.as_str()?.to_owned(),
                        c.get("const")?.as_str()?.to_owned(),
                    ))
                })
                .collect();
            if choices.is_empty() {
                return None;
            }
            let other = format!("{key}_other");
            Some(FormQuestion {
                key: key.clone(),
                other_key: props.get(&other).filter(|o| o.is_object()).map(|_| other),
                question: title.to_owned(),
                choices,
            })
        })
        .collect()
}

/// A form's questions as the one ask a session records. A question takes other words when the form
/// has a free-text field beside it.
#[must_use]
pub fn form_ask(params: &Value) -> (String, Value) {
    question_ask(
        &form_questions(params)
            .into_iter()
            .map(|q| Question {
                question: q.question,
                options: q.choices.into_iter().map(|(l, _)| l).collect(),
                other: q.other_key.is_some(),
            })
            .collect::<Vec<_>>(),
    )
}

/// The form's result: a listed choice as its value, anything else in the free-text field.
#[must_use]
pub fn form_reply(params: &Value, answer: &Answer) -> Value {
    let Some(chosen) = answer.chosen() else {
        return json!({ "action": "decline" });
    };
    let mut content = Map::new();
    for q in form_questions(params) {
        let Some((_, pick)) = chosen.iter().find(|(text, _)| *text == q.question) else {
            continue;
        };
        match q.choices.iter().find(|(label, _)| label == pick) {
            Some((_, v)) => {
                content.insert(q.key, json!(v));
            }
            None => {
                if let Some(other) = q.other_key {
                    content.insert(other, json!(pick));
                }
            }
        }
    }
    if content.is_empty() {
        json!({ "action": "decline" })
    } else {
        json!({ "action": "accept", "content": content })
    }
}

/// The turn's close as events, from a prompt reply's stop reason.
#[must_use]
pub fn turn_end(host: Host, stop_reason: &str, text: &str) -> Vec<Event> {
    let mut out = Vec::new();
    if !text.is_empty() {
        out.push(Event::Message {
            assistant: true,
            text: text.to_owned(),
        });
    }
    out.push(Event::TurnEnd {
        is_error: turn_failed(host, stop_reason),
        text: text.to_owned(),
    });
    out.push(Event::State(State::Idle));
    out
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::{
        arguments, cursor_answers, cursor_ask, cursor_questions, form_ask, form_questions,
        form_reply, permission, permission_reply, session_model, untrusted_folder, update_events,
        Host,
    };
    use nightshift_domain::chat::{questions_in, Answer, Event};

    #[test]
    fn a_chosen_model_is_sent_as_the_entry_the_session_lists_for_it() {
        let opened = json!({ "models": { "availableModels": [
            { "modelId": "composer-2.5[fast=true]", "name": "composer-2.5" },
            { "modelId": "gpt-6.2-sol[context=272k,reasoning=high,fast=false]", "name": "gpt-6.2-sol" },
        ] } });
        let pick = |wanted| session_model(&opened, wanted);
        assert_eq!(
            pick("composer-2.5").as_deref(),
            Some("composer-2.5[fast=true]")
        );
        assert_eq!(
            pick("composer-2.5-fast").as_deref(),
            Some("composer-2.5[fast=true]")
        );
        assert_eq!(
            pick("gpt-6.2-sol-xhigh-fast").as_deref(),
            Some("gpt-6.2-sol[context=272k,reasoning=high,fast=false]")
        );
        assert_eq!(
            pick("composer-2.5[fast=true]").as_deref(),
            Some("composer-2.5[fast=true]")
        );
        assert_eq!(pick("grok-4.7"), None);
        assert_eq!(session_model(&json!({}), "composer-2.5"), None);
    }

    fn lines(recording: &str) -> Vec<Value> {
        recording
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn a_thought_streams_as_thinking_and_not_as_the_reply() {
        let thought = json!({ "update": { "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": "Which fruit?" } } });
        assert_eq!(
            update_events(Host::Cursor, &thought),
            [Event::ThinkingDelta("Which fruit?".into())]
        );
    }

    #[test]
    fn cursors_recorded_search_reads_its_text_tools_and_permission() {
        let all = lines(include_str!(
            "../../../../../../app/fixtures/chat/cursor-pear.jsonl"
        ));
        let events: Vec<Event> = all
            .iter()
            .filter(|l| l["method"] == "session/update")
            .flat_map(|l| update_events(Host::Cursor, &l["params"]))
            .collect();
        assert_eq!(
            events.first(),
            Some(&Event::TextDelta(
                "I'll search for that exact term now.".into()
            ))
        );
        assert!(
            matches!(&events[1], Event::ToolCall { id, name, .. } if id == "call-1" && name == "Web Search")
        );
        assert!(
            matches!(&events[2], Event::ToolResult { id, is_error: false, .. } if id == "call-1")
        );
        assert_eq!(events.last(), Some(&Event::TextDelta("pear".into())));
        let asked = all
            .iter()
            .find(|l| l["method"] == "session/request_permission")
            .unwrap();
        let p = permission(Host::Cursor, &asked["params"]).unwrap();
        assert_eq!(p.tool, "Web search: nightshift-cursor-pear-probe");
        assert_eq!(
            permission_reply(Host::Cursor, &p.options, true)["outcome"]["optionId"],
            "allow-once"
        );
    }

    #[test]
    fn antigravitys_recorded_form_takes_a_choice_by_value_and_free_text_beside_it() {
        let form = &lines(include_str!(
            "../../../../../../app/fixtures/chat/antigravity-question.jsonl"
        ))[0]["params"];
        let q = &form_questions(form)[0];
        assert_eq!(q.question, "Which color do you prefer?");
        let pick = |a: &str| {
            Answer::Allow(Some(
                json!({ "answers": { "Which color do you prefer?": a } }),
            ))
        };
        assert_eq!(
            form_reply(form, &pick("Blue")),
            json!({ "action": "accept", "content": { "q1": "2" } })
        );
        assert_eq!(
            form_reply(form, &pick("Green")),
            json!({ "action": "accept", "content": { "q1_other": "Green" } })
        );
        assert_eq!(
            form_reply(form, &Answer::Deny("no".into())),
            json!({ "action": "decline" })
        );
    }

    #[test]
    fn other_words_are_offered_only_where_the_agent_takes_them() {
        let takes_other = |(_, input): (String, Value)| questions_in(&input).unwrap()[0].other;
        let recording = lines(include_str!(
            "../../../../../../app/fixtures/chat/antigravity-question.jsonl"
        ));
        let mut form = recording[0]["params"].clone();
        assert!(takes_other(form_ask(&form)));
        form["requestedSchema"]["properties"]
            .as_object_mut()
            .unwrap()
            .remove("q1_other");
        assert!(!takes_other(form_ask(&form)));

        let params = json!({ "questions": [
            { "id": "q1", "prompt": "Which one?", "options": [{ "id": "a", "label": "First" }] },
        ] });
        let asked = cursor_questions(&params).unwrap();
        assert!(!takes_other(cursor_ask(&asked)));
        let picked = Answer::Allow(Some(json!({ "answers": { "Which one?": "First" } })));
        assert_eq!(
            cursor_answers(&asked, &picked)["outcome"]["answers"],
            json!([{ "questionId": "q1", "selectedOptionIds": ["a"] }])
        );
    }

    #[test]
    fn antigravitys_recorded_hello_and_permission_read_into_events() {
        let hello = lines(include_str!(
            "../../../../../../app/fixtures/chat/antigravity-hello.jsonl"
        ));
        let text: String = hello
            .iter()
            .flat_map(|l| update_events(Host::Antigravity, &l["params"]))
            .filter_map(|e| {
                if let Event::TextDelta(t) = e {
                    Some(t)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(text, "hello from the recording");
        let asked = lines(include_str!(
            "../../../../../../app/fixtures/chat/antigravity-permission.jsonl"
        ));
        let request = asked
            .iter()
            .find(|l| l["method"] == "session/request_permission")
            .unwrap();
        assert_eq!(
            permission(Host::Antigravity, &request["params"])
                .unwrap()
                .tool,
            "write_file"
        );
    }

    #[test]
    fn a_folder_the_person_has_not_trusted_is_named_and_never_trusted_for_them() {
        let words = "Workspace Trust Required";
        let named = json!({ "code": -32600, "message": "Invalid request: Workspace Trust Required: /work is not trusted.", "data": { "workspacePath": "/work" } });
        assert_eq!(
            untrusted_folder(&named, words, "/work/project").as_deref(),
            Some("/work")
        );
        let unnamed =
            json!({ "code": -32600, "message": "Invalid request: Workspace Trust Required" });
        assert_eq!(
            untrusted_folder(&unnamed, words, "/work/project").as_deref(),
            Some("/work/project")
        );
        assert_eq!(untrusted_folder(&named, "", "/work/project"), None);
        assert_eq!(
            untrusted_folder(
                &json!({ "code": -32000, "message": "Authentication required" }),
                words,
                "/work/project"
            ),
            None
        );
        assert_eq!(arguments(Host::Cursor, false, false, false), ["acp"]);
        // A folder the app made for itself is the app's to trust.
        assert_eq!(
            arguments(Host::Cursor, false, true, false),
            ["--trust", "acp"]
        );
    }
}
