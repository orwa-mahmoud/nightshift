//! What a Claude Code subagent's transcript and records say of its work as an agent of a shift.

use crate::agent_line::{self, AgentLine, RESUMED, STARTED};
use std::fmt::Write as _;

use crate::usage_scan::line_epoch;

/// The name a subagent's work goes by where an agent of its own would name its session.
#[must_use]
pub fn session(id: &str) -> String {
    format!("agent-{id}")
}

/// Whether a transcript line hands the agent something to do: a message, not the result of one of
/// its own tool calls.
fn message(line: &str) -> bool {
    line.contains("\"type\":\"user\"") && !line.contains("\"tool_use_id\"")
}

/// When the work in `text`, the part of a transcript nobody counted yet, began: at the first
/// message in it, else at its first line with a time.
#[must_use]
pub fn began(text: &str) -> Option<i64> {
    text.lines()
        .filter(|l| message(l))
        .find_map(line_epoch)
        .or_else(|| text.lines().find_map(line_epoch))
}

/// What the agent of a transcript was first asked, in the transcript's own words.
#[must_use]
pub fn first_request(text: &str) -> Option<String> {
    let line = text.lines().find(|l| message(l))?;
    let entry: serde_json::Value = serde_json::from_str(line).ok()?;
    let content = &entry["message"]["content"];
    let parts = content.as_array().map(|parts| {
        let texts = parts.iter().filter_map(|part| part["text"].as_str());
        texts.collect::<Vec<_>>().join("\n")
    });
    content.as_str().map(str::to_owned).or(parts)
}

/// The effort the last reply in `text` was asked for.
#[must_use]
pub fn effort(text: &str) -> Option<String> {
    text.lines()
        .rev()
        .filter(|l| l.contains("\"type\":\"assistant\"") && l.contains("\"effort\""))
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find_map(|v| v.get("effort")?.as_str().map(str::to_owned))
        .filter(|e| !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

/// What the worker record of a subagent names.
#[derive(Debug, Clone, Copy)]
pub struct Launch<'a> {
    pub id: &'a str,
    pub host: &'a str,
    /// The session the subagent belongs to.
    pub session: &'a str,
    pub model: &'a str,
    pub effort: &'a str,
    pub started: &'a str,
}

/// The worker record, a field it does not know left out.
#[must_use]
pub fn worker_record(l: &Launch<'_>) -> String {
    let mut out = String::new();
    for (key, value) in [
        ("host", l.host),
        ("subagent", l.id),
        ("session", l.session),
        ("model", l.model),
        ("effort", l.effort),
        ("started", l.started),
    ] {
        if !value.is_empty() {
            crate::put!(out, "{key}={value}\n");
        }
    }
    out
}

/// The worker `record` of work that went on at `started` after it had ended.
#[must_use]
pub fn started_again(record: &str, started: &str) -> String {
    const OF_THE_END: [&str; 4] = ["started=", "exit=", "signal=", "ended="];
    let mut out = String::new();
    for line in record
        .lines()
        .filter(|l| !OF_THE_END.iter().any(|key| l.starts_with(key)))
    {
        crate::put!(out, "{line}\n");
    }
    crate::put!(out, "started={started}\n");
    out
}

/// The shift log's line for an agent that takes its item up again: the words of its last start in
/// `log`, as a resumption.
#[must_use]
pub fn resumed(log: &str, agent: &str) -> Option<String> {
    log.lines()
        .filter_map(|l| l.split_once(" · "))
        .filter_map(|(_, said)| AgentLine::parse(said))
        .filter(|line| line.is_about(agent))
        .filter_map(|line| {
            [STARTED, RESUMED]
                .iter()
                .find_map(|verb| line.said.strip_prefix(verb))
                .map(str::to_owned)
        })
        .next_back()
        .map(|rest| agent_line::line(agent, &format!("{RESUMED}{rest}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_begins_at_the_message_that_asked_for_it() {
        let late = r#"{"type":"assistant","timestamp":"2026-12-18T05:00:01.000Z"}"#;
        let result = r#"{"type":"user","timestamp":"2026-12-18T05:00:02.000Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1"}]}}"#;
        let asked = r#"{"type":"user","timestamp":"2026-12-18T06:00:00.000Z","message":{"content":"One more thing."}}"#;
        let at = |text: &str| began(text).map(|t| t - 1_797_570_000);
        assert_eq!(at(&format!("{late}\n{result}\n{asked}\n")), Some(3_600));
        assert_eq!(at(&format!("{late}\n{result}\n")), Some(1));
        assert_eq!(at(""), None);
    }

    #[test]
    fn a_record_of_work_that_went_on_has_one_start_and_no_end() {
        let record = worker_record(&Launch {
            id: "a1",
            host: "claude",
            session: "s1",
            model: "",
            effort: "",
            started: "05:00",
        });
        assert_eq!(
            started_again(
                &format!("{record}exit=0\nended=06:00\neffort=low\n"),
                "07:00"
            ),
            "host=claude\nsubagent=a1\nsession=s1\neffort=low\nstarted=07:00\n"
        );
    }

    #[test]
    fn a_resumption_is_told_in_the_words_of_the_last_start() {
        let log = "05:00 · Builder of item bb22 started (subagent a1, worktree /w) · claude\n05:10 · Builder of item bb22 clocked out: its subagent finished\n05:11 · Builder of item cc33 started (pid 1)\n";
        assert_eq!(
            resumed(log, "n-builder-bb22").as_deref(),
            Some("Builder of item bb22 resumed (subagent a1, worktree /w) · claude")
        );
        assert_eq!(resumed(log, "n-review-bb22"), None);
    }
}
