//! How a worker ended: its result record, and what its CLI said last.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::Path;

use crate::project::site::Site;
use crate::system::clock;
use crate::system::process;

/// Whether the worker's `result` record holds its end.
pub(super) fn recorded_end(result: &Path) -> bool {
    fs::read_to_string(result).is_ok_and(|text| text.lines().any(|l| l.starts_with("ended=")))
}

/// Whether the shift's records say it ended.
pub(super) fn has_ended(site: &Site) -> bool {
    site.path("ended").is_some_and(|e| e.holds_file())
}

/// What a CLI says of itself in what it printed: its plain lines and its results, without the lines
/// of the conversation it prints as a stream, which may quote anything.
#[must_use]
pub fn own_words(text: &str) -> String {
    const CONVERSATION: [&str; 4] = ["assistant", "user", "stream_event", "tool_call"];
    let mut out = String::new();
    for line in text.lines() {
        let quoted = line.trim_start().starts_with('{')
            && serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|v| {
                    let kind = v["type"].as_str()?;
                    let done = kind == "result" && v["is_error"] == false;
                    Some(done || CONVERSATION.contains(&kind))
                })
                .unwrap_or_default();
        if !quoted {
            put!(out, "{line}\n");
        }
    }
    out
}

/// The last JSON result a worker's CLI printed.
fn last_result(text: &str) -> Option<serde_json::Value> {
    text.lines()
        .rev()
        .filter(|l| l.trim_start().starts_with('{'))
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|v| v["type"] == "result" || !v["is_error"].is_null())
}

/// The error a worker's CLI ended on, as its last JSON result tells it; `None` when that result is
/// no error, or it printed none.
#[must_use]
pub fn error_result(text: &str) -> Option<String> {
    last_result(text)
        .filter(|v| v["is_error"] == true)
        .and_then(|v| v["result"].as_str().map(str::to_owned))
}

/// How much of an answer that is no error is told of a CLI.
const ANSWER: usize = 200;

/// The CLI's own output on one line: the error its JSON result tells, else its plain words, else
/// the answer it ended on, or "it printed nothing". Its words begin `from` bytes into `log`, as
/// [`output_from`](super::output_from) gives it.
#[must_use]
pub fn cli_text_from(log: &Path, from: u64) -> String {
    let text = crate::host::limits::tail_of_lines_from(log, from, u64::MAX).unwrap_or_default();
    if let Some(error) = error_result(&text) {
        return nightshift_domain::line_ends::one_line(&error);
    }
    let json = text.lines().any(|l| l.trim_start().starts_with('{'));
    let words: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && (!json || !l.trim_start().starts_with('{')))
        .flat_map(str::split_whitespace)
        .collect();
    if !words.is_empty() {
        return words.join(" ");
    }
    let answer = last_result(&text)
        .and_then(|v| {
            v["result"]
                .as_str()
                .map(nightshift_domain::line_ends::one_line)
        })
        .filter(|answer| !answer.is_empty());
    answer.map_or_else(
        || "it printed nothing".to_owned(),
        |answer| {
            let told: String = answer.chars().take(ANSWER).collect();
            format!("it answered \"{told}\"")
        },
    )
}

/// Append how a worker ended to its result record: its status, the signal that ended it, when.
///
/// # Errors
/// The record could not be written.
pub fn record_end(result: &Path, rc: i32) -> std::io::Result<()> {
    let mut text = format!("exit={rc}\n");
    if rc > 128 {
        put!(text, "signal={}\n", process::signal_name(rc - 128));
    }
    put!(text, "ended={}\n", clock::offset_stamp());
    let mut f = fs::OpenOptions::new().append(true).open(result)?;
    std::io::Write::write_all(&mut f, text.as_bytes())
}

pub(super) fn parent_log(site: &Site, parent: &str, line: &str) {
    if let Err(e) = crate::shift::shift_log::append(&site.for_shift(parent), line) {
        eprintln!("ns: the shift log was not written: {e}");
    }
}

/// The line Codex prints at its end, above how many tokens the session used.
const CODEX_USED: &str = "tokens used";

/// The last non-blank line of `text` that says something: Codex's count of its tokens is no word on
/// how it ended.
fn last_said(text: &str) -> &str {
    let mut lines = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .rev();
    let last = lines.next().unwrap_or_default();
    let is_count = last.trim().bytes().all(|b| b.is_ascii_digit() || b == b',');
    if is_count && lines.next().is_some_and(|l| l.trim() == CODEX_USED) {
        return lines.next().unwrap_or_default();
    }
    last
}

/// The last thing the shift's worker output says past its first `from` bytes, cut to 200
/// characters: what a revival child said before it returned; of a stream, the last line of its result.
#[must_use]
pub fn last_words(site: &Site, from: u64) -> String {
    let Some(log) = site
        .path("worker-output")
        .filter(|p| crate::project::state_dir::is_plain_file(p))
    else {
        return String::new();
    };
    let from = usize::try_from(from).unwrap_or(usize::MAX);
    let text = fs::read(&log).map_or_default(|b| {
        String::from_utf8_lossy(b.get(from..).unwrap_or_default()).into_owned()
    });
    let last = last_said(&text);
    let said = serde_json::from_str::<serde_json::Value>(last)
        .ok()
        .and_then(|v| Some(v["result"].as_str()?.lines().next_back()?.to_owned()));
    said.as_deref().unwrap_or(last).chars().take(200).collect()
}
