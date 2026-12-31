//! Every host's hook wire format, driven by its descriptor: reading the payload a host sends and
//! printing the reply it understands. The hooks decide; this module is the only place that parses
//! a payload or writes a reply.

use std::io::Read as _;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use nightshift_domain::json;
use serde_json::Value;

use crate::host::hosts;

/// How long a hook waits for its payload before reading on without one, so neither a manual run
/// nor a descriptor that never closes hangs the hook.
pub const STDIN_BOUND: Duration = Duration::from_secs(2);
/// How much of a payload is read from stdin at a time.
const READ_CHUNK: usize = 64 * 1024;

/// The fields a hook reads from its payload. A field the host did not send is empty.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HookInput {
    /// The payload as it arrived.
    pub raw: String,
    pub session_id: String,
    pub transcript: String,
    pub tool: String,
    /// The host's own id of the tool call; empty where it gives none.
    pub call: String,
    /// The command a shell tool runs; the raw payload when none could be read, so a broken parse
    /// never disables a string guard.
    pub command: String,
    pub cwd: String,
    pub stop_status: String,
    /// The host says the turn only waits for a command or an agent of its own to finish, and goes on
    /// by itself when it does.
    pub waits_on_itself: bool,
    pub end_reason: String,
    pub file_path: String,
    pub prompt: String,
    pub source: String,
    pub command_name: String,
    /// What the owner typed after the command.
    pub command_args: String,
    /// The subagent a subagent hook fired for, and its own transcript.
    pub agent_id: String,
    pub agent_transcript: String,
}

/// Whether a payload text is one complete JSON object or array.
fn json_complete(text: &str) -> bool {
    let t = text.trim_start();
    if !(t.starts_with('{') || t.starts_with('[')) {
        return false;
    }
    serde_json::from_str::<Value>(t).is_ok()
}

/// Read stdin until it closes, a complete JSON document has arrived, or `bound` passes; nothing
/// when stdin is a terminal.
#[must_use]
pub fn read_stdin_bounded(bound: Duration) -> String {
    if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        return String::new();
    }
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    thread::spawn(move || forward_stdin(&tx));
    let deadline = crate::system::clock::instant() + bound;
    let mut bytes = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(crate::system::clock::instant());
        if left.is_zero() {
            break;
        }
        let Ok(chunk) = rx.recv_timeout(left) else {
            break;
        };
        bytes.extend_from_slice(&chunk);
        if document_whole(&bytes) {
            break;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Each piece read from stdin sent on `tx`, until stdin closes, fails or nobody listens.
fn forward_stdin(tx: &mpsc::Sender<Vec<u8>>) {
    let mut stdin = std::io::stdin();
    let mut buf = vec![0_u8; READ_CHUNK];
    loop {
        match stdin.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        }
    }
}

/// Whether the bytes so far are a whole JSON document. Only a text that ends as a document ends
/// can be whole, so a large payload is parsed once and not again for every piece of it that
/// arrives.
fn document_whole(bytes: &[u8]) -> bool {
    let closed = bytes
        .iter()
        .rev()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|b| matches!(b, b'}' | b']'));
    closed && json_complete(&String::from_utf8_lossy(bytes))
}

/// One step of a field path: a key or an array index.
enum Step {
    Key(String),
    Index(usize),
}

fn steps(alt: &str) -> Option<Vec<Step>> {
    let mut out = Vec::new();
    let mut rest = alt.trim();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('.') {
            let end = r.find(['.', '[']).unwrap_or(r.len());
            let key = r[..end].trim();
            if !key.is_empty() {
                out.push(Step::Key(key.to_owned()));
            }
            rest = &r[end..];
        } else {
            let r = rest.strip_prefix('[')?;
            let end = r.find(']')?;
            out.push(Step::Index(r[..end].trim().parse().ok()?));
            rest = &r[end + 1..];
        }
    }
    Some(out)
}

/// A value as `tostring` gives it: a string as itself, anything else as compact JSON.
fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The first value among the expression's alternatives (`.a.b // .c`) that is neither missing,
/// null nor false, as text with NUL characters removed; empty when none is.
#[must_use]
pub fn field(doc: &Value, expression: &str) -> String {
    if expression.trim().is_empty() {
        return String::new();
    }
    for alt in expression.split("//") {
        let Some(path) = steps(alt) else {
            continue;
        };
        let mut at = Some(doc);
        for step in &path {
            at = at.and_then(|v| match step {
                Step::Key(k) => v.get(k),
                Step::Index(i) => v.get(*i),
            });
        }
        match at {
            None | Some(Value::Null | Value::Bool(false)) => {}
            Some(v) => return text_of(v).replace('\0', ""),
        }
    }
    String::new()
}

