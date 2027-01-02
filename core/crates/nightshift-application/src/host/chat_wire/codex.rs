//! Codex over its experimental `codex app-server`: newline JSON-RPC on stdio. The requests the app
//! sends, and what each line Codex prints means: events for the screen, replies to the app's
//! requests, and asks the person answers.

pub mod access;

use serde_json::{json, Map, Value};

use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::{self, Answer, ContextReport, Event, Question, State};
use nightshift_domain::said;

use crate::system::clock;

/// Codex reads the session's token from this variable; the name travels in the protocol, the
/// token does not.
pub const TOKEN_ENV: &str = "NIGHTSHIFT_MCP_TOKEN";

use access::Access;

const CLIENT_NAME: &str = "nightshift";
const CLIENT_VERSION: &str = "0.1.0";
/// Every command asks, and the person, not a reviewer model, answers.
const APPROVAL_POLICY: &str = "untrusted";
const SANDBOX: &str = "workspace-write";
/// A thread no one answers never asks: what its sandbox refuses fails, and the agent goes on.
const CONFIG_FILE: &str = "config.toml";
const UNATTENDED_APPROVAL: &str = "never";
const FULL_SANDBOX: &str = "danger-full-access";
const READ_SANDBOX: &str = "read-only";
const REVIEWER: &str = "user";
/// The features of Codex that reach past the message a reviewer of what agents are told is given.
const REVIEWER_LACKS: [&str; 10] = [
    "shell_tool",
    "unified_exec",
    "view_image",
    "memories",
    "apps",
    "plugins",
    "multi_agent",
    "browser_use",
    "computer_use",
    "image_generation",
];
const TEXT_LIMIT: usize = 2_000;
/// How many things said are asked for at once.
const ITEMS_AT_ONCE: usize = 200;
const MCP_TOOL_CALL: &str = "mcp_tool_call";
/// The choice Codex's own client adds to a question that takes other words, by its label.
const OTHER_CHOICE: &str = "None of the above";
/// What marks an answer as the person's own words, not a choice.
const NOTE_MARK: &str = "user_note: ";

/// `codex app-server` over stdio.
#[must_use]
pub fn arguments() -> Vec<String> {
    vec!["app-server".to_owned()]
}

#[must_use]
pub fn initialize(id: u64) -> Value {
    // Questions (`item/tool/requestUserInput`) are an experimental method.
    json!({ "id": id, "method": "initialize", "params": {
        "clientInfo": { "name": CLIENT_NAME, "version": CLIENT_VERSION }, "capabilities": { "experimentalApi": true },
    } })
}

#[must_use]
pub fn initialized() -> Value {
    json!({ "method": "initialized" })
}

/// What a conversation starts with.
pub struct Thread<'a> {
    pub cwd: &'a str,
    pub model: Option<&'a str>,
    pub resume: Option<&'a str>,
    /// With `resume`: fork that thread through this turn, inclusive, into a thread of its own,
    /// and leave the resumed one as it is.
    pub fork_through: Option<&'a str>,
    pub mcp_url: &'a str,
    pub server: &'a str,
    pub instructions: &'a str,
    /// The access a thread no one answers works with: it never asks, and its sandbox is the
    /// project with its git history, or lifted. `None` asks the person about every command.
    pub unattended: Option<nightshift_domain::scheduled::Access>,
}

/// How long, in seconds, Codex waits for one of the app's tools: a change waits for the person's yes.
const TOOL_WAIT: u64 = 600;

/// Start a thread, resume the session's own, or fork one through an earlier turn. The MCP block
/// is Codex config, in snake case.
#[must_use]
pub fn thread(id: u64, t: &Thread) -> Value {
    let mut params = json!({
        "cwd": t.cwd,
        "approvalPolicy": APPROVAL_POLICY,
        "sandbox": SANDBOX,
        "approvalsReviewer": REVIEWER,
        "developerInstructions": t.instructions,
        "config": { "mcp_servers": { t.server: { "url": t.mcp_url, "bearer_token_env_var": TOKEN_ENV, "tool_timeout_sec": TOOL_WAIT } } },
    });
    if let Some(m) = t.model {
        params["model"] = json!(m);
    }
    match t.unattended {
        Some(nightshift_domain::scheduled::Access::Project) => {
            params["approvalPolicy"] = json!(UNATTENDED_APPROVAL);
            params["config"]["sandbox_workspace_write"] = json!({
                "writable_roots": [std::path::Path::new(t.cwd).join(".git").display().to_string()],
            });
        }
        Some(nightshift_domain::scheduled::Access::Full) => {
            params["approvalPolicy"] = json!(UNATTENDED_APPROVAL);
            params["sandbox"] = json!(FULL_SANDBOX);
        }
        Some(nightshift_domain::scheduled::Access::Reviewer) => {
            params["approvalPolicy"] = json!(UNATTENDED_APPROVAL);
            params["sandbox"] = json!(READ_SANDBOX);
            // Codex has no setting that leaves out the person's own `AGENTS.md`, nor one that leaves
            // out every MCP server of theirs.
            let off: Map<String, Value> = REVIEWER_LACKS
                .iter()
                .map(|feature| ((*feature).to_owned(), json!(false)))
                .collect();
            params["config"] = json!({
                "project_doc_max_bytes": 0,
                "skills": { "include_instructions": false },
                "web_search": "disabled",
                "features": off,
            });
        }
        None => {}
    }
    match (t.resume, t.fork_through) {
        (None, _) => json!({ "id": id, "method": "thread/start", "params": params }),
        (Some(thread_id), fork) => {
            params["threadId"] = json!(thread_id);
            params["excludeTurns"] = json!(true);
            let method = if let Some(turn) = fork {
                params["lastTurnId"] = json!(turn);
                "thread/fork"
            } else {
                "thread/resume"
            };
            json!({ "id": id, "method": method, "params": params })
        }
    }
}

