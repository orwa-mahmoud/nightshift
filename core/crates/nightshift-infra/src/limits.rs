//! Whether a host's conversation turn ended at a usage limit with nothing continuing it since,
//! read from the host's own record of the turn.

use std::fs;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::state_dir::is_plain_file;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern compiles")
}

static USER: LazyLock<Regex> =
    LazyLock::new(|| re(r#"[^\\]"type"[[:space:]]*:[[:space:]]*"user""#));
static META: LazyLock<Regex> =
    LazyLock::new(|| re(r#"[^\\]"isMeta"[[:space:]]*:[[:space:]]*true"#));
static SYSTEM: LazyLock<Regex> =
    LazyLock::new(|| re(r#"[^\\]"type"[[:space:]]*:[[:space:]]*"system""#));
static TOOL_USE: LazyLock<Regex> = LazyLock::new(|| re(r#"[^\\]"tool_use_id""#));
static API_ERROR: LazyLock<Regex> =
    LazyLock::new(|| re(r#"[^\\]"isApiErrorMessage"[[:space:]]*:[[:space:]]*true"#));
static USAGE_LIMIT: LazyLock<Regex> = LazyLock::new(|| re("usage[ _-]?limit"));
static TASK: LazyLock<Regex> =
    LazyLock::new(|| re(r#""payload":\{"type":"task_(started|complete)""#));
static ERROR: LazyLock<Regex> = LazyLock::new(|| re(r#"[^\\]"error":\{"#));
static ERROR_INFO: LazyLock<Regex> = LazyLock::new(|| re(r#""codex_error_info":"([a-z_]+)""#));

/// The lines of a Claude transcript's tail the reader looks at.
const CLAUDE_TAIL_LINES: usize = 400;
/// The bytes of a Codex rollout's tail the reader looks at.
const CODEX_TAIL_BYTES: u64 = 1_048_576;

fn tail_lines(path: &Path, lines: usize) -> Option<Vec<String>> {
    if !is_plain_file(path) {
        return None;
    }
    let text = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&text);
    let all: Vec<&str> = text.lines().collect();
    let from = all.len().saturating_sub(lines);
    Some(all[from..].iter().map(|l| (*l).to_owned()).collect())
}

fn tail_bytes(path: &Path, bytes: u64) -> Option<String> {
    if !is_plain_file(path) {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(bytes)))
        .ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Whether a Claude Code transcript's turn ended at its usage limit and nothing continued it.
/// Claude Code marks the limit with a meta note; with `override_too`, its override of a Stop hook
/// that kept blocking counts as well. A real prompt afterwards, or any other meta prompt, clears it.
#[must_use]
pub fn claude_limit_turn(transcript: &Path, override_too: bool) -> bool {
    let Some(lines) = tail_lines(transcript, CLAUDE_TAIL_LINES) else {
        return false;
    };
    let mut mark = 0;
    for line in &lines {
        if USER.is_match(line) {
            if META.is_match(line) {
                if line.contains("Usage limit reached") {
                    mark = 2;
                } else if !line.contains("Stop hook feedback") {
                    mark = 0;
                }
                continue;
            }
            if TOOL_USE.is_match(line) {
                continue;
            }
            mark = 0;
            continue;
        }
        if SYSTEM.is_match(line)
            && line.contains("A hook blocked the turn from ending")
            && mark == 0
        {
            mark = 1;
        }
    }
    mark == 2 || (override_too && mark == 1)
}

/// Whether the last API error a Claude transcript records names a usage limit.
#[must_use]
pub fn claude_api_usage_limited(transcript: &Path) -> bool {
    let Some(lines) = tail_lines(transcript, CLAUDE_TAIL_LINES) else {
        return false;
    };
    lines
        .iter()
        .rfind(|l| API_ERROR.is_match(l))
        .is_some_and(|l| USAGE_LIMIT.is_match(&l.to_lowercase()))
}

/// The error kind of a Codex rollout's last completed turn (`usage_limit_exceeded`, say, or
/// `error`); empty when that turn did not fail.
#[must_use]
pub fn codex_turn_error(rollout: &Path) -> String {
    let Some(text) = tail_bytes(rollout, CODEX_TAIL_BYTES) else {
        return String::new();
    };
    let Some(last) = text.lines().rfind(|l| TASK.is_match(l)) else {
        return String::new();
    };
    if !last.contains(r#""payload":{"type":"task_complete""#) || !ERROR.is_match(last) {
        return String::new();
    }
    ERROR_INFO
        .captures_iter(last)
        .last()
        .map_or_else(|| "error".to_owned(), |c| c[1].to_owned())
}
