//! One pass over a transcript's lines: where to cut it at a moment, its latest stamp, and the
//! usage-limit pauses it shows. A line's time is its last `"timestamp":"…Z"`, read as UTC; a
//! stamp that is not a real moment is no stamp.

use std::sync::LazyLock;

use regex::Regex;

use crate::calendar::{days_from_civil, month_days};

static STAMP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""timestamp":"[0-9-]*T[0-9:]*[.0-9]*Z""#).expect("compiles"));
static ISO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""timestamp":"([0-9-]*T[0-9:]*)"#).expect("compiles"));
static SHAPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}$").expect("compiles")
});
static COMPLETED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""completed_at":([0-9]+)"#).expect("compiles"));

/// The epoch of `YYYY-MM-DDTHH:MM:SS` in UTC, or `None` when it is not a real moment.
#[must_use]
pub fn epoch_of(iso: &str) -> Option<i64> {
    if !SHAPE.is_match(iso) {
        return None;
    }
    let part = |a: usize, b: usize| iso[a..b].parse::<i64>().unwrap_or(0);
    let (y, mo, d, h, mi, s) = (
        part(0, 4),
        part(5, 7),
        part(8, 10),
        part(11, 13),
        part(14, 16),
        part(17, 19),
    );
    if !(1..=12).contains(&mo) || d < 1 || d > month_days(y, mo) || h > 23 || mi > 59 || s > 59 {
        return None;
    }
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3_600 + mi * 60 + s)
}

/// The time of a transcript line: its last timestamp.
#[must_use]
pub fn line_epoch(line: &str) -> Option<i64> {
    let last = STAMP.find_iter(line).last()?.as_str();
    epoch_of(ISO.captures(last)?.get(1)?.as_str())
}

/// The 1-based index of the last line not past `bound`. A line with no stamp stays with the lines
/// before it until a later line is past the bound; 0 when every stamped line is past it.
#[must_use]
pub fn cut(lines: impl IntoIterator<Item = impl AsRef<str>>, bound: i64) -> usize {
    let (mut last, mut past) = (0, false);
    for (n, line) in lines.into_iter().enumerate() {
        match line_epoch(line.as_ref()) {
            None if !past => last = n + 1,
            None => {}
            Some(e) if e <= bound => last = n + 1,
            Some(_) => past = true,
        }
    }
    last
}

/// The latest stamp the transcript carries.
#[must_use]
pub fn last(lines: impl IntoIterator<Item = impl AsRef<str>>) -> Option<i64> {
    lines
        .into_iter()
        .filter_map(|line| line_epoch(line.as_ref()))
        .max()
}

/// Whether an assistant line is the usage-limit error rather than a reply.
fn limit_reply(line: &str) -> bool {
    line.contains("Usage limit reached")
        || line.contains("usage_limit_reached")
        || line.contains("\"error\":\"rate_limit\"")
}

/// One `failed\tnext` line per usage-limit pause, `next` empty when the transcript never shows the
/// following turn. A Codex rollout (`rollout`) fails on its limit error and resumes at the next
/// task; a Claude Code transcript fails on its limit note and resumes at the next real user turn.
#[must_use]
pub fn intervals(lines: impl IntoIterator<Item = impl AsRef<str>>, kind: &str) -> String {
    let mut scan = PauseScan::default();
    for line in lines {
        let line = line.as_ref();
        let at = line_epoch(line).map(|e| e.to_string());
        if kind == "rollout" {
            scan.rollout_line(line, at);
        } else {
            scan.transcript_line(line, at);
        }
    }
    if let Some(f) = scan.failed {
        scan.pauses.push((f, String::new()));
    }
    scan.pauses
        .iter()
        .fold(String::new(), |out, (f, a)| out + f + "\t" + a + "\n")
}

/// The pauses found so far, the failure still open, and the turn that tried to resume it.
#[derive(Default)]
struct PauseScan {
    pauses: Vec<(String, String)>,
    failed: Option<String>,
    tried: Option<String>,
}

impl PauseScan {
    /// A failure at `at`; one already open is a pause that never resumed.
    fn fail(&mut self, at: String) {
        if let Some(f) = self.failed.replace(at) {
            self.pauses.push((f, String::new()));
        }
    }

    /// A Codex rollout line: the limit error fails, the next task resumes.
    fn rollout_line(&mut self, line: &str, at: Option<String>) {
        if self.failed.is_some() && line.contains("\"type\":\"task_started\"") {
            if let (Some(f), Some(a)) = (self.failed.take(), at) {
                self.pauses.push((f, a));
            }
            return;
        }
        if !line.contains("usage_limit_exceeded") {
            return;
        }
        if let Some(a) = at.or_else(|| COMPLETED.captures(line).map(|c| c[1].to_owned())) {
            self.fail(a);
        }
    }

    /// A Claude Code transcript line: the limit note fails, a real user turn that gets a reply
    /// resumes.
    fn transcript_line(&mut self, line: &str, at: Option<String>) {
        // A turn ends the pause only once it gets a real reply: a revival the limit answers
        // leaves the pause open.
        if self.failed.is_some() && user_turn(line) {
            if let Some(a) = &at {
                self.tried.get_or_insert_with(|| a.clone());
            }
        }
        if self.limit_answers(line) {
            return;
        }
        if line.contains("Usage limit reached") && line.contains("\"isMeta\":true") {
            if let Some(a) = at {
                self.fail(a);
            }
        }
    }

    /// An assistant reply to a resuming turn: a real reply closes the pause; whether it was the
    /// limit error instead, which leaves the pause open.
    fn limit_answers(&mut self, line: &str) -> bool {
        if !line.contains("\"type\":\"assistant\"") {
            return false;
        }
        let Some(t) = self.tried.take() else {
            return false;
        };
        if limit_reply(line) {
            return true;
        }
        if let Some(f) = self.failed.take() {
            self.pauses.push((f, t));
        }
        false
    }
}

/// Whether a transcript line is a real user turn, not a meta note, a tool result or the limit.
fn user_turn(line: &str) -> bool {
    line.contains("\"type\":\"user\"")
        && !line.contains("\"isMeta\":true")
        && !line.contains("\"tool_use_id\"")
        && !line.contains("Usage limit reached")
}

#[cfg(test)]
mod tests {
    use super::{intervals, line_epoch};

    fn at(stamp: &str) -> String {
        line_epoch(&format!("{{\"timestamp\":\"{stamp}Z\"}}"))
            .expect("a stamp")
            .to_string()
    }

    #[test]
    fn a_revival_the_limit_answers_leaves_the_pause_open() {
        let transcript = [
            r#"{"type":"user","isMeta":true,"message":"Usage limit reached","timestamp":"2026-12-12T02:14:33Z"}"#,
            r#"{"type":"user","message":"Continue the shift","timestamp":"2026-12-12T02:36:16Z"}"#,
            r#"{"type":"assistant","isApiErrorMessage":true,"message":"Usage limit reached","timestamp":"2026-12-12T02:36:17Z"}"#,
            r#"{"type":"user","message":"Continue the shift","timestamp":"2026-12-12T03:47:06Z"}"#,
            r#"{"type":"assistant","message":"Picking up item 1","timestamp":"2026-12-12T03:47:10Z"}"#,
        ];
        assert_eq!(
            intervals(transcript, "transcript"),
            format!(
                "{}\t{}\n",
                at("2026-12-12T02:14:33"),
                at("2026-12-12T03:47:06")
            )
        );
    }
}