/// Start a turn; an effort is the turn's own, so a conversation keeps the level the person chose.
/// With `access`, the turn works at the access the person gives Codex now.
/// Each image the message carries goes as a local image, which Codex reads from its path.
#[must_use]
pub fn turn(
    id: u64,
    thread_id: &str,
    message: &Outgoing,
    effort: Option<&str>,
    access: Option<&Access>,
) -> Value {
    let mut input = vec![json!({ "type": "text", "text": message.words() })];
    input.extend(
        message
            .images()
            .map(|g| json!({ "type": "localImage", "path": g.attachment.path })),
    );
    let mut params = json!({ "threadId": thread_id, "input": input });
    if let Some(e) = effort {
        params["effort"] = json!(e);
    }
    if let Some(access) = access {
        access.apply(&mut params);
    }
    json!({ "id": id, "method": "turn/start", "params": params })
}

/// The request that has the host cut the conversation down to a summary.
#[must_use]
pub fn compact(id: u64, thread_id: &str) -> Value {
    json!({ "id": id, "method": "thread/compact/start", "params": { "threadId": thread_id } })
}

/// What a token usage notification says about the room the conversation takes: the last request
/// is what the window holds now, and the window is the one the host names for the model.
fn context_of(params: &Value) -> Option<Event> {
    let usage = params.get("tokenUsage")?;
    let count = |pointer: &str| usage.pointer(pointer).and_then(Value::as_u64);
    let mut parts: Vec<(&'static str, u64)> = Vec::new();
    for (name, pointer) in [
        ("cache", "/last/cachedInputTokens"),
        ("last-turn", "/last/outputTokens"),
        ("session-total", "/total/totalTokens"),
    ] {
        if let Some(tokens) = count(pointer) {
            parts.push((name, tokens));
        }
    }
    let report = ContextReport {
        used: count("/last/totalTokens"),
        window: count("/modelContextWindow").filter(|w| *w > 0),
        model: None,
        parts,
    };
    (report != ContextReport::default()).then_some(Event::Context {
        report,
        settled: false,
    })
}

/// The request that stops a running turn.
#[must_use]
pub fn interrupt(id: u64, thread_id: &str, turn_id: &str) -> Value {
    json!({ "id": id, "method": "turn/interrupt", "params": { "threadId": thread_id, "turnId": turn_id } })
}

/// How an ask's answer goes back.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// A decision from the ones the request offers.
    Decision { allow: String, deny: String },
    /// The older approval: approved, or denied with the person's reason.
    Legacy,
    /// The permissions asked for, granted for the turn, or none.
    Permissions(Value),
    /// Each question's chosen answer, by the question's id.
    Questions(Vec<(String, Question)>),
    /// Accept or decline the form.
    Elicitation,
}

/// A request the person answers before Codex continues.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub id: Value,
    pub tool: String,
    pub input: Value,
    /// A call to the app's own catalog: the catalog holds every write for the person itself, so
    /// the app answers and the person is not asked twice.
    pub own_catalog_call: bool,
    pub reply: Reply,
}

/// What a refusal says: the person's own words, or that they declined.
fn declined(answer: &Answer) -> String {
    match answer {
        Answer::Deny(m) => m.clone(),
        Answer::Allow(_) => "The person declined.".to_owned(),
    }
}

