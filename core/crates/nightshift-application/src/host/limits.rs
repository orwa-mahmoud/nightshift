//! Whether a host's conversation turn ended at a usage limit with nothing continuing it since,
//! read from the host's own record of the turn.

use crate::system::fs;
use nightshift_domain::words::pattern;
use std::convert::Infallible;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use nightshift_domain::calendar::{civil_from_days, days_from_civil};
use regex::Regex;
use serde_json::Value;

use crate::kept::{look_again, Kept};
use crate::record::growing_file;
use crate::system::agent_records::{self, OpenRecord};
use crate::told_changes;

static USER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"[^\\]"type"[[:space:]]*:[[:space:]]*"user""#));
static ASSISTANT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"[^\\]"type"[[:space:]]*:[[:space:]]*"assistant""#));
static END_TURN: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"[^\\]"stop_reason"[[:space:]]*:[[:space:]]*"end_turn""#));
static META: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"[^\\]"isMeta"[[:space:]]*:[[:space:]]*true"#));
static SYSTEM: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"[^\\]"type"[[:space:]]*:[[:space:]]*"system""#));
static TOOL_USE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"[^\\]"tool_use_id""#));
static API_ERROR: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"[^\\]"isApiErrorMessage"[[:space:]]*:[[:space:]]*true"#));
/// A message Claude Code wrote itself in the assistant's place, not an answer of the model.
static SYNTHETIC: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"[^\\]"model"[[:space:]]*:[[:space:]]*"<synthetic>""#));
static USAGE_LIMIT: LazyLock<Regex> = LazyLock::new(|| pattern("usage[ _-]?limit"));
static RATE_LIMIT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"[^\\]"error"[[:space:]]*:[[:space:]]*"rate_limit""#));
static RESETS: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#""resetsAt"[[:space:]]*:[[:space:]]*([0-9]+)"#));
static TASK: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#""payload":\{"type":"task_(started|complete)""#));
static TURN_EDGE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#""payload":\{"type":"(task_started|task_complete|turn_aborted)""#));
static ERROR: LazyLock<Regex> = LazyLock::new(|| pattern(r#"[^\\]"error":\{"#));
static ERROR_INFO: LazyLock<Regex> = LazyLock::new(|| pattern(r#""codex_error_info":"([a-z_]+)""#));

/// The lines of a Claude transcript's tail the reader looks at.
const CLAUDE_TAIL_LINES: usize = 400;
/// The bytes of a Codex rollout's tail the reader looks at.
const CODEX_TAIL_BYTES: u64 = 1_048_576;

fn tail_lines(path: &Path, lines: usize) -> Option<Vec<String>> {
    if !agent_records::is_kept(path) {
        return None;
    }
    let mut tail: Vec<String> =
        growing_file::last_to_first(path, |all| all.take(lines).collect()).ok()?;
    tail.reverse();
    Some(tail)
}

/// The record at `path`, open, with how much it holds; `None` when it is no plain file.
fn opened(path: &Path) -> Option<(Box<dyn OpenRecord>, u64)> {
    if !agent_records::is_kept(path) {
        return None;
    }
    let mut file = agent_records::open(path).ok()?;
    let size = file.seek(SeekFrom::End(0)).ok()?;
    Some((file, size))
}

fn tail_bytes(path: &Path, bytes: u64) -> Option<String> {
    let (file, size) = opened(path)?;
    last_bytes(file, size, bytes)
}

/// The last `bytes` of `file`, which holds `size`.
fn last_bytes(mut file: Box<dyn OpenRecord>, size: u64, bytes: u64) -> Option<String> {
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
            mark = user_mark(line, mark);
        } else if mark == 0
            && SYSTEM.is_match(line)
            && line.contains("A hook blocked the turn from ending")
        {
            mark = 1;
        }
    }
    mark == 2 || (override_too && mark == 1)
}

/// The limit mark after a user line: 2 for the usage-limit note, unchanged for a Stop hook's
/// feedback or a tool result, 0 for anything else.
fn user_mark(line: &str, mark: u8) -> u8 {
    if META.is_match(line) {
        if line.contains("Usage limit reached") {
            return 2;
        }
        return if line.contains("Stop hook feedback") {
            mark
        } else {
            0
        };
    }
    if TOOL_USE.is_match(line) {
        mark
    } else {
        0
    }
}

/// The words of the last API error a Claude transcript records: the text its message carries;
/// `None` when it records none.
#[must_use]
pub fn claude_last_api_error(transcript: &Path) -> Option<String> {
    let lines = tail_lines(transcript, CLAUDE_TAIL_LINES)?;
    let line = lines.iter().rfind(|l| API_ERROR.is_match(l))?;
    let entry: serde_json::Value = serde_json::from_str(line).ok()?;
    let content = &entry["message"]["content"];
    let text = content.as_str().map(str::to_owned).or_else(|| {
        content.as_array().map(|parts| {
            parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
    })?;
    (!text.trim().is_empty()).then_some(text)
}

/// Whether a line of a Claude transcript is an answer of the model.
fn is_answer(line: &str) -> bool {
    ASSISTANT.is_match(line) && !API_ERROR.is_match(line) && !SYNTHETIC.is_match(line)
}

/// Whether a Claude transcript stands at a usage limit: its last API error says so, or is a refusal
/// that names when it resets, whatever the limit is called, and the model has not answered since.
#[must_use]
pub fn claude_api_usage_limited(transcript: &Path) -> bool {
    let Some(lines) = tail_lines(transcript, CLAUDE_TAIL_LINES) else {
        return false;
    };
    lines
        .iter()
        .rfind(|l| API_ERROR.is_match(l) || is_answer(l))
        .is_some_and(|l| {
            API_ERROR.is_match(l)
                && (USAGE_LIMIT.is_match(&l.to_lowercase())
                    || (RATE_LIMIT.is_match(l) && RESETS.is_match(l)))
        })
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

/// Whether the last turn of a Codex rollout is over, finished or cut off; `None` when the rollout
/// cannot be read or names no turn.
#[must_use]
pub fn codex_turn_over(rollout: &Path) -> Option<bool> {
    let text = tail_bytes(rollout, CODEX_TAIL_BYTES)?;
    let last = TURN_EDGE.captures_iter(&text).last()?;
    Some(&last[1] != "task_started")
}

/// When the last turn of a Codex rollout ended, in epoch seconds, when it came to its end without an
/// error; `None` while one runs, and for one that failed or was cut off.
#[must_use]
pub fn codex_turn_ended(rollout: &Path) -> Option<i64> {
    let text = tail_bytes(rollout, CODEX_TAIL_BYTES)?;
    let last = text.lines().rfind(|l| TURN_EDGE.is_match(l))?;
    let line: Value = serde_json::from_str(last).ok()?;
    let turn = &line["payload"];
    if turn["type"] != "task_complete" || !turn["error"].is_null() {
        return None;
    }
    turn["completed_at"].as_i64()
}

/// The turn that began in a Codex rollout past a place in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodexTurn {
    /// None began.
    Waited,
    /// One began, and its model has used no tool yet.
    Began,
    /// It used a tool.
    Works,
    /// It ended before it used one, with this error or an empty one.
    Ended(String),
}

/// What became of the turn that began past the first `from` bytes of a Codex rollout.
#[must_use]
pub fn codex_turn_since(rollout: &Path, from: u64) -> CodexTurn {
    static USED: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#""payload":\{"type":"(function|custom_tool)_call_output""#));
    let text = tail_of_lines_from(rollout, from, u64::MAX).unwrap_or_default();
    let began = |l: &&str| {
        TURN_EDGE
            .captures(l)
            .is_some_and(|c| &c[1] == "task_started")
    };
    let turn: Vec<&str> = text.lines().skip_while(|l| !began(l)).collect();
    if turn.is_empty() {
        CodexTurn::Waited
    } else if turn.iter().any(|l| USED.is_match(l)) {
        CodexTurn::Works
    } else if turn
        .iter()
        .rfind(|l| TURN_EDGE.is_match(l))
        .is_some_and(began)
    {
        CodexTurn::Began
    } else {
        CodexTurn::Ended(codex_turn_error(rollout))
    }
}

static TURN: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"[^\\]"type"[[:space:]]*:[[:space:]]*"(user|assistant)""#));
/// Whether the last user or assistant line of a Claude transcript's tail passes `test`.
fn claude_last_turn(transcript: &Path, lines: usize, test: &dyn Fn(&str) -> bool) -> bool {
    tail_lines(transcript, lines)
        .unwrap_or_default()
        .iter()
        .rfind(|l| TURN.is_match(l))
        .is_some_and(|l| test(l))
}

/// What Claude Code writes as the person's message when they press Esc.
const INTERRUPT: &str = "[Request interrupted by user";

/// Whether a line of a Claude transcript is the note of an Esc: a message of its own that opens with
/// it. A file the agent read or the summary of a compacted conversation may quote the same words.
fn is_interrupt(line: &str) -> bool {
    if !line.contains(INTERRUPT) {
        return false;
    }
    let Ok(entry) = serde_json::from_str::<Value>(line) else {
        return false;
    };
    if entry["type"] != "user" {
        return false;
    }
    let content = &entry["message"]["content"];
    let opens = |text: &Value| {
        text.as_str()
            .is_some_and(|t| t.trim_start().starts_with(INTERRUPT))
    };
    opens(content)
        || content
            .as_array()
            .is_some_and(|parts| parts.iter().any(|part| opens(&part["text"])))
}

/// The owner pressed Esc: the last turn of a Claude transcript is the owner's interrupt.
#[must_use]
pub fn claude_owner_paused(transcript: &Path) -> bool {
    claude_last_turn(transcript, 25, &is_interrupt)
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
    crate::host::usage::subagents(transcript)
        .iter()
        .filter(|agent| {
            fs::metadata(agent)
                .and_then(|m| m.modified())
                .is_ok_and(|at| at >= since)
        })
        .filter(|agent| !claude_subagent_finished(agent))
        .count()
}

/// Whether each subagent had finished when its transcript was last read, by that transcript.
static FINISHED: Kept<PathBuf, bool> = Kept::new();

/// A subagent's transcript ends in its final reply: its last assistant turn stopped at the end of
/// the turn, and nothing was handed to it after.
#[must_use]
pub fn claude_subagent_finished(agent: &Path) -> bool {
    if !told_changes::listens() {
        return ends_in_a_reply(agent);
    }
    // Nobody tells of a change to an agent's own files.
    look_again(agent);
    let Ok(finished) = FINISHED.or_read(
        agent.to_path_buf(),
        agent,
        |_| true,
        || Ok::<_, Infallible>(ends_in_a_reply(agent)),
    );
    finished
}

fn ends_in_a_reply(agent: &Path) -> bool {
    let Some(lines) = tail_lines(agent, CLAUDE_TAIL_LINES) else {
        return false;
    };
    lines
        .iter()
        .rev()
        .find(|l| ASSISTANT.is_match(l) || USER.is_match(l))
        .is_some_and(|l| ASSISTANT.is_match(l) && END_TURN.is_match(l))
}

/// Whether a Claude transcript ends where its turn did: at a finished reply, or at the API error
/// that ended it.
#[must_use]
pub fn claude_turn_over(transcript: &Path) -> bool {
    claude_subagent_finished(transcript) || claude_errored_tail(transcript)
}

/// The last `bytes` of a record, when it is a plain file.
#[must_use]
pub fn tail(record: &Path, bytes: u64) -> Option<String> {
    tail_bytes(record, bytes)
}

/// The same without the line the cut went through, for a record whose lines are read one by one.
#[must_use]
pub fn tail_of_lines(record: &Path, bytes: u64) -> Option<String> {
    tail_of_lines_from(record, 0, bytes)
}

/// The same of what was written past the first `from` bytes: what one launch printed into a file
/// that several append to. A file shorter than that was started anew, and counts from its start.
#[must_use]
pub fn tail_of_lines_from(record: &Path, from: u64, bytes: u64) -> Option<String> {
    let (file, size) = opened(record)?;
    let written = if from > size { size } else { size - from };
    let text = last_bytes(file, size, bytes.min(written))?;
    let cut = written > bytes;
    Some(match text.split_once('\n') {
        Some((_, whole)) if cut => whole.to_owned(),
        _ => text,
    })
}

/// When a Claude usage limit resets: the last `resetsAt` in the transcript's tail, in seconds
/// (a milliseconds value is cut); 0 when none is recorded.
#[must_use]
pub fn claude_limit_reset(transcript: &Path) -> i64 {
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
    static KEY: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r#""autoContinueAtUsageLimit"[[:space:]]*:[[:space:]]*(true|false)"#)
    });
    let user = crate::host::host_checks::claude_user_settings();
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
    let now = crate::system::clock::epoch_now();
    if claude_auto_continue(project) != Some(false) && reset > 0 && now < reset + 300 {
        "auto-continue"
    } else {
        "idle"
    }
}

/// A local wall-clock time as an epoch, refusing a day or an hour there is none of.
fn local_epoch(year: i64, month: i64, day: i64, hour: u32, minute: u32) -> Option<i64> {
    crate::system::clock::parse_local(&format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:00"
    ))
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

fn month_number(name: &str) -> Option<i64> {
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
        .then(|| i64::try_from(i + 1).ok())
        .flatten()
}

/// The reset a Codex limit message names: "try again at <Month> <day>, <year> <h:mm> <am|pm>",
/// or "try again at <h:mm> <am|pm>" read against `failed` (the next such time after it).
#[must_use]
pub fn codex_message_reset(text: &str, failed: i64) -> Option<i64> {
    static DATED: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"try again at ([a-z]+) ([0-9]{1,2})(st|nd|rd|th), ([0-9]{4}) ([0-9]{1,2}):([0-9]{2}) ([ap]m)",
        )
    });
    static CLOCK: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"try again at ([0-9]{1,2}):([0-9]{2}) ([ap]m)"));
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
    let (year, month, day) = crate::system::clock::local_date(failed)?;
    let at = local_epoch(year, month, day, hour, minute)?;
    let at = if at <= failed {
        let (year, month, day) = civil_from_days(days_from_civil(year, month, day) + 1);
        local_epoch(year, month, day, hour, minute)?
    } else {
        at
    };
    (at > failed).then_some(at)
}

