//! What was said in a conversation, from the record its agent keeps of it: each line of the record as
//! the events a conversation of the app is made of. What is no part of the conversation gives none.

use serde_json::Value;

use crate::agent_sessions::persons_words;
use crate::chat::Event;

/// A part of a conversation that its agent hands over itself.
#[derive(Debug, Default)]
pub struct Part {
    /// What was said, the first first, each with when, as far as the agent tells.
    pub events: Vec<(String, Event)>,
    /// Where the part before this one ends, in the agent's own words; `None` when this is the first.
    pub before: Option<String>,
}

/// What a part that is text calls itself, by agent.
const TEXTS: [&str; 3] = ["text", "input_text", "output_text"];

/// What Claude Code writes in the person's place when they stopped a turn.
const INTERRUPTED: &str = "[Request interrupted by user";

/// The text in `content`: itself, or its parts that are text.
fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Object(_) => text_of(&content["content"]),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|b| {
                b.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| TEXTS.contains(&kind))
            })
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect(),
        _ => String::new(),
    }
}

fn parts(data: &Value) -> &[Value] {
    data.pointer("/message/content")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The words of a message of Claude or Cursor.
#[must_use]
pub fn claude_text(data: &Value) -> String {
    data.pointer("/message/content")
        .map_or_else(String::new, text_of)
}

/// A whole message of Claude: its thinking, then its text, then the tools it calls.
#[must_use]
pub fn claude_reply(data: &Value) -> Vec<Event> {
    let content = parts(data);
    let mut out = Vec::new();
    // Thinking comes before what it led to, as plain text.
    for item in content {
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
    let text = claude_text(data);
    if !text.is_empty() {
        out.push(Event::Message {
            assistant: true,
            text,
        });
    }
    for item in content {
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

/// What the tools Claude called gave back.
#[must_use]
pub fn claude_results(data: &Value) -> Vec<Event> {
    parts(data)
        .iter()
        .filter(|part| part["type"] == "tool_result")
        .filter_map(|part| {
            Some(Event::ToolResult {
                id: part["tool_use_id"].as_str()?.to_owned(),
                is_error: part["is_error"] == true,
                text: text_of(&part["content"]),
            })
        })
        .collect()
}

/// The turn before is over, so no call of it runs any more.
const fn over() -> Event {
    Event::TurnEnd {
        is_error: false,
        text: String::new(),
    }
}

/// The person's message in `text`, without what the agent's program put around it.
#[must_use]
pub fn of_person(text: &str) -> Vec<Event> {
    let Some(words) = persons_words(text) else {
        return Vec::new();
    };
    if words.starts_with(INTERRUPTED) {
        return vec![Event::Interrupted {
            text: String::new(),
        }];
    }
    let said = Event::Message {
        assistant: false,
        text: words.to_owned(),
    };
    vec![over(), said]
}

fn of_agent(text: &str) -> Vec<Event> {
    let said = Event::Message {
        assistant: true,
        text: text.trim().to_owned(),
    };
    (!text.trim().is_empty())
        .then_some(said)
        .into_iter()
        .collect()
}

/// A line of a Claude Code transcript. What a subagent said stands in its own.
#[must_use]
pub fn claude(line: &Value) -> Vec<Event> {
    if line["isSidechain"] == true {
        return Vec::new();
    }
    match line["type"].as_str() {
        Some("assistant") if line["isApiErrorMessage"] == true => {
            vec![Event::Error(claude_text(line))]
        }
        Some("assistant") => claude_reply(line),
        Some("system") if line["subtype"] == "compact_boundary" => vec![Event::Compaction {
            summary: String::new(),
        }],
        Some("user") if line["isCompactSummary"] == true => vec![Event::Compaction {
            summary: claude_text(line),
        }],
        Some("user") => {
            let mut events = claude_results(line);
            if line["isMeta"] != true {
                events.extend(of_person(&claude_text(line)));
            }
            events
        }
        _ => Vec::new(),
    }
}

/// What a tool was given, which Codex may write as the text of its JSON.
fn given(input: &Value) -> Value {
    let Some(text) = input.as_str() else {
        return input.clone();
    };
    serde_json::from_str(text)
        .ok()
        .filter(Value::is_object)
        .unwrap_or_else(|| serde_json::json!({ "input": text }))
}

/// A line of a Codex rollout.
#[must_use]
pub fn codex(line: &Value) -> Vec<Event> {
    let said = &line["payload"];
    let id = || said["call_id"].as_str().unwrap_or_default().to_owned();
    match (line["type"].as_str(), said["type"].as_str()) {
        (Some("compacted"), _) => vec![Event::Compaction {
            summary: text_of(&said["message"]),
        }],
        (Some("event_msg"), Some("turn_aborted")) => vec![Event::Interrupted {
            text: String::new(),
        }],
        (Some("event_msg"), Some("task_complete")) => vec![over()],
        (Some("event_msg"), Some("error")) => vec![Event::Error(text_of(&said["message"]))],
        (Some("response_item"), Some("message")) => {
            let text = text_of(&said["content"]);
            match said["role"].as_str() {
                Some("user") => of_person(&text),
                Some("assistant") => of_agent(&text),
                _ => Vec::new(),
            }
        }
        (Some("response_item"), Some("reasoning")) => said["summary"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|part| part["text"].as_str())
            .map(|thought| Event::Thinking(thought.to_owned()))
            .collect(),
        (Some("response_item"), Some("function_call" | "custom_tool_call")) => {
            let input = said.get("arguments").or_else(|| said.get("input"));
            vec![Event::ToolCall {
                id: id(),
                name: said["name"].as_str().unwrap_or_default().to_owned(),
                input: input.map_or(Value::Null, given),
            }]
        }
        // What Codex does itself, such as a search, is told once, with its result in it.
        (Some("response_item"), Some(kind)) if kind.ends_with("_call") => vec![Event::ToolCall {
            id: said["id"].as_str().unwrap_or_default().to_owned(),
            name: kind.trim_end_matches("_call").replace('_', " "),
            input: said["action"].clone(),
        }],
        (Some("response_item"), Some("function_call_output" | "custom_tool_call_output")) => {
            vec![Event::ToolResult {
                id: id(),
                is_error: false,
                text: text_of(&said["output"]),
            }]
        }
        _ => Vec::new(),
    }
}

/// A line of a Cursor transcript, the one numbered `at`. It tells no result of a tool, and its calls
/// have no name of their own, so each goes by its place.
#[must_use]
pub fn cursor(line: &Value, at: u64) -> Vec<Event> {
    match line["role"].as_str() {
        Some("user") => of_person(&claude_text(line)),
        Some("assistant") => {
            let called = parts(line).iter().filter(|part| part["type"] == "tool_use");
            let calls = called.enumerate().map(|(n, part)| Event::ToolCall {
                id: format!("{at}-{n}"),
                name: part["name"].as_str().unwrap_or_default().to_owned(),
                input: part["input"].clone(),
            });
            // The calls before it have ended, which nothing else of the record tells.
            std::iter::once(over())
                .chain(of_agent(&claude_text(line)))
                .chain(calls)
                .collect()
        }
        _ if line["type"] == "turn_ended" => vec![over()],
        _ => Vec::new(),
    }
}

/// A line of an Antigravity transcript. What a call gave back is a step of its own: those of one
/// message follow it in the order of its calls.
#[must_use]
pub fn antigravity(line: &Value) -> Vec<Event> {
    let step = line["step_index"].as_u64().unwrap_or_default();
    let text = text_of(&line["content"]);
    match line["type"].as_str() {
        Some("USER_INPUT") => of_person(&text),
        Some("PLANNER_RESPONSE") => {
            let thought = line["thinking"]
                .as_str()
                .filter(|thought| !thought.trim().is_empty())
                .map(|thought| Event::Thinking(thought.to_owned()));
            let calls = line["tool_calls"].as_array().into_iter().flatten();
            let calls = calls.zip(step + 1..).map(|(call, result)| Event::ToolCall {
                id: result.to_string(),
                name: call["name"].as_str().unwrap_or_default().to_owned(),
                input: call["args"].clone(),
            });
            thought
                .into_iter()
                .chain(of_agent(&text))
                .chain(calls)
                .collect()
        }
        Some("GENERIC") => vec![Event::ToolResult {
            id: step.to_string(),
            is_error: line["status"] == "ERROR",
            text,
        }],
        Some("ERROR_MESSAGE") => vec![Event::Error(text_of(&line["error"]))],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_line_of_each_agent_says_what_the_person_the_agent_and_its_tools_did() {
        let kinds = |events: Vec<Event>| -> Vec<&'static str> {
            let kind = |event: &Event| match event {
                Event::ToolCall { .. } => "call",
                Event::ToolResult { .. } => "result",
                Event::TurnEnd { .. } => "turn",
                Event::Thinking(_) => "thought",
                _ => "said",
            };
            events.iter().map(kind).collect()
        };
        let asked = json!({ "type": "user", "message": { "content": "Look at the log" } });
        assert_eq!(kinds(claude(&asked)), ["turn", "said"]);
        let call = json!({ "type": "tool_use", "id": "t1", "name": "Bash", "input": {} });
        let works = json!({ "type": "assistant", "message": { "content": [call] } });
        assert_eq!(kinds(claude(&works)), ["call"]);
        let output = json!({ "type": "tool_result", "tool_use_id": "t1", "content": "one" });
        let told = json!({ "type": "user", "message": { "content": [output] } });
        assert_eq!(kinds(claude(&told)), ["result"]);

        let codex_call =
            json!({ "type": "function_call", "call_id": "c1", "name": "exec", "arguments": "{}" });
        let line = json!({ "type": "response_item", "payload": codex_call });
        assert_eq!(kinds(codex(&line)), ["call"]);

        let planned = json!({ "type": "PLANNER_RESPONSE", "step_index": 4, "thinking": "First the log", "content": "", "tool_calls": [{ "name": "run", "args": {} }] });
        let answered =
            json!({ "type": "GENERIC", "step_index": 5, "status": "DONE", "content": "one" });
        assert_eq!(kinds(antigravity(&planned)), ["thought", "call"]);
        let id_of = |events: Vec<Event>| {
            events.into_iter().find_map(|event| match event {
                Event::ToolCall { id, .. } | Event::ToolResult { id, .. } => Some(id),
                _ => None,
            })
        };
        assert_eq!(id_of(antigravity(&planned)), id_of(antigravity(&answered)));
    }
}