/// The answers to `questions`, by the question's id: what was chosen for each, or the refusal. A
/// question without an answer is left out.
fn answers_to(questions: &[(String, Question)], answer: &Answer) -> Map<String, Value> {
    let chosen = answer.chosen().unwrap_or_default();
    let answered = |asked: &Question| -> Option<Vec<String>> {
        if matches!(answer, Answer::Deny(_)) {
            return Some(declined(answer))
                .filter(|said| !said.is_empty())
                .map(|said| vec![said]);
        }
        let (_, said) = chosen.iter().find(|(q, _)| *q == asked.question)?;
        (!said.is_empty()).then(|| answer_list(asked, said.clone()))
    };
    questions
        .iter()
        .filter_map(|(id, asked)| Some((id.clone(), json!({ "answers": answered(asked)? }))))
        .collect()
}

impl Ask {
    /// Whether this asks leave to act, which full access gives; a question is the person's to
    /// answer at any access.
    #[must_use]
    pub const fn asks_leave(&self) -> bool {
        matches!(
            self.reply,
            Reply::Decision { .. } | Reply::Legacy | Reply::Permissions(_)
        )
    }

    /// The JSON-RPC reply that carries `answer`.
    #[must_use]
    pub fn reply_for(&self, answer: &Answer) -> Value {
        let allowed = matches!(answer, Answer::Allow(_));
        let result = match &self.reply {
            Reply::Decision { allow, deny } => {
                json!({ "decision": if allowed { allow } else { deny } })
            }
            Reply::Legacy if allowed => json!({ "decision": "approved" }),
            Reply::Legacy => {
                json!({ "decision": { "denied": { "rejection": declined(answer) } } })
            }
            Reply::Permissions(asked) if allowed => {
                json!({ "permissions": asked, "scope": "turn" })
            }
            Reply::Permissions(_) => json!({ "permissions": {} }),
            Reply::Questions(questions) => json!({ "answers": answers_to(questions, answer) }),
            Reply::Elicitation => json!({ "action": if allowed { "accept" } else { "decline" } }),
        };
        json!({ "id": self.id, "result": result })
    }
}

/// A question's answer as Codex's own client gives it: a choice by its label, and the person's own
/// words as a note, after the choice that stands for none of those listed when any are.
fn answer_list(asked: &Question, said: String) -> Vec<String> {
    if asked.options.contains(&said) {
        return vec![said];
    }
    let note = format!("{NOTE_MARK}{said}");
    if asked.options.is_empty() {
        vec![note]
    } else {
        vec![OTHER_CHOICE.to_owned(), note]
    }
}

/// What Codex answers to one of the app's requests.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Replied {
    /// The thread it names.
    pub thread: Option<String>,
    pub access: Option<Access>,
    /// The file that holds the settings of the Codex that answers.
    pub config: Option<String>,
}

impl Replied {
    fn of(result: Option<&Value>) -> Self {
        let text = |path: &str| result?.pointer(path)?.as_str();
        Self {
            thread: text("/thread/id").map(str::to_owned),
            access: result.and_then(Access::of),
            config: text("/codexHome").map(|home| {
                std::path::Path::new(home)
                    .join(CONFIG_FILE)
                    .display()
                    .to_string()
            }),
        }
    }
}

/// What one line means.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub events: Vec<Event>,
    pub host_session_id: Option<String>,
    /// The turn Codex says has started.
    pub turn_id: Option<String>,
    /// A reply to one of the app's requests: its id, and what it says or why it failed.
    pub response: Option<(u64, Result<Replied, String>)>,
    pub ask: Option<Ask>,
    /// A request the app does not handle; it is answered so Codex does not wait.
    pub unsupported: Option<Value>,
}

fn clip(text: &str) -> String {
    if text.chars().count() > TEXT_LIMIT {
        format!("{}...", text.chars().take(TEXT_LIMIT).collect::<String>())
    } else {
        text.to_owned()
    }
}

fn describe(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other
            .get("message")
            .and_then(Value::as_str)
            .map_or_else(|| other.to_string(), str::to_owned),
    }
}

fn command_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) if parts.iter().all(Value::is_string) => parts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

fn status_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(o) => o
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        None => String::new(),
    }
}

fn string_field(params: &Value, key: &str) -> Option<String> {
    params.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn decision_names(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map_or_default(|items| {
        items
            .iter()
            .flat_map(|i| match i {
                Value::String(s) => vec![s.clone()],
                Value::Object(o) => o.keys().cloned().collect(),
                _ => Vec::new(),
            })
            .collect()
    })
}

fn command_ask(id: Value, params: &Value, legacy: bool) -> Ask {
    let names = decision_names(params.get("availableDecisions"));
    let has = |n: &str| names.iter().any(|x| x == n);
    let allow = if names.is_empty() || has("accept") {
        "accept"
    } else if has("acceptForSession") {
        "acceptForSession"
    } else {
        "accept"
    };
    let deny = if names.is_empty() || has("decline") {
        "decline"
    } else if has("cancel") {
        "cancel"
    } else {
        "decline"
    };
    let mut input = json!({ "command": command_text(params.get("command")) });
    for k in ["cwd", "reason"] {
        if let Some(v) = string_field(params, k) {
            input[k] = json!(v);
        }
    }
    Ask {
        id,
        tool: string_field(params, "kind")
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| "command".to_owned()),
        input,
        own_catalog_call: false,
        reply: if legacy {
            Reply::Legacy
        } else {
            Reply::Decision {
                allow: allow.to_owned(),
                deny: deny.to_owned(),
            }
        },
    }
}