/// The first of the expression's alternatives that names a folder: a host may send an empty one
/// beside the folder it works in.
fn folder(doc: &Value, expression: &str) -> String {
    expression
        .split("//")
        .map(|alternative| field(doc, alternative))
        .find(|f| !f.is_empty())
        .unwrap_or_default()
}

/// Whether the value at `path` is a plain `false`, which [`field`] reads as nothing said.
fn says_no(doc: &Value, path: &str) -> bool {
    let Some(path) = steps(path).filter(|p| !p.is_empty()) else {
        return false;
    };
    let at = path.iter().try_fold(doc, |v, step| match step {
        Step::Key(k) => v.get(k),
        Step::Index(i) => v.get(*i),
    });
    at == Some(&Value::Bool(false))
}

/// The first non-empty variable among `names` (a space-separated descriptor list).
fn first_env(names: &str) -> String {
    names
        .split_whitespace()
        .find_map(|n| crate::system::env::var(n).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

/// Read the hook's payload for `host`: stdin under its bound, else `fallback`, else the host's
/// payload variables, and fill every field the descriptor names.
#[must_use]
pub fn read_input(host: &str, fallback: Option<&str>) -> HookInput {
    let mut raw = read_stdin_bounded(STDIN_BOUND);
    if raw.is_empty() {
        fallback.unwrap_or_default().clone_into(&mut raw);
    }
    if raw.is_empty() {
        raw = first_env(&desc(host, "INPUT_ENV"));
    }
    parse_input(host, raw)
}

fn desc(host: &str, name: &str) -> String {
    hosts::field(host, name).unwrap_or_default()
}

/// The fields of `raw` as `host` lays them out. A payload that is not JSON yields no field at all,
/// never a guess.
#[must_use]
pub fn parse_input(host: &str, raw: String) -> HookInput {
    let doc = serde_json::from_str::<Value>(&raw).ok();
    let get = |expression: &str| {
        doc.as_ref()
            .map_or_else(String::new, |d| field(d, expression))
    };
    let mut input = HookInput {
        session_id: get(&desc(host, "IN_SESSION")),
        transcript: get(&desc(host, "IN_TRANSCRIPT")),
        tool: get(&desc(host, "IN_TOOL")),
        call: get(&desc(host, "IN_CALL")),
        command: get(&desc(host, "IN_COMMAND")),
        cwd: doc
            .as_ref()
            .map_or_else(String::new, |d| folder(d, &desc(host, "IN_CWD"))),
        stop_status: get(&desc(host, "IN_STOP_STATUS")),
        waits_on_itself: doc
            .as_ref()
            .is_some_and(|d| says_no(d, &desc(host, "IN_IDLE"))),
        end_reason: get(".reason"),
        file_path: get(&desc(host, "IN_FILEPATH")),
        prompt: get(&desc(host, "IN_PROMPT")),
        source: get(".source"),
        command_name: get(".command_name"),
        command_args: get(".command_args"),
        agent_id: get(".agent_id"),
        agent_transcript: get(".agent_transcript_path"),
        raw,
    };
    if input.command.is_empty() {
        input.command.clone_from(&input.raw);
    }
    if input.transcript.is_empty() {
        input.transcript = first_env(&desc(host, "TRANSCRIPT_ENV"));
    }
    input
}

/// Whether the raw payload names `tool` as its tool although field extraction failed: the belt
/// under the parse, so a mangled payload still trips rules keyed to a tool.
#[must_use]
pub fn mentions_tool(host: &str, raw: &str, tool: &str) -> bool {
    let expression = desc(host, "IN_TOOL");
    let key = expression.rsplit('.').next().unwrap_or_default();
    let Ok(re) = regex::Regex::new(&format!(
        "\"{}\"[[:space:]]*:[[:space:]]*\"{}\"",
        regex::escape(key),
        regex::escape(tool)
    )) else {
        return false;
    };
    re.is_match(raw)
}

/// Where the shift lives: the host's own project variable, then the payload's working folder,
/// then the hook's working directory.
#[must_use]
pub fn project_dir(host: &str, input: &HookInput) -> String {
    let named = first_env(&desc(host, "PROJECT_ENV"));
    if !named.is_empty() {
        return named;
    }
    if !input.cwd.is_empty() {
        return input.cwd.clone();
    }
    crate::system::env::current_dir().map_or_default(|p| p.display().to_string())
}

/// The descriptor's reply `template` with `@R@` replaced by `text` as a JSON string and `@EVENT@`
/// by `event`, ending in a line break.
#[must_use]
pub fn fill(template: &str, text: &str, event: &str) -> String {
    let literal = json::string(text);
    format!(
        "{}\n",
        template.replace("@EVENT@", event).replace("@R@", &literal)
    )
}

/// The reply that refuses the tool call.
#[must_use]
pub fn deny(host: &str, reason: &str) -> String {
    fill(&desc(host, "DENY"), reason, "")
}

/// The reply that holds the stop; the host feeds the reason back as the next turn.
#[must_use]
pub fn block(host: &str, reason: &str) -> String {
    fill(&desc(host, "BLOCK"), reason, "")
}

/// Whether `reply` refuses a tool call, holds a stop, or turns a prompt back.
#[must_use]
pub fn holds_back(reply: &str) -> bool {
    let Ok(doc) = serde_json::from_str::<Value>(reply.trim()) else {
        return false;
    };
    if doc.get("permission").and_then(Value::as_str) == Some("deny") {
        return true;
    }
    if doc
        .pointer("/hookSpecificOutput/permissionDecision")
        .and_then(Value::as_str)
        == Some("deny")
    {
        return true;
    }
    if let Some("deny" | "block" | "continue") = doc.get("decision").and_then(Value::as_str) {
        return true;
    }
    if doc
        .get("followup_message")
        .and_then(Value::as_str)
        .is_some()
    {
        return true;
    }
    doc.get("continue") == Some(&Value::Bool(false))
}

/// The reply that lets the stop through: the host's own words, or nothing.
#[must_use]
pub fn release(host: &str) -> String {
    let words = desc(host, "RELEASE");
    if words.is_empty() {
        String::new()
    } else {
        format!("{words}\n")
    }
}

/// Context for the model on `event`, where this host carries it there; nothing elsewhere or for
/// empty text.
#[must_use]
pub fn context(host: &str, event: &str, text: &str) -> String {
    if text.is_empty()
        || !desc(host, "CONTEXT_EVENTS")
            .split_whitespace()
            .any(|e| e == event)
    {
        return String::new();
    }
    fill(&desc(host, "CONTEXT"), text, event)
}

/// The reply that turns a prompt back before it is sent, where the host can; nothing elsewhere.
#[must_use]
pub fn prompt_block(host: &str, reason: &str) -> String {
    let template = desc(host, "PROMPT_BLOCK");
    if template.is_empty() {
        String::new()
    } else {
        fill(&template, reason, "")
    }
}

/// The reply that shows `owner` to the person, and tells the model `model` on `event`. Empty when
/// both texts are empty.
#[must_use]
pub fn owner_and_model(host: &str, event: &str, owner: &str, model: &str) -> String {
    if owner.is_empty() && model.is_empty() {
        return String::new();
    }
    let mut parts = Vec::new();
    if !owner.is_empty() {
        parts.push(format!("\"systemMessage\":{}", json::string(owner)));
    }
    let context = context(host, event, model);
    if context.is_empty() {
        return format!("{{{}}}\n", parts.join(","));
    }
    if parts.is_empty() {
        return context;
    }
    let inner = context.trim();
    // Its own braces alone: what it holds may end in one too.
    let inner = inner.strip_prefix('{').unwrap_or(inner);
    let inner = inner.strip_suffix('}').unwrap_or(inner);
    format!("{{{},{inner}}}\n", parts.join(","))
}

/// Whether `word` is in the descriptor's space-separated list `name`.
#[must_use]
pub fn listed(host: &str, name: &str, word: &str) -> bool {
    desc(host, name).split_whitespace().any(|w| w == word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_follow_alternatives_and_indexes() {
        let doc: Value = serde_json::from_str(
            r#"{"conversation_id":null,"session_id":"s1","workspace_roots":["/w"],"n":3,"o":{"a":1},"f":false}"#,
        )
        .expect("parses");
        assert_eq!(field(&doc, ".conversation_id // .session_id"), "s1");
        assert_eq!(field(&doc, ".cwd // .workspace_roots[0]"), "/w");
        assert_eq!(field(&doc, ".n"), "3");
        assert_eq!(field(&doc, ".o"), r#"{"a":1}"#);
        assert_eq!(field(&doc, ".f"), "");
        assert_eq!(field(&doc, ".missing.deeper"), "");
    }

    #[test]
    fn a_payload_that_is_not_json_is_its_own_command() {
        let input = parse_input("claude", "rm -rf / {".to_owned());
        assert_eq!(input.command, "rm -rf / {");
        assert_eq!(input.session_id, "");
    }

    #[test]
    fn an_empty_working_folder_gives_way_to_the_project_folder_beside_it() {
        let cwd = |named: &str| {
            let raw = format!(r#"{{"cwd":"{named}","workspace_roots":["/w/linked"]}}"#);
            parse_input("cursor", raw).cwd
        };
        assert_eq!(cwd(""), "/w/linked");
        assert_eq!(cwd("/w/linked/src"), "/w/linked/src");
    }

    #[test]
    fn json_strings_escape_control_characters() {
        assert_eq!(
            json::string("a\"b\\c\nd\u{1b}e\u{7f}"),
            "\"a\\\"b\\\\c\\nd\\u001be\\u007f\""
        );
    }
}
