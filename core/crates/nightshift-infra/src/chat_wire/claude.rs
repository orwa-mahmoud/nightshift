//! Claude Code over `claude -p` with stream-json both ways: the command line for a session, and
//! what each line it prints means for the screen.

use serde_json::{json, Value};

use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::{ContextReport, Event, State};

/// The variable Claude Code reads for how long an MCP tool call may sit idle.
pub const TOOL_IDLE_ENV: &str = "CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT";

/// The kind of a line that says what is left of the subscription.
pub const RATE_LIMIT_EVENT: &str = "\"rate_limit_event\"";
/// The kind of a line that holds a piece of a reply as it streams.
pub const PIECE: &str = "\"type\":\"stream_event\"";

/// Whether the line itself says what is left, rather than quoting such a line.
#[must_use]
pub fn is_rate_limit(line: &str) -> bool {
    serde_json::from_str::<Value>(line).is_ok_and(|v| v["type"] == "rate_limit_event")
}

/// The app's own tools, as a session's MCP configuration names them.
pub struct Tools<'a> {
    pub server: &'a str,
    pub url: &'a str,
    pub token: &'a str,
    pub wait_ms: u64,
}

impl Tools<'_> {
    /// The configuration file that gives a session these tools. It holds the token.
    #[must_use]
    pub fn config(&self) -> String {
        json!({ "mcpServers": { self.server: {
            "type": "http", "url": self.url, "headers": { "Authorization": format!("Bearer {}", self.token) }, "timeout": self.wait_ms,
        } } })
        .to_string()
    }
}

/// What a session's command line needs.
pub struct Launch<'a> {
    pub server: &'a str,
    pub permission_tool: &'a str,
    /// The file [`Tools::config`] is written in: the process list shows every argument.
    pub mcp_config_file: &'a str,
    /// The file the session's instructions are written in. Windows starts an npm-installed
    /// `claude.cmd` through its command shell, which takes no line break in an argument.
    pub instructions_file: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub resume: Option<&'a str>,
    /// Whether the session starts in the CLI's own plan mode.
    pub plan_mode: bool,
    /// Folders beside the working one the agent reads, such as the one the conversation's
    /// attachments are kept in.
    pub add_dirs: &'a [String],
}

/// The command line: streaming JSON both ways, permissions asked through the app's tool, the
/// app's own tools allowed, since the catalog holds every write for the person itself.
#[must_use]
pub fn arguments(l: &Launch) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--mcp-config",
    ]
    .map(str::to_owned)
    .to_vec();
    args.push(l.mcp_config_file.to_owned());
    args.extend([
        "--permission-prompt-tool".to_owned(),
        format!("mcp__{}__{}", l.server, l.permission_tool),
        "--allowedTools".to_owned(),
        format!("mcp__{}__*", l.server),
        "--append-system-prompt-file".to_owned(),
        l.instructions_file.to_owned(),
    ]);
    if let Some(m) = l.model {
        args.extend(["--model".to_owned(), m.to_owned()]);
    }
    if let Some(e) = l.effort {
        args.extend(["--effort".to_owned(), e.to_owned()]);
    }
    if let Some(r) = l.resume {
        args.extend(["--resume".to_owned(), r.to_owned()]);
    }
    if l.plan_mode {
        args.extend(["--permission-mode".to_owned(), PLAN_MODE.to_owned()]);
    }
    for dir in l.add_dirs {
        args.extend(["--add-dir".to_owned(), dir.clone()]);
    }
    args
}

/// A message for the stream-json input: its words, and each image it carries inside it as a
/// base64 image block, as the Agent SDK's streaming input takes one.
#[must_use]
pub fn user_message(message: &Outgoing) -> String {
    let words = message.words();
    let images: Vec<Value> = message
        .images()
        .filter_map(|g| {
            let data = g.data.as_deref()?;
            Some(json!({ "type": "image", "source": {
                "type": "base64", "media_type": g.attachment.media_type, "data": data,
            } }))
        })
        .collect();
    let content = if images.is_empty() {
        json!(words)
    } else {
        let mut blocks = vec![json!({ "type": "text", "text": words })];
        blocks.extend(images);
        Value::Array(blocks)
    };
    format!(
        "{}\n",
        json!({ "type": "user", "message": { "role": "user", "content": content } })
    )
}