fn file_ask(id: Value, params: &Value, legacy: bool) -> Ask {
    let mut input = json!({});
    if let Some(c) = params.get("fileChanges") {
        input["fileChanges"] = c.clone();
    }
    for k in ["reason", "grantRoot"] {
        if let Some(v) = string_field(params, k) {
            input[k] = json!(v);
        }
    }
    Ask {
        id,
        tool: "file change".to_owned(),
        input,
        own_catalog_call: false,
        reply: if legacy {
            Reply::Legacy
        } else {
            Reply::Decision {
                allow: "accept".to_owned(),
                deny: "decline".to_owned(),
            }
        },
    }
}

fn permission_ask(id: Value, params: &Value) -> Ask {
    let asked = params
        .get("permissions")
        .filter(|p| p.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let mut input = json!({ "permissions": asked });
    if let Some(r) = string_field(params, "reason") {
        input["reason"] = json!(r);
    }
    Ask {
        id,
        tool: "permissions".to_owned(),
        input,
        own_catalog_call: false,
        reply: Reply::Permissions(asked),
    }
}

fn question_ask(id: Value, params: &Value) -> Ask {
    let questions: Vec<(String, Question)> = params
        .get("questions")
        .and_then(Value::as_array)
        .map_or_default(|qs| {
            qs.iter()
                .filter_map(|q| {
                    let options: Vec<String> = q
                        .get("options")
                        .and_then(Value::as_array)
                        .map_or_default(|o| {
                            o.iter()
                                .filter_map(|x| x.get("label")?.as_str().map(str::to_owned))
                                .collect()
                        });
                    let other = options.is_empty()
                        || q.get("isOther").and_then(Value::as_bool) == Some(true);
                    Some((
                        q.get("id")?.as_str()?.to_owned(),
                        Question {
                            question: q.get("question")?.as_str()?.to_owned(),
                            options,
                            other,
                        },
                    ))
                })
                .collect()
        });
    let asked: Vec<Question> = questions.iter().map(|(_, q)| q.clone()).collect();
    let (tool, input) = chat::question_ask(&asked);
    Ask {
        id,
        tool,
        input,
        own_catalog_call: false,
        reply: Reply::Questions(questions),
    }
}

fn elicitation_ask(id: Value, params: &Value, server: &str) -> Ask {
    let own = params.get("serverName").and_then(Value::as_str) == Some(server)
        && params
            .pointer("/_meta/codex_approval_kind")
            .and_then(Value::as_str)
            == Some(MCP_TOOL_CALL);
    Ask {
        id,
        tool: "elicitation".to_owned(),
        input: params.clone(),
        own_catalog_call: own,
        reply: Reply::Elicitation,
    }
}

fn tool_name(item: &Value, fallback: &str) -> String {
    let tool = item
        .get("tool")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .unwrap_or(fallback);
    match item
        .get("server")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        Some(server) => format!("{server}/{tool}"),
        None => tool.to_owned(),
    }
}