/// When a Codex usage limit resets, from the rollout: the error's own `resets_at`, else the
/// latest reset of a rate window the failed turn had used up, else the limit message's time.
#[must_use]
pub fn codex_limit_reset(rollout: &Path) -> i64 {
    let Some(text) = tail_bytes(rollout, CODEX_TAIL_BYTES) else {
        return 0;
    };
    let mut limit = CodexLimit::default();
    for v in text
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|v| v.get("type").and_then(Value::as_str) == Some("event_msg"))
    {
        limit.read(&v);
    }
    if limit.result > 0 {
        return limit.result;
    }
    if limit.note.trim().is_empty() {
        return 0;
    }
    let failed = codex_turn_error_at(rollout).unwrap_or(0);
    codex_message_reset(&limit.note, failed).unwrap_or(0)
}

/// The last second a reset time may name: 9999-12-31T23:59:59Z.
const LAST_EPOCH: i64 = 253_402_300_799;

/// Whether `v` is a usable epoch second.
fn epoch_ok(v: i64) -> bool {
    v > 0 && v <= LAST_EPOCH
}

/// The value at `path` inside `v`.
fn json_at<'v>(v: &'v Value, path: &[&str]) -> Option<&'v Value> {
    path.iter().try_fold(v, |acc, k| acc.get(*k))
}