/// The stream-json request that ends the running turn. What the agent wrote so far stays in its
/// own conversation, marked as interrupted.
#[must_use]
pub fn interrupt() -> Value {
    json!({ "type": "control_request", "request_id": "nightshift-stop", "request": { "subtype": "interrupt" } })
}

/// The permission mode in which the CLI reads and plans, and changes nothing.
const PLAN_MODE: &str = "plan";
/// The permission mode in which the CLI asks before anything its settings do not already allow.
const DEFAULT_MODE: &str = "default";

/// The stream-json request that puts the session in the CLI's plan mode, or back in the mode that
/// asks. It takes effect at once, in the middle of a turn too.
#[must_use]
pub fn set_plan_mode(on: bool) -> Value {
    let mode = if on { PLAN_MODE } else { DEFAULT_MODE };
    json!({ "type": "control_request", "request_id": "nightshift-mode", "request": { "subtype": "set_permission_mode", "mode": mode } })
}

/// Whether the session is in the CLI's plan mode, when a line says which mode it is in: the one
/// that opens a turn, and the one that follows a change, such as an accepted plan.
#[must_use]
pub fn plan_mode(line: &str) -> Option<bool> {
    const FIELD: &str = "permissionMode";
    if !line.contains(FIELD) {
        return None;
    }
    let data: Value = serde_json::from_str(line).ok()?;
    if data["type"] != "system" || from_subagent(&data) {
        return None;
    }
    data[FIELD].as_str().map(|mode| mode == PLAN_MODE)
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect(),
        _ => String::new(),
    }
}