fn item_events(item: &Value, completed: bool) -> Vec<Event> {
    let Some(id) = item.get("id").and_then(Value::as_str).map(str::to_owned) else {
        return Vec::new();
    };
    let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
    let tool_like = matches!(
        kind,
        "commandExecution" | "fileChange" | "mcpToolCall" | "dynamicToolCall"
    );
    if !completed {
        return match kind {
            "commandExecution" => vec![Event::ToolCall {
                id,
                name: "command".into(),
                input: json!({ "command": command_text(item.get("command")) }),
            }],
            "fileChange" => vec![Event::ToolCall {
                id,
                name: "file change".into(),
                input: json!({ "changes": item.get("changes").cloned().unwrap_or(Value::Null) }),
            }],
            "mcpToolCall" | "dynamicToolCall" => vec![Event::ToolCall {
                id,
                name: tool_name(item, "tool"),
                input: item.get("arguments").cloned().unwrap_or(Value::Null),
            }],
            _ => Vec::new(),
        };
    }
    if kind == "agentMessage" {
        return item
            .get("text")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map_or_default(|t| {
                vec![Event::Message {
                    assistant: true,
                    text: t.to_owned(),
                }]
            });
    }
    if kind == "reasoning" {
        // The host gives its reasoning as a summary, as the full text, or both, each in parts.
        let parts = |key: &str| -> Vec<String> {
            item.get(key)
                .and_then(Value::as_array)
                .map_or_default(|parts| {
                    parts
                        .iter()
                        .filter_map(|p| {
                            p.as_str().or_else(|| p.get("text").and_then(Value::as_str))
                        })
                        .map(str::to_owned)
                        .collect()
                })
        };
        let mut thought = parts("content");
        if thought.is_empty() {
            thought = parts("summary");
        }
        let thought = thought.join("\n\n");
        return if thought.trim().is_empty() {
            Vec::new()
        } else {
            vec![Event::Thinking(thought)]
        };
    }
    if kind == "contextCompaction" {
        return vec![Event::Compaction {
            summary: String::new(),
        }];
    }
    if !tool_like {
        return Vec::new();
    }
    let status = status_of(item.get("status"));
    let text = if kind == "commandExecution" {
        describe(item.get("aggregatedOutput").unwrap_or(&json!("")))
    } else {
        describe(
            item.get("error")
                .filter(|e| !e.is_null())
                .or_else(|| item.get("result").filter(|r| !r.is_null()))
                .or_else(|| item.get("status"))
                .unwrap_or(&json!("")),
        )
    };
    vec![Event::ToolResult {
        id,
        is_error: status == "failed" || status == "declined",
        text: clip(&text),
    }]
}

/// Asks for what was said in the conversation `thread_id`, the last first, from where `cursor` says.
#[must_use]
pub fn items(id: u64, thread_id: &str, cursor: &Value) -> Value {
    json!({ "id": id, "method": "thread/items/list", "params": {
        "threadId": thread_id, "limit": ITEMS_AT_ONCE, "sortDirection": "desc", "cursor": cursor,
    } })
}

/// What the item `listed` of a conversation says, with when it was.
#[must_use]
pub fn listed_events(listed: &Value) -> Vec<(String, Event)> {
    let item = &listed["item"];
    let events = if item["type"] == "userMessage" {
        let parts = item["content"].as_array().into_iter().flatten();
        let text: String = parts.filter_map(|part| part["text"].as_str()).collect();
        said::of_person(&text)
    } else {
        let mut events = item_events(item, false);
        events.extend(item_events(item, true));
        events
    };
    let at = ["startedAtMs", "completedAtMs"]
        .iter()
        .find_map(|key| listed[key].as_i64().or_else(|| item[key].as_i64()))
        .and_then(|at| clock::utc_moment_at(at / 1000))
        .unwrap_or_default();
    events
        .into_iter()
        .map(|event| (at.clone(), event))
        .collect()
}

/// Whether a refused resume means Codex no longer has the conversation.
#[must_use]
pub fn conversation_gone(error: &str) -> bool {
    error.starts_with("no rollout found")
}

/// The HTTP status a service answers with when the sign-in or the key is missing or no longer good.
const UNAUTHORIZED: u64 = 401;

/// Whether what Codex says about a failed turn means it has to be signed in: the word for it, or
/// the status under whichever connection failure it names.
fn refused_sign_in(info: &Value) -> bool {
    info.as_str() == Some("unauthorized")
        || info.as_object().is_some_and(|kinds| {
            kinds.values().any(|kind| {
                kind.get("httpStatusCode").and_then(Value::as_u64) == Some(UNAUTHORIZED)
            })
        })
}

