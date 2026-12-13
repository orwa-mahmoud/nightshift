//! Claude Code over `claude -p` with stream-json both ways: the command line for a session, and
//! what each line it prints means for the screen.

use serde_json::{json, Value};

use nightshift_domain::chat::{Event, State};

/// The variable Claude Code reads for how long an MCP tool call may sit idle.
pub const TOOL_IDLE_ENV: &str = "CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT";

/// What a session's command line needs.
pub struct Launch<'a> {
    pub server: &'a str,
    pub mcp_url: &'a str,
    pub token: &'a str,
    pub permission_tool: &'a str,
    pub wait_ms: u64,
    pub instructions: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub resume: Option<&'a str>,
}

/// The command line: streaming JSON both ways, permissions asked through the app's tool, the
/// app's own tools allowed, since the catalog holds every write for the person itself.
#[must_use]
pub fn arguments(l: &Launch) -> Vec<String> {
    let config = json!({ "mcpServers": { l.server: {
        "type": "http", "url": l.mcp_url, "headers": { "Authorization": format!("Bearer {}", l.token) }, "timeout": l.wait_ms,
    } } });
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
    args.push(config.to_string());
    args.extend([
        "--permission-prompt-tool".to_owned(),
        format!("mcp__{}__{}", l.server, l.permission_tool),
        "--allowedTools".to_owned(),
        format!("mcp__{}__*", l.server),
        "--append-system-prompt".to_owned(),
        l.instructions.to_owned(),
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
    args
}

/// A message for the stream-json input.
#[must_use]
pub fn user_message(text: &str) -> String {
    format!(
        "{}\n",
        json!({ "type": "user", "message": { "role": "user", "content": text } })
    )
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
        Some("result") => vec![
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
        ],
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
    use nightshift_domain::chat::{Event, State};

    #[test]
    fn the_command_line_asks_through_the_apps_tool_and_names_the_resume_and_model() {
        let args = super::arguments(&super::Launch {
            server: "nightshift",
            mcp_url: "http://127.0.0.1:1/api/mcp/sessions/s",
            token: "secret",
            permission_tool: "permission",
            wait_ms: 86_400_000,
            instructions: "Be helpful.",
            model: Some("sonnet"),
            effort: Some("high"),
            resume: Some("host-123"),
        });
        let after = |flag: &str| args[args.iter().position(|a| a == flag).unwrap() + 1].clone();
        assert_eq!(
            after("--permission-prompt-tool"),
            "mcp__nightshift__permission"
        );
        assert_eq!(after("--allowedTools"), "mcp__nightshift__*");
        assert_eq!(after("--effort"), "high");
        assert_eq!(
            (after("--resume"), after("--model")),
            ("host-123".to_owned(), "sonnet".to_owned())
        );
        let config: serde_json::Value = serde_json::from_str(&after("--mcp-config")).unwrap();
        assert_eq!(
            config["mcpServers"]["nightshift"]["headers"]["Authorization"],
            "Bearer secret"
        );
        assert_eq!(config["mcpServers"]["nightshift"]["timeout"], 86_400_000);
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
