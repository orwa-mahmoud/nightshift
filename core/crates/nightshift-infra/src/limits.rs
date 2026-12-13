//! Whether a host's conversation turn ended at a usage limit with nothing continuing it since,
//! read from the host's own record of the turn.

use std::fs;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

use chrono::{Datelike as _, TimeZone as _};
use regex::Regex;

use crate::state_dir::is_plain_file;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern compiles")
}

static USER: LazyLock<Regex> =
    LazyLock::new(|| re(r#"[^\\]"type"[[:space:]]*:[[:space:]]*"user""#));
static ASSISTANT: LazyLock<Regex> =
    LazyLock::new(|| re(r#"[^\\]"type"[[:space:]]*:[[:space:]]*"assistant""#));
static END_TURN: LazyLock<Regex> =
    LazyLock::new(|| re(r#"[^\\]"stop_reason"[[:space:]]*:[[:space:]]*"end_turn""#));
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

static TURN: LazyLock<Regex> =
    LazyLock::new(|| re(r#"[^\\]"type"[[:space:]]*:[[:space:]]*"(user|assistant)""#));
static API_LIMITED: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(rate|usage)[ _-]?limit|(^|[^0-9])(429|529)([^0-9]|$)|(^|[^a-z])api([^a-z]|$)")
});

/// Whether the last user or assistant line of a Claude transcript's tail passes `test`.
fn claude_last_turn(transcript: &Path, lines: usize, test: &dyn Fn(&str) -> bool) -> bool {
    tail_lines(transcript, lines)
        .unwrap_or_default()
        .iter()
        .rfind(|l| TURN.is_match(l))
        .is_some_and(|l| test(l))
}

/// The owner pressed Esc: the last turn of a Claude transcript is the owner's interrupt.
#[must_use]
pub fn claude_owner_paused(transcript: &Path) -> bool {
    claude_last_turn(transcript, 25, &|l| {
        l.contains("Request interrupted by user")
    })
}

/// The last turn of a Claude transcript is an API error.
#[must_use]
pub fn claude_errored_tail(transcript: &Path) -> bool {
    claude_last_turn(transcript, CLAUDE_TAIL_LINES, &|l| API_ERROR.is_match(l))
}

/// The Claude subagents still at work for the session whose transcript is `transcript`: each
/// subagent transcript beside it written since `since` whose last turn is not a finished reply.
/// A subagent that ended, or stopped writing before `since`, is not counted.
#[must_use]
pub fn claude_live_subagents(transcript: &Path, since: std::time::SystemTime) -> usize {
    crate::usage::subagents(transcript)
        .iter()
        .filter(|agent| {
            fs::metadata(agent)
                .and_then(|m| m.modified())
                .is_ok_and(|at| at >= since)
        })
        .filter(|agent| !claude_subagent_finished(agent))
        .count()
}

/// A subagent's transcript ends in its final reply: its last assistant turn stopped at the end of
/// the turn, and nothing was handed to it after.
fn claude_subagent_finished(agent: &Path) -> bool {
    let Some(lines) = tail_lines(agent, CLAUDE_TAIL_LINES) else {
        return false;
    };
    lines
        .iter()
        .rev()
        .find(|l| ASSISTANT.is_match(l) || USER.is_match(l))
        .is_some_and(|l| ASSISTANT.is_match(l) && END_TURN.is_match(l))
}

/// The last API error of a Claude transcript names a rate or usage limit, a 429 or 529, or the
/// API itself: failed revivals back off.
#[must_use]
pub fn claude_api_limited_tail(transcript: &Path) -> bool {
    tail_lines(transcript, CLAUDE_TAIL_LINES)
        .unwrap_or_default()
        .iter()
        .rfind(|l| API_ERROR.is_match(l))
        .is_some_and(|l| API_LIMITED.is_match(&l.to_lowercase()))
}

/// The last `bytes` of a record, when it is a plain file.
#[must_use]
pub fn tail(record: &Path, bytes: u64) -> Option<String> {
    tail_bytes(record, bytes)
}

/// When a Claude usage limit resets: the last `resetsAt` in the transcript's tail, in seconds
/// (a milliseconds value is cut); 0 when none is recorded.
#[must_use]
pub fn claude_limit_reset(transcript: &Path) -> i64 {
    static RESETS: LazyLock<Regex> =
        LazyLock::new(|| re(r#""resetsAt"[[:space:]]*:[[:space:]]*([0-9]+)"#));
    let Some(lines) = tail_lines(transcript, CLAUDE_TAIL_LINES) else {
        return 0;
    };
    let last = lines
        .iter()
        .flat_map(|l| {
            RESETS
                .captures_iter(l)
                .map(|c| c[1].to_owned())
                .collect::<Vec<_>>()
        })
        .next_back()
        .unwrap_or_default();
    let n: i64 = last.parse().unwrap_or(0);
    if last.len() > 11 {
        n / 1000
    } else {
        n
    }
}

/// Whether the owner's Claude settings let Claude Code continue by itself after a usage limit:
/// `Some(false)` only where a settings file turns it off.
fn claude_auto_continue(project: &Path) -> Option<bool> {
    static KEY: LazyLock<Regex> =
        LazyLock::new(|| re(r#""autoContinueAtUsageLimit"[[:space:]]*:[[:space:]]*(true|false)"#));
    let user = crate::host_checks::claude_user_settings();
    for f in [
        project.join(".claude/settings.local.json"),
        project.join(".claude/settings.json"),
        user,
    ] {
        let Ok(text) = fs::read_to_string(&f) else {
            continue;
        };
        if let Some(c) = KEY.captures(&text) {
            return Some(&c[1] == "true");
        }
    }
    None
}

/// What a Claude conversation's ended turn waits on: `auto-continue` while Claude Code will
/// continue it after the reset, `idle` when nothing will, `silent` when the turn did not end at
/// a limit.
#[must_use]
pub fn claude_idle_action(transcript: &Path, project: &Path) -> &'static str {
    if !claude_limit_turn(transcript, true) {
        return "silent";
    }
    let reset = claude_limit_reset(transcript);
    let now = crate::clock::epoch_now();
    if claude_auto_continue(project) != Some(false) && reset > 0 && now < reset + 300 {
        "auto-continue"
    } else {
        "idle"
    }
}

/// A local wall-clock time as an epoch, refusing a time that does not exist locally.
fn local_epoch(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Option<i64> {
    chrono::Local
        .with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .map(|d| d.timestamp())
}

fn hour24(hour: &str, half: &str) -> Option<u32> {
    let h: u32 = hour.parse().ok().filter(|h| (1..=12).contains(h))?;
    Some(match (half, h) {
        ("am", 12) => 0,
        ("am", h) => h,
        ("pm", 12) => 12,
        ("pm", h) => h + 12,
        _ => return None,
    })
}

fn month_number(name: &str) -> Option<u32> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let short = name.get(..3)?;
    let full = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let i = MONTHS.iter().position(|m| *m == short)?;
    (name == MONTHS[i] || name == full[i])
        .then(|| u32::try_from(i + 1).ok())
        .flatten()
}

/// The reset a Codex limit message names: "try again at <Month> <day>, <year> <h:mm> <am|pm>",
/// or "try again at <h:mm> <am|pm>" read against `failed` (the next such time after it).
#[must_use]
pub fn codex_message_reset(text: &str, failed: i64) -> Option<i64> {
    static DATED: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r"try again at ([a-z]+) ([0-9]{1,2})(st|nd|rd|th), ([0-9]{4}) ([0-9]{1,2}):([0-9]{2}) ([ap]m)",
        )
    });
    static CLOCK: LazyLock<Regex> =
        LazyLock::new(|| re(r"try again at ([0-9]{1,2}):([0-9]{2}) ([ap]m)"));
    let lower = text.to_lowercase();
    if let Some(c) = DATED.captures(&lower) {
        let hour = hour24(&c[5], &c[7])?;
        let minute: u32 = c[6].parse().ok().filter(|m| *m <= 59)?;
        return local_epoch(
            c[4].parse().ok()?,
            month_number(&c[1])?,
            c[2].parse().ok()?,
            hour,
            minute,
        );
    }
    let c = CLOCK.captures(&lower)?;
    let hour = hour24(&c[1], &c[3])?;
    let minute: u32 = c[2].parse().ok().filter(|m| *m <= 59)?;
    let day = chrono::Local
        .timestamp_opt(failed, 0)
        .single()?
        .date_naive();
    let at = local_epoch(day.year(), day.month(), day.day(), hour, minute)?;
    let at = if at <= failed {
        let next = day.succ_opt()?;
        local_epoch(next.year(), next.month(), next.day(), hour, minute)?
    } else {
        at
    };
    (at > failed).then_some(at)
}

/// When a Codex usage limit resets, from the rollout: the error's own `resets_at`, else the
/// latest reset of a rate window the failed turn had used up, else the limit message's time.
#[must_use]
pub fn codex_limit_reset(rollout: &Path) -> i64 {
    use serde_json::Value;
    let Some(text) = tail_bytes(rollout, CODEX_TAIL_BYTES) else {
        return 0;
    };
    let epoch_ok = |v: i64| v > 0 && v <= 253_402_300_799;
    let at = |v: &Value, path: &[&str]| path.iter().try_fold(v, |acc, k| acc.get(*k)).cloned();
    let num = |v: Option<Value>| v.and_then(|x| x.as_i64());
    let (mut resets, mut started, mut turn) = (
        std::collections::BTreeMap::<String, i64>::new(),
        false,
        String::new(),
    );
    let (mut result, mut note) = (0_i64, String::new());
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("type").and_then(Value::as_str) != Some("event_msg") {
            continue;
        }
        let kind = at(&v, &["payload", "type"])
            .and_then(|t| t.as_str().map(str::to_owned))
            .unwrap_or_default();
        let turn_id = at(&v, &["payload", "turn_id"])
            .and_then(|t| t.as_str().map(str::to_owned))
            .unwrap_or_default();
        let same_turn = started && (turn.is_empty() || turn_id.is_empty() || turn_id == turn);
        match kind.as_str() {
            "task_started" => {
                resets.clear();
                started = true;
                turn = turn_id;
                result = 0;
                note.clear();
            }
            "token_count" if same_turn => {
                let bucket = at(&v, &["payload", "rate_limits", "limit_id"])
                    .and_then(|t| t.as_str().map(str::to_owned))
                    .filter(|b| !b.is_empty())
                    .unwrap_or_else(|| "codex".into());
                for slot in ["primary", "secondary"] {
                    let used = at(&v, &["payload", "rate_limits", slot, "used_percent"])
                        .and_then(|u| u.as_f64());
                    let reset = num(at(&v, &["payload", "rate_limits", slot, "resets_at"]));
                    if used.is_some_and(|u| u >= 100.0) {
                        resets.insert(format!("{bucket}/{slot}"), reset.unwrap_or(-1));
                    }
                }
            }
            "task_complete" => {
                result = 0;
                note.clear();
                let info = at(&v, &["payload", "error", "codex_error_info"])
                    .and_then(|t| t.as_str().map(str::to_owned));
                if info.as_deref() == Some("usage_limit_exceeded") {
                    let own =
                        num(at(&v, &["payload", "error", "resets_at"])).filter(|r| epoch_ok(*r));
                    if let Some(r) = own {
                        result = r;
                    } else if same_turn {
                        let failed =
                            num(at(&v, &["payload", "completed_at"])).filter(|f| epoch_ok(*f));
                        if let Some(failed) = failed {
                            if resets.values().all(|r| epoch_ok(*r)) {
                                result = resets
                                    .values()
                                    .copied()
                                    .filter(|r| *r >= failed)
                                    .max()
                                    .unwrap_or(0);
                            }
                        }
                    }
                    if result <= 0 {
                        note = at(&v, &["payload", "error", "message"])
                            .and_then(|m| m.as_str().map(str::to_owned))
                            .unwrap_or_default()
                            .replace(['\n', '\t', '\r'], " ");
                    }
                }
                started = false;
            }
            _ => {}
        }
    }
    if result > 0 {
        return result;
    }
    if note.trim().is_empty() {
        return 0;
    }
    let failed = codex_turn_error_at(rollout).unwrap_or(0);
    codex_message_reset(&note, failed).unwrap_or(0)
}

/// When the rollout's errored turn completed.
#[must_use]
pub fn codex_turn_error_at(rollout: &Path) -> Option<i64> {
    static DONE: LazyLock<Regex> = LazyLock::new(|| re(r#""payload":\{"type":"task_complete""#));
    static AT: LazyLock<Regex> = LazyLock::new(|| re(r#""completed_at":([0-9]+)"#));
    if codex_turn_error(rollout).is_empty() {
        return None;
    }
    let text = tail_bytes(rollout, CODEX_TAIL_BYTES)?;
    let line = text.lines().rfind(|l| DONE.is_match(l))?;
    AT.captures(line).and_then(|c| c[1].parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_codex_limit_message_names_its_reset() {
        let dated = codex_message_reset(
            "You've hit your usage limit. Try again at Dec 13th, 2026 3:05 PM.",
            0,
        );
        assert_eq!(dated, local_epoch(2026, 12, 13, 15, 5));
        let failed = local_epoch(2026, 12, 12, 23, 0).expect("a local time");
        let next_day = codex_message_reset("try again at 1:30 am", failed);
        assert_eq!(next_day, local_epoch(2026, 12, 13, 1, 30));
        assert_eq!(codex_message_reset("no time here", failed), None);
    }
}