/// The text at `path` inside `v`, empty when it is absent or not text.
fn text_at(v: &Value, path: &[&str]) -> String {
    json_at(v, path)
        .and_then(Value::as_str)
        .map_or_else(String::new, str::to_owned)
}

/// What a Codex rollout's events, read in order, say about the usage limit of its last turn.
#[derive(Default)]
struct CodexLimit {
    /// The reset of each rate window the current turn used up, `-1` when it names none.
    resets: std::collections::BTreeMap<String, i64>,
    started: bool,
    turn: String,
    /// The reset the last completed turn's limit gives, 0 when it gives none.
    result: i64,
    /// The last completed turn's limit message, when no reset came of it.
    note: String,
}

impl CodexLimit {
    /// One `event_msg` event.
    fn read(&mut self, v: &Value) {
        let kind = text_at(v, &["payload", "type"]);
        let turn_id = text_at(v, &["payload", "turn_id"]);
        let same_turn =
            self.started && (self.turn.is_empty() || turn_id.is_empty() || turn_id == self.turn);
        match kind.as_str() {
            "task_started" => {
                *self = Self {
                    started: true,
                    turn: turn_id,
                    ..Self::default()
                };
            }
            "token_count" if same_turn => self.used_up(v),
            "task_complete" => {
                self.complete(v, same_turn);
                self.started = false;
            }
            _ => {}
        }
    }