fn content_of(data: &Value) -> Vec<Value> {
    data.pointer("/message/content")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// A subagent's line names the tool call that started it; the screen shows only the main thread.
fn from_subagent(data: &Value) -> bool {
    data.get("parent_tool_use_id").is_some_and(|p| !p.is_null())
}

/// Whether a line says the CLI no longer has the conversation it was asked to resume.
#[must_use]
pub fn conversation_gone(line: &str) -> bool {
    const GONE: &str = "No conversation found with session ID";
    line.contains(GONE)
        && serde_json::from_str::<Value>(line).is_ok_and(|data| {
            data.get("type").and_then(Value::as_str) == Some("result")
                && data
                    .get("errors")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .any(|e| e.starts_with(GONE))
        })
}

/// A message the CLI writes in the assistant's place when the API refused the turn, such as an
/// expired sign-in: the turn's result carries the same failure, so it is no reply of the agent's.
fn api_error(data: &Value) -> bool {
    data.get("is_api_error_message").and_then(Value::as_bool) == Some(true)
}

/// What the CLI's stand-in for a refused turn means: that the sign-in is missing or no longer good,
/// or nothing the turn's result does not say.
fn refusal_events(data: &Value) -> Vec<Event> {
    if data.get("error").and_then(Value::as_str) == Some("authentication_failed") {
        vec![Event::SignInNeeded]
    } else {
        Vec::new()
    }
}

/// A piece of the reply or of the thinking, as it streams.
fn stream_events(data: &Value) -> Vec<Event> {
    let event = data.get("event");
    let delta = event.and_then(|e| e.get("delta"));
    let is_delta =
        event.and_then(|e| e.get("type")).and_then(Value::as_str) == Some("content_block_delta");
    let piece = |kind: &str, field: &str| {
        delta
            .filter(|d| is_delta && d.get("type").and_then(Value::as_str) == Some(kind))
            .and_then(|d| d.get(field))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    piece("text_delta", "text")
        .map(Event::TextDelta)
        .or_else(|| piece("thinking_delta", "thinking").map(Event::ThinkingDelta))
        .into_iter()
        .collect()
}

/// The agent's whole message: its thinking, then its text, then the tools it calls.
fn assistant_events(data: &Value) -> Vec<Event> {
    let content = content_of(data);
    let mut out = Vec::new();
    // Thinking comes before what it led to, as plain text.
    for item in &content {
        if item.get("type").and_then(Value::as_str) == Some("thinking") {
            if let Some(thought) = item
                .get("thinking")
                .and_then(Value::as_str)
                .filter(|t| !t.trim().is_empty())
            {
                out.push(Event::Thinking(thought.to_owned()));
            }
        }
    }
    let text = text_of(&Value::Array(content.clone()));
    if !text.is_empty() {
        out.push(Event::Message {
            assistant: true,
            text,
        });
    }
    for item in &content {
        if item.get("type").and_then(Value::as_str) == Some("tool_use") {
            if let (Some(id), Some(name)) = (
                item.get("id").and_then(Value::as_str),
                item.get("name").and_then(Value::as_str),
            ) {
                out.push(Event::ToolCall {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    input: item.get("input").cloned().unwrap_or(Value::Null),
                });
            }
        }
    }
    out
}

fn count(v: Option<&Value>) -> Option<u64> {
    v.and_then(Value::as_u64)
}

/// What a turn's result says about the room the conversation takes. The window holds what the
/// last request to the model sent and got back, which the result lists as its last iteration;
/// without that list the figure stays unknown, since the turn's totals count every request.
fn context_of(result: &Value) -> Option<Event> {
    let usage = result.get("usage");
    let last = usage
        .and_then(|u| u.get("iterations"))
        .and_then(Value::as_array)
        .and_then(|all| all.last());
    let sum = |of: &Value, keys: &[&str]| -> Option<u64> {
        let found: Vec<u64> = keys.iter().filter_map(|k| count(of.get(*k))).collect();
        (!found.is_empty()).then(|| found.iter().sum())
    };
    let used = last.and_then(|l| {
        sum(
            l,
            &[
                "input_tokens",
                "cache_read_input_tokens",
                "cache_creation_input_tokens",
                "output_tokens",
            ],
        )
    });
    let models = result.get("modelUsage").and_then(Value::as_object);
    // The model that did the most of the session is the one the window is read for.
    let main = models.and_then(|all| {
        all.iter().max_by_key(|(_, m)| {
            count(m.get("inputTokens")).unwrap_or(0)
                + count(m.get("cacheReadInputTokens")).unwrap_or(0)
                + count(m.get("cacheCreationInputTokens")).unwrap_or(0)
                + count(m.get("outputTokens")).unwrap_or(0)
        })
    });
    let mut parts: Vec<(&'static str, u64)> = Vec::new();
    if let Some(cached) = last.and_then(|l| count(l.get("cache_read_input_tokens"))) {
        parts.push(("cache", cached));
    }
    if let Some(turn) = usage.and_then(|u| count(u.get("output_tokens"))) {
        parts.push(("last-turn", turn));
    }
    let total = models.and_then(|all| {
        let each: Vec<u64> = all
            .values()
            .filter_map(|m| {
                sum(
                    m,
                    &[
                        "inputTokens",
                        "cacheReadInputTokens",
                        "cacheCreationInputTokens",
                        "outputTokens",
                    ],
                )
            })
            .collect();
        (!each.is_empty()).then(|| each.iter().sum::<u64>())
    });
    if let Some(total) = total {
        parts.push(("session-total", total));
    }
    let report = ContextReport {
        used,
        window: main
            .and_then(|(_, m)| count(m.get("contextWindow")))
            .filter(|w| *w > 0),
        model: main.map(|(name, _)| name.clone()),
        parts,
    };
    (report != ContextReport::default()).then_some(Event::Context {
        report,
        settled: true,
    })
}

/// What one line means: the host's session id when it names one, and the events it gives. A line
/// that is not JSON is an error event, never dropped.
#[must_use]
pub fn parse_line(line: &str) -> (Option<String>, Vec<Event>) {
    if line.trim().is_empty() {
        return (None, Vec::new());
    }
    let Ok(data) = serde_json::from_str::<Value>(line) else {
        return (
            None,
            vec![Event::Error(format!(
                "the agent printed a line that is not JSON: {}",
                line.chars().take(200).collect::<String>()
            ))],
        );
    };
    if !data.is_object() {
        return (None, Vec::new());
    }
    let events = match data.get("type").and_then(Value::as_str) {
        Some("system") if data.get("subtype").and_then(Value::as_str) == Some("init") => {
            vec![Event::State(State::Working)]
        }
        // The host cut the conversation down; the summary it carries on from follows.
        Some("system")
            if data.get("subtype").and_then(Value::as_str) == Some("compact_boundary") =>
        {
            vec![Event::Compaction {
                summary: String::new(),
            }]
        }
        Some("stream_event") if !from_subagent(&data) => stream_events(&data),
        Some("assistant") if !from_subagent(&data) && api_error(&data) => refusal_events(&data),
        Some("assistant") if !from_subagent(&data) => assistant_events(&data),
        // The summary the host carries on from after a compaction.
        Some("user")
            if !from_subagent(&data)
                && data.get("isCompactSummary").and_then(Value::as_bool) == Some(true) =>
        {
            vec![Event::Compaction {
                summary: text_of(&Value::Array(content_of(&data))),
            }]
        }
        Some("user") if !from_subagent(&data) => content_of(&data)
            .iter()
            .filter(|i| i.get("type").and_then(Value::as_str) == Some("tool_result"))
            .filter_map(|i| {
                Some(Event::ToolResult {
                    id: i.get("tool_use_id")?.as_str()?.to_owned(),
                    is_error: i.get("is_error").and_then(Value::as_bool) == Some(true),
                    text: text_of(i.get("content").unwrap_or(&Value::Null)),
                })
            })
            .collect(),
        Some("result") => context_of(&data)
            .into_iter()
            .chain([
                Event::TurnEnd {
                    is_error: data.get("is_error").and_then(Value::as_bool) == Some(true)
                        || data.get("subtype").and_then(Value::as_str) != Some("success"),
                    text: data
                        .get("result")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                },
                Event::State(State::Idle),
            ])
            .collect(),
        _ => Vec::new(),
    };
    (
        data.get("session_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
        events,
    )
}

#[cfg(test)]
mod tests {
    use super::parse_line;
    use nightshift_domain::chat::{ContextReport, Event, State};

    #[test]
    fn a_turns_result_says_the_room_the_conversation_takes() {
        // The turn made two requests; the window holds what the last one sent and got back.
        let result = serde_json::json!({
            "type": "result", "subtype": "success", "result": "done", "session_id": "s1",
            "usage": {
                "input_tokens": 30, "cache_read_input_tokens": 90_000, "cache_creation_input_tokens": 500, "output_tokens": 1_200,
                "iterations": [
                    { "input_tokens": 20, "cache_read_input_tokens": 40_000, "cache_creation_input_tokens": 300, "output_tokens": 700 },
                    { "input_tokens": 10, "cache_read_input_tokens": 49_000, "cache_creation_input_tokens": 490, "output_tokens": 500 },
                ],
            },
            "modelUsage": {
                "claude-haiku-5-5": { "inputTokens": 5, "outputTokens": 5, "cacheReadInputTokens": 0, "cacheCreationInputTokens": 0, "contextWindow": 200_000 },
                "claude-sonnet-5-5": { "inputTokens": 30, "outputTokens": 1_200, "cacheReadInputTokens": 90_000, "cacheCreationInputTokens": 500, "contextWindow": 1_000_000 },
            },
        })
        .to_string();
        let (_, events) = parse_line(&result);
        assert_eq!(
            events[0],
            Event::Context {
                report: ContextReport {
                    used: Some(50_000),
                    window: Some(1_000_000),
                    model: Some("claude-sonnet-5-5".into()),
                    parts: vec![
                        ("cache", 49_000),
                        ("last-turn", 1_200),
                        ("session-total", 91_740)
                    ],
                },
                settled: true,
            }
        );
        assert!(matches!(
            events[1],
            Event::TurnEnd {
                is_error: false,
                ..
            }
        ));
        assert_eq!(events[2], Event::State(State::Idle));
    }

    #[test]
    fn a_result_that_lists_no_request_leaves_the_room_in_use_unknown() {
        let result = serde_json::json!({
            "type": "result", "subtype": "success", "result": "done",
            "usage": { "input_tokens": 30, "cache_read_input_tokens": 90_000, "output_tokens": 1_200 },
            "modelUsage": { "claude-sonnet-5-5": { "inputTokens": 30, "outputTokens": 1_200, "contextWindow": 1_000_000 } },
        })
        .to_string();
        let (_, events) = parse_line(&result);
        let Event::Context { report, .. } = &events[0] else {
            panic!("the result reports its window: {events:?}");
        };
        // The turn's totals count every request, so they are never taken for the room in use.
        assert_eq!((report.used, report.window), (None, Some(1_000_000)));
        // A result with nothing about usage gives no report at all.
        let bare = serde_json::json!({ "type": "result", "subtype": "success", "result": "done" })
            .to_string();
        assert!(matches!(parse_line(&bare).1[0], Event::TurnEnd { .. }));
    }

    #[test]
    fn the_command_line_asks_through_the_apps_tool_and_names_the_resume_and_model() {
        let args = super::arguments(&super::Launch {
            server: "nightshift",
            permission_tool: "permission",
            mcp_config_file: "/app/chat/s/tools.json",
            instructions_file: "/app/chat/s/instructions.md",
            model: Some("sonnet"),
            effort: Some("high"),
            resume: Some("host-123"),
            plan_mode: false,
            add_dirs: &[],
        });
        assert!(args.iter().all(|a| a != "--permission-mode"));
        let after = |flag: &str| args[args.iter().position(|a| a == flag).unwrap() + 1].clone();
        assert_eq!(
            after("--permission-prompt-tool"),
            "mcp__nightshift__permission"
        );
        assert_eq!(after("--allowedTools"), "mcp__nightshift__*");
        assert_eq!(
            after("--append-system-prompt-file"),
            "/app/chat/s/instructions.md"
        );
        assert!(
            args.iter().all(|a| !a.contains(['\n', '\r'])),
            "no argument breaks a line: {args:?}"
        );
        assert_eq!(after("--effort"), "high");
        assert_eq!(
            (after("--resume"), after("--model")),
            ("host-123".to_owned(), "sonnet".to_owned())
        );
        assert_eq!(after("--mcp-config"), "/app/chat/s/tools.json");
        let tools = super::Tools {
            server: "nightshift",
            url: "http://127.0.0.1:1/api/mcp/sessions/s",
            token: "secret",
            wait_ms: 86_400_000,
        };
        let config: serde_json::Value = serde_json::from_str(&tools.config()).unwrap();
        assert_eq!(
            config["mcpServers"]["nightshift"]["headers"]["Authorization"],
            "Bearer secret"
        );
        assert_eq!(config["mcpServers"]["nightshift"]["timeout"], 86_400_000);
    }

    #[test]
    fn the_plan_mode_is_a_flag_at_the_start_and_a_request_while_it_runs() {
        let args = super::arguments(&super::Launch {
            server: "nightshift",
            permission_tool: "permission",
            mcp_config_file: "/t.json",
            instructions_file: "/i.md",
            model: None,
            effort: None,
            resume: None,
            plan_mode: true,
            add_dirs: &["/skills/ask".to_owned()],
        });
        let flag = args.iter().position(|a| a == "--permission-mode").unwrap();
        assert_eq!(args[flag + 1], "plan");
        for (on, mode) in [(true, "plan"), (false, "default")] {
            let asked = super::set_plan_mode(on);
            assert_eq!(asked["type"], "control_request");
            assert_eq!(asked["request"]["subtype"], "set_permission_mode");
            assert_eq!(asked["request"]["mode"], mode);
        }
    }

    #[test]
    fn a_line_says_which_mode_the_session_is_in_only_when_the_cli_itself_says_it() {
        // The lines Claude Code 2.1.358 prints as a turn begins and once a plan is accepted.
        let begun = r#"{"type":"system","subtype":"init","permissionMode":"plan"}"#;
        let accepted =
            r#"{"type":"system","subtype":"status","status":null,"permissionMode":"default"}"#;
        assert_eq!(super::plan_mode(begun), Some(true));
        assert_eq!(super::plan_mode(accepted), Some(false));
        let quoted = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"\"permissionMode\": \"plan\""}]}}"#;
        assert_eq!(super::plan_mode(quoted), None);
        assert_eq!(
            super::plan_mode(r#"{"type":"system","subtype":"status"}"#),
            None
        );
    }

    #[test]
    fn the_recorded_hello_reads_into_the_screens_events() {
        let recording = include_str!("../../../../../app/fixtures/chat/claude-hello.jsonl");
        let mut ids = Vec::new();
        let mut events = Vec::new();
        for line in recording.lines() {
            let (id, mut found) = parse_line(line);
            ids.extend(id);
            events.append(&mut found);
        }
        assert!(ids
            .iter()
            .all(|i| i == "1cc9c441-c944-48c0-97a3-3017ac592354"));
        let hello = "hello from the recording".to_owned();
        assert_eq!(
            events,
            vec![
                Event::State(State::Working),
                Event::TextDelta(hello.clone()),
                Event::Message {
                    assistant: true,
                    text: hello.clone()
                },
                // The recording's own figures: one request, written to the cache, on a model
                // whose window the host names.
                Event::Context {
                    report: ContextReport {
                        used: Some(49_602),
                        window: Some(1_000_000),
                        model: Some("claude-sonnet-5-5".into()),
                        parts: vec![("cache", 0), ("last-turn", 8), ("session-total", 49_602)],
                    },
                    settled: true,
                },
                Event::TurnEnd {
                    is_error: false,
                    text: hello
                },
                Event::State(State::Idle),
            ]
        );
        assert!(matches!(parse_line("not json").1[0], Event::Error(_)));
    }

    #[test]
    fn thinking_and_a_compaction_are_events_of_their_own() {
        let piece = r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Which file"}}}"#;
        assert_eq!(
            parse_line(piece).1,
            [Event::ThinkingDelta("Which file".into())]
        );
        let whole = r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"Which file holds it?"},{"type":"text","text":"Found it."},{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"a.rs"}}]}}"#;
        let events = parse_line(whole).1;
        assert_eq!(events[0], Event::Thinking("Which file holds it?".into()));
        assert!(
            matches!(&events[1], Event::Message { assistant: true, text } if text == "Found it.")
        );
        assert!(matches!(&events[2], Event::ToolCall { name, .. } if name == "Read"));
        // The CLI's stand-in for a refused turn is no reply: the turn's result reports the failure.
        let refused = r#"{"type":"assistant","error":"authentication_failed","is_api_error_message":true,"message":{"model":"<synthetic>","content":[{"type":"text","text":"Failed to authenticate: OAuth session expired"}]}}"#;
        assert_eq!(parse_line(refused).1, [Event::SignInNeeded]);
        let busy = refused.replace("authentication_failed", "server_error");
        assert_eq!(parse_line(&busy).1, []);
        // A subagent's thinking stays with the subagent.
        let inner = r#"{"type":"assistant","parent_tool_use_id":"t9","message":{"content":[{"type":"thinking","thinking":"inner"}]}}"#;
        assert_eq!(parse_line(inner).1, []);
        let boundary = r#"{"type":"system","subtype":"compact_boundary","compact_metadata":{"trigger":"auto"}}"#;
        assert_eq!(
            parse_line(boundary).1,
            [Event::Compaction {
                summary: String::new()
            }]
        );
        let summary = r#"{"type":"user","isCompactSummary":true,"message":{"content":[{"type":"text","text":"So far: the export keeps its heading."}]}}"#;
        assert_eq!(
            parse_line(summary).1,
            [Event::Compaction {
                summary: "So far: the export keeps its heading.".into()
            }]
        );
    }
}
