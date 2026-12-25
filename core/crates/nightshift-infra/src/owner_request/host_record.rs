//! What a host's own record of a conversation says was written, and by whom.

use std::fs;
use std::path::Path;

use nightshift_domain::owner_request::{self as domain, Heard, Since};
use serde_json::Value;

use crate::{clock, limits};

/// How much of the end of a host's record of a conversation is read, in bytes.
pub(super) const RECORD_TAIL: u64 = 4 * 1024 * 1024;

/// How long the record of a conversation is, 0 for none.
pub(super) fn length(record: &Path) -> u64 {
    fs::metadata(record).map_or(0, |m| m.len())
}

/// Who wrote a line of a host's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Author {
    Person,
    Agent,
}

/// The texts of a line of a host's record and who wrote them; `None` for any other line: a tool's
/// call or answer, what the host adds itself, the words of an agent the conversation's own started.
fn said_in(line: &Value) -> Option<(Author, Vec<String>)> {
    let kind = |v: &Value| {
        v.get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let part = |name: &str| line.get(name);
    let queued = part("attachment").filter(|a| kind(a) == "queued_command");
    let message = part("message").filter(|m| m.is_object());
    let payload = part("payload");
    let is = |role: &str| {
        [Some(line), message, payload]
            .into_iter()
            .flatten()
            .any(|v| v.get("role").and_then(Value::as_str) == Some(role))
    };
    let set = |name: &str| part(name).and_then(Value::as_bool) == Some(true);
    let by_person = kind(line) == "queue-operation"
        || queued.is_some()
        || is("user")
        || payload.is_some_and(|p| kind(p) == "user_message");
    let author = if by_person {
        Author::Person
    } else if is("assistant") {
        Author::Agent
    } else {
        return None;
    };
    let from_host = set("isMeta")
        || set("isSidechain")
        || part("toolUseResult").is_some()
        || kind(line).starts_with("api-request");
    if from_host {
        return None;
    }
    let mut out = Vec::new();
    for holder in [Some(line), message, payload, queued].into_iter().flatten() {
        for key in ["content", "message", "prompt", "text"] {
            match holder.get(key) {
                Some(Value::String(text)) => out.push(text.clone()),
                Some(Value::Array(blocks)) => out.extend(
                    blocks
                        .iter()
                        .filter_map(|b| b.get("text")?.as_str().map(str::to_owned)),
                ),
                _ => {}
            }
        }
    }
    (!out.is_empty()).then_some((author, out))
}

/// The lines of `record` that someone wrote, each with its time when the host gives one.
fn lines_of(
    record: &str,
) -> impl DoubleEndedIterator<Item = (Author, Option<i64>, Vec<String>)> + '_ {
    record.lines().filter_map(|line| {
        let line: Value = serde_json::from_str(line).ok()?;
        let at = line
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(|t| clock::parse_moment(t).ok());
        said_in(&line).map(|(author, texts)| (author, at, texts))
    })
}

/// What the person typed, out of a text of their line of a record: hosts wrap a command's words, or
/// the whole message, in tags of their own.
pub(super) fn typed(text: &str) -> Option<&str> {
    let inside = |tag: &str| {
        let (_, after) = text.split_once(&format!("<{tag}>"))?;
        after.split_once(&format!("</{tag}>")).map(|(t, _)| t)
    };
    inside("command-args")
        .or_else(|| inside("user_query"))
        .map_or_else(|| domain::words_of(text), |t| Some(t.trim()))
}

/// Whether the host's record of the conversation, its last lines in `record`, holds `heard` as the
/// person's own line; `None` when it holds no line of a person's at all, so it cannot say. A host
/// that gives its lines no time is asked for the person's last line.
pub(super) fn in_record(record: &str, heard: &Heard) -> Option<bool> {
    let mut any = false;
    for (author, at, texts) in lines_of(record).rev() {
        if author != Author::Person || !texts.iter().any(|t| typed(t).is_some()) {
            continue;
        }
        any = true;
        let held = texts
            .iter()
            .filter_map(|t| typed(t))
            .any(|t| heard.is_line(t, at));
        if held || at.is_none() {
            return Some(held);
        }
    }
    any.then_some(false)
}

/// All the conversation's own agent wrote from `since` on, as the host's `record` holds it; `None`
/// when that cannot be read whole.
pub(super) fn agent_wrote(record: &Path, since: Since) -> Option<String> {
    let new = length(record).checked_sub(since.record)?;
    let record = limits::tail(record, new.min(RECORD_TAIL)).filter(|_| new <= RECORD_TAIL)?;
    let texts: Vec<String> = lines_of(&record)
        .filter(|(author, at, _)| *author == Author::Agent && at.is_none_or(|at| at >= since.at))
        .flat_map(|(_, _, texts)| texts)
        .collect();
    Some(texts.join("\n"))
}