    /// The rate windows a token count shows used up, each with its reset.
    fn used_up(&mut self, v: &Value) {
        let bucket = Some(text_at(v, &["payload", "rate_limits", "limit_id"]))
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| "codex".into());
        for slot in ["primary", "secondary"] {
            let used = json_at(v, &["payload", "rate_limits", slot, "used_percent"])
                .and_then(Value::as_f64);
            let reset =
                json_at(v, &["payload", "rate_limits", slot, "resets_at"]).and_then(Value::as_i64);
            if used.is_some_and(|u| u >= 100.0) {
                self.resets
                    .insert(format!("{bucket}/{slot}"), reset.unwrap_or(-1));
            }
        }
    }

    /// A completed turn: when it failed on the usage limit, the error's own reset, else the
    /// latest reset of a window the same turn used up, else its message.
    fn complete(&mut self, v: &Value, same_turn: bool) {
        self.result = 0;
        self.note.clear();
        if text_at(v, &["payload", "error", "codex_error_info"]) != "usage_limit_exceeded" {
            return;
        }
        let own = json_at(v, &["payload", "error", "resets_at"])
            .and_then(Value::as_i64)
            .filter(|r| epoch_ok(*r));
        self.result = match own {
            Some(r) => r,
            None if same_turn => self.window_reset(v),
            None => 0,
        };
        if self.result <= 0 {
            self.note =
                text_at(v, &["payload", "error", "message"]).replace(['\n', '\t', '\r'], " ");
        }
    }

    /// The latest reset of a used-up window at or after the turn failed; 0 when the failure time
    /// or any window's reset is unknown.
    fn window_reset(&self, v: &Value) -> i64 {
        let Some(failed) = json_at(v, &["payload", "completed_at"])
            .and_then(Value::as_i64)
            .filter(|f| epoch_ok(*f))
        else {
            return 0;
        };
        if !self.resets.values().all(|r| epoch_ok(*r)) {
            return 0;
        }
        self.resets
            .values()
            .copied()
            .filter(|r| *r >= failed)
            .max()
            .unwrap_or(0)
    }
}