fn notification(method: &str, params: &Value, server: &str) -> Line {
    let mut line = Line::default();
    match method {
        "thread/started" => {
            line.host_session_id = params
                .pointer("/thread/id")
                .and_then(Value::as_str)
                .map(str::to_owned);
        }
        "turn/started" => {
            line.turn_id = params
                .pointer("/turn/id")
                .and_then(Value::as_str)
                .map(str::to_owned);
            line.events.push(Event::State(State::Working));
        }
        "thread/tokenUsage/updated" => line.events.extend(context_of(params)),
        "turn/completed" => {
            let status = status_of(params.pointer("/turn/status"));
            let message = params
                .pointer("/turn/error/message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if params
                .pointer("/turn/error/codexErrorInfo")
                .is_some_and(refused_sign_in)
            {
                line.events.push(Event::SignInNeeded);
            }
            line.events.push(Event::TurnEnd {
                is_error: !status.is_empty() && status != "completed",
                text: message,
            });
            line.events.push(Event::State(State::Idle));
        }
        "item/agentMessage/delta" => {
            if let Some(d) = params
                .get("delta")
                .and_then(Value::as_str)
                .filter(|d| !d.is_empty())
            {
                line.events.push(Event::TextDelta(d.to_owned()));
            }
        }
        "item/started" | "item/completed" => {
            if let Some(item) = params.get("item").filter(|i| i.is_object()) {
                line.events = item_events(item, method == "item/completed");
            }
        }
        "mcpServer/startupStatus/updated" => {
            // Only the session's own tool server failing to start is the person's concern.
            if params.get("name").and_then(Value::as_str) == Some(server)
                && params.get("status").and_then(Value::as_str) == Some("failed")
            {
                line.events.push(Event::Error(
                    params
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("the session's tools could not start")
                        .to_owned(),
                ));
            }
        }
        // Within a turn, Codex is either still trying or about to end the turn with these words.
        "error" if params.get("turnId").is_some_and(Value::is_string) => {}
        "error" => line.events.push(Event::Error(
            params
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("Codex reported an error")
                .to_owned(),
        )),
        _ => {}
    }
    line
}

fn request(id: Value, method: &str, params: &Value, server: &str) -> Line {
    let ask = match method {
        "item/commandExecution/requestApproval" => command_ask(id, params, false),
        "item/fileChange/requestApproval" => file_ask(id, params, false),
        "item/permissions/requestApproval" => permission_ask(id, params),
        "item/tool/requestUserInput" => question_ask(id, params),
        "execCommandApproval" => command_ask(id, params, true),
        "applyPatchApproval" => file_ask(id, params, true),
        "mcpServer/elicitation/request" => elicitation_ask(id, params, server),
        _ => {
            return Line {
                unsupported: Some(id),
                ..Line::default()
            }
        }
    };
    Line {
        ask: Some(ask),
        ..Line::default()
    }
}

/// What one line of `codex app-server` means; `server` is the session's own MCP server's name. A
/// line that is not JSON is an error event, never dropped.
#[must_use]
pub fn parse_line(line: &str, server: &str) -> Line {
    if line.trim().is_empty() {
        return Line::default();
    }
    let Ok(data) = serde_json::from_str::<Value>(line) else {
        return Line {
            events: vec![Event::Error(format!(
                "the agent printed a line that is not JSON: {}",
                line.chars().take(200).collect::<String>()
            ))],
            ..Line::default()
        };
    };
    if !data.is_object() {
        return Line::default();
    }
    let id = data
        .get("id")
        .filter(|i| i.is_number() || i.is_string())
        .cloned();
    let empty = json!({});
    let params = data
        .get("params")
        .filter(|p| p.is_object())
        .unwrap_or(&empty);
    match (data.get("method").and_then(Value::as_str), id) {
        (Some(method), Some(id)) => request(id, method, params, server),
        (Some(method), None) => notification(method, params, server),
        (None, Some(id)) if data.get("result").is_some() || data.get("error").is_some() => {
            let number = id
                .as_u64()
                .or_else(|| id.as_str().and_then(|s| s.parse().ok()));
            let Some(number) = number else {
                return Line::default();
            };
            let outcome = if data.get("error").is_some() && data.get("result").is_none() {
                Err(data
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("Codex rejected the request")
                    .to_owned())
            } else {
                Ok(Replied::of(data.get("result")))
            };
            Line {
                response: Some((number, outcome)),
                ..Line::default()
            }
        }
        _ => Line::default(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::{parse_line, thread, Thread};
    use nightshift_domain::chat::{questions_in, Answer, ContextReport, Event};

    #[test]
    fn a_question_is_answered_by_a_choice_or_in_the_persons_own_words_where_it_takes_them() {
        let asked = parse_line(
            &json!({ "id": 5, "method": "item/tool/requestUserInput", "params": { "questions": [
                { "id": "way", "question": "Which way?", "isOther": true, "options": [{ "label": "Left" }, { "label": "Right" }] },
                { "id": "size", "question": "Which size?", "isOther": false, "options": [{ "label": "Small" }] },
                { "id": "name", "question": "Which name?", "options": null },
            ] } })
            .to_string(),
            "nightshift",
        )
        .ask
        .unwrap();
        let other: Vec<bool> = questions_in(&asked.input)
            .unwrap()
            .iter()
            .map(|q| q.other)
            .collect();
        assert_eq!(other, [true, false, true]);
        let answers = |answers: Value| {
            let answer = Answer::Allow(Some(json!({ "answers": answers })));
            asked.reply_for(&answer)["result"]["answers"].clone()
        };
        assert_eq!(
            answers(json!({ "Which way?": "Right", "Which size?": "Small" })),
            json!({ "way": { "answers": ["Right"] }, "size": { "answers": ["Small"] } })
        );
        assert_eq!(
            answers(json!({ "Which way?": "Straight on", "Which name?": "Ada" })),
            json!({
                "way": { "answers": ["None of the above", "user_note: Straight on"] },
                "name": { "answers": ["user_note: Ada"] },
            })
        );
    }

    #[test]
    fn a_token_usage_notice_says_the_room_the_conversation_takes() {
        let line = parse_line(
            &json!({ "method": "thread/tokenUsage/updated", "params": { "threadId": "t1", "turnId": "u1", "tokenUsage": {
                "total": { "totalTokens": 180_000, "inputTokens": 170_000, "cachedInputTokens": 120_000, "cacheWriteInputTokens": 0, "outputTokens": 10_000, "reasoningOutputTokens": 4_000 },
                "last": { "totalTokens": 50_000, "inputTokens": 48_500, "cachedInputTokens": 40_000, "cacheWriteInputTokens": 0, "outputTokens": 1_500, "reasoningOutputTokens": 600 },
                "modelContextWindow": 400_000,
            } } })
            .to_string(),
            "nightshift",
        );
        assert_eq!(
            line.events,
            [Event::Context {
                report: ContextReport {
                    used: Some(50_000),
                    window: Some(400_000),
                    model: None,
                    parts: vec![
                        ("cache", 40_000),
                        ("last-turn", 1_500),
                        ("session-total", 180_000)
                    ],
                },
                settled: false,
            }]
        );
        // A notice with no window leaves it unknown.
        let bare = parse_line(
            &json!({ "method": "thread/tokenUsage/updated", "params": { "tokenUsage": { "last": { "totalTokens": 9 }, "modelContextWindow": null } } }).to_string(),
            "nightshift",
        );
        let Event::Context { report, .. } = &bare.events[0] else {
            panic!("the notice reports the room in use");
        };
        assert_eq!((report.used, report.window), (Some(9), None));
    }

    #[test]
    fn the_compact_request_names_the_conversation() {
        assert_eq!(
            super::compact(7, "t1"),
            json!({ "id": 7, "method": "thread/compact/start", "params": { "threadId": "t1" } })
        );
    }

    #[test]
    fn a_started_turn_is_named_so_it_can_be_interrupted() {
        let started = parse_line(
            r#"{"method":"turn/started","params":{"threadId":"thread-1","turn":{"id":"turn-7"}}}"#,
            "nightshift",
        );
        assert_eq!(started.turn_id.as_deref(), Some("turn-7"));
        let request = super::interrupt(9, "thread-1", "turn-7");
        assert_eq!(request["method"], "turn/interrupt");
        assert_eq!(
            request["params"],
            json!({ "threadId": "thread-1", "turnId": "turn-7" })
        );
    }

    #[test]
    fn reasoning_and_a_compaction_are_events_of_their_own() {
        use nightshift_domain::chat::Event;
        let reasoning = json!({ "id": "r1", "type": "reasoning", "summary": ["Look at the export."], "content": [] });
        assert_eq!(
            super::item_events(&reasoning, true),
            [Event::Thinking("Look at the export.".into())]
        );
        let full = json!({ "id": "r2", "type": "reasoning", "summary": ["short"], "content": [{ "text": "The long form." }, "And more."] });
        assert_eq!(
            super::item_events(&full, true),
            [Event::Thinking("The long form.\n\nAnd more.".into())]
        );
        assert_eq!(
            super::item_events(&reasoning, false),
            [],
            "nothing until it is whole"
        );
        let compacted = json!({ "id": "c1", "type": "contextCompaction" });
        assert_eq!(
            super::item_events(&compacted, true),
            [Event::Compaction {
                summary: String::new()
            }]
        );
    }

    #[test]
    fn a_turn_carries_the_effort_chosen_for_the_conversation_and_none_when_none_was() {
        let with = super::turn(
            4,
            "thread-1",
            &nightshift_domain::attachment::Outgoing::text("hello"),
            Some("high"),
            None,
        );
        assert_eq!(with["params"]["effort"], "high");
        assert_eq!(with["params"]["threadId"], "thread-1");
        let without = super::turn(
            5,
            "thread-1",
            &nightshift_domain::attachment::Outgoing::text("hello"),
            None,
            None,
        );
        assert!(without["params"].get("effort").is_none());
    }

    #[test]
    fn a_thread_no_one_answers_never_asks_and_works_at_its_access() {
        use nightshift_domain::scheduled::Access;
        let at = |unattended| {
            thread(
                1,
                &Thread {
                    cwd: "/work",
                    model: None,
                    resume: None,
                    fork_through: None,
                    mcp_url: "http://127.0.0.1:1/mcp",
                    server: "nightshift",
                    instructions: "",
                    unattended,
                },
            )["params"]
                .clone()
        };
        let project = at(Some(Access::Project));
        assert_eq!(project["approvalPolicy"], "never");
        assert_eq!(project["sandbox"], "workspace-write");
        let git = std::path::Path::new("/work")
            .join(".git")
            .display()
            .to_string();
        assert_eq!(
            project["config"]["sandbox_workspace_write"]["writable_roots"],
            json!([git])
        );
        let full = at(Some(Access::Full));
        assert_eq!(full["approvalPolicy"], "never");
        assert_eq!(full["sandbox"], "danger-full-access");
        let reviewer = at(Some(Access::Reviewer));
        assert_eq!(reviewer["approvalPolicy"], "never");
        assert_eq!(reviewer["sandbox"], "read-only");
        assert_eq!(reviewer["config"]["web_search"], "disabled");
        assert_eq!(reviewer["config"]["features"]["shell_tool"], false);
        assert!(reviewer["config"]["mcp_servers"].is_null());
        let asked = at(None);
        assert_eq!(asked["approvalPolicy"], "untrusted");
        assert!(asked["config"]["sandbox_workspace_write"].is_null());
    }

    #[test]
    fn a_fork_names_the_thread_and_the_last_turn_it_keeps() {
        let forked = thread(
            3,
            &Thread {
                cwd: "/work",
                model: None,
                resume: Some("thread-9"),
                fork_through: Some("turn-2"),
                mcp_url: "http://127.0.0.1:1/mcp",
                server: "nightshift",
                instructions: "",
                unattended: None,
            },
        );
        assert_eq!(forked["method"], "thread/fork");
        assert_eq!(forked["params"]["threadId"], "thread-9");
        assert_eq!(forked["params"]["lastTurnId"], "turn-2");
        assert_eq!(forked["params"]["excludeTurns"], true);
    }

    #[test]
    fn a_resume_names_the_thread_and_a_new_one_names_the_model() {
        let base = Thread {
            cwd: "/w",
            model: Some("gpt-test"),
            resume: None,
            fork_through: None,
            mcp_url: "http://x",
            server: "nightshift",
            instructions: "Be helpful.",
            unattended: None,
        };
        let started = thread(2, &base);
        assert_eq!(started["method"], "thread/start");
        assert_eq!(
            started["params"]["config"]["mcp_servers"]["nightshift"]["bearer_token_env_var"],
            super::TOKEN_ENV
        );
        let resumed = thread(
            2,
            &Thread {
                resume: Some("thread-9"),
                fork_through: None,
                model: None,
                ..base
            },
        );
        assert_eq!(
            (
                resumed["method"].as_str(),
                resumed["params"]["threadId"].as_str()
            ),
            (Some("thread/resume"), Some("thread-9"))
        );
        assert!(resumed["params"].get("model").is_none());
    }

    #[test]
    fn a_turn_refused_for_the_sign_in_says_so_before_it_ends() {
        let ended = |info: Value| {
            let line = json!({ "method": "turn/completed", "params": { "threadId": "t1", "turn": { "id": "u1", "status": "failed", "error": { "message": "refused", "codexErrorInfo": info } } } });
            parse_line(&line.to_string(), "nightshift").events
        };
        assert_eq!(ended(json!("unauthorized"))[0], Event::SignInNeeded);
        assert_eq!(
            ended(json!({ "httpConnectionFailed": { "httpStatusCode": 401 } }))[0],
            Event::SignInNeeded
        );
        for other in [
            json!("serverOverloaded"),
            json!({ "httpConnectionFailed": { "httpStatusCode": 503 } }),
        ] {
            assert!(!ended(other).contains(&Event::SignInNeeded));
        }
    }

    #[test]
    fn an_error_of_a_turn_is_told_once_by_the_turns_end_and_any_other_where_it_comes() {
        let told = |turn: Value, retries: bool| {
            let line = json!({ "method": "error", "params": { "error": { "message": "Reconnecting... 2/5" }, "willRetry": retries, "turnId": turn } });
            parse_line(&line.to_string(), "nightshift").events
        };
        assert_eq!(told(json!("u1"), true), Vec::new());
        assert_eq!(told(json!("u1"), false), Vec::new());
        assert_eq!(
            told(Value::Null, false),
            [Event::Error("Reconnecting... 2/5".into())]
        );
    }

    #[test]
    fn a_command_approval_asks_the_person_and_answers_with_an_offered_decision() {
        let line = json!({ "id": 4, "method": "item/commandExecution/requestApproval", "params": { "command": "printf ping > ping.txt", "cwd": "/work/project" } }).to_string();
        let ask = parse_line(&line, "nightshift").ask.unwrap();
        assert_eq!(
            (ask.tool.as_str(), &ask.input),
            (
                "command",
                &json!({ "command": "printf ping > ping.txt", "cwd": "/work/project" })
            )
        );
        assert_eq!(
            ask.reply_for(&Answer::Allow(None)),
            json!({ "id": 4, "result": { "decision": "accept" } })
        );
        assert_eq!(
            ask.reply_for(&Answer::Deny("no".into())),
            json!({ "id": 4, "result": { "decision": "decline" } })
        );
    }
}