/// When the rollout's errored turn completed.
#[must_use]
pub fn codex_turn_error_at(rollout: &Path) -> Option<i64> {
    static DONE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#""payload":\{"type":"task_complete""#));
    static AT: LazyLock<Regex> = LazyLock::new(|| pattern(r#""completed_at":([0-9]+)"#));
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

    /// What `test` says of a Claude transcript of `lines`.
    fn of_transcript(name: &str, lines: &[&str], test: impl Fn(&Path) -> bool) -> bool {
        let file = std::env::temp_dir().join(format!("ns-limits-{name}-{}", std::process::id()));
        fs::write(&file, lines.join("\n") + "\n").expect("the transcript is written");
        let said = test(&file);
        fs::remove_file(&file).expect("the transcript is removed");
        said
    }

    const LIMIT: &str = r#"{"type":"assistant","isApiErrorMessage":true,"error":"rate_limit","message":{"model":"<synthetic>","content":[{"type":"text","text":"You've hit your session limit"}]},"quotaLimits":{"resetsAt":1797724800}}"#;
    const HOOK: &str =
        r#"{"type":"user","isMeta":true,"message":{"content":"Stop hook feedback: DO NOT STOP"}}"#;
    const ANSWER: &str = r#"{"type":"assistant","message":{"model":"claude-opus-5-6","stop_reason":"end_turn","content":[{"type":"text","text":"Done."}]}}"#;
    const NO_ANSWER: &str = r#"{"type":"assistant","message":{"model":"<synthetic>","content":[{"type":"text","text":"No response requested."}]}}"#;

    #[test]
    fn a_usage_limit_is_over_once_the_model_answers_again() {
        for (name, lines, limited) in [
            ("at", &[ANSWER, LIMIT][..], true),
            ("held", &[LIMIT, HOOK], true),
            ("resumed", &[LIMIT, NO_ANSWER], true),
            ("answered", &[LIMIT, HOOK, ANSWER], false),
        ] {
            let said = of_transcript(name, lines, claude_api_usage_limited);
            assert_eq!(said, limited, "{name}");
        }
    }

    #[test]
    fn only_the_persons_own_interrupt_is_an_esc() {
        for (name, last, paused) in [
            (
                "esc",
                r#"{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]}}"#,
                true,
            ),
            (
                "file",
                r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"l.contains(\"[Request interrupted by user]\")"}]}}"#,
                false,
            ),
            (
                "summary",
                r#"{"type":"user","isCompactSummary":true,"message":{"content":"This session is being continued. Earlier: [Request interrupted by user]"}}"#,
                false,
            ),
            (
                "reply",
                r#"{"type":"assistant","message":{"content":[{"type":"text","text":"[Request interrupted by user] is what Esc writes."}]}}"#,
                false,
            ),
        ] {
            let said = of_transcript(name, &[ANSWER, last], claude_owner_paused);
            assert_eq!(said, paused, "{name}");
        }
    }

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
