//! One pass over a transcript's lines: where to cut it at a moment, its latest stamp, and the
//! usage-limit pauses it shows. A line's time is its last `"timestamp":"…Z"`, read as UTC; a
//! stamp that is not a real moment is no stamp.

use std::sync::LazyLock;

use regex::Regex;

static STAMP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""timestamp":"[0-9-]*T[0-9:]*[.0-9]*Z""#).expect("compiles"));
static ISO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""timestamp":"([0-9-]*T[0-9:]*)"#).expect("compiles"));
static SHAPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}$").expect("compiles")
});
static COMPLETED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""completed_at":([0-9]+)"#).expect("compiles"));

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    }
}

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
pub fn cut(text: &str, bound: i64) -> usize {
    let (mut last, mut past) = (0, false);
    for (n, line) in text.split_terminator('\n').enumerate() {
        match line_epoch(line) {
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
pub fn last(text: &str) -> Option<i64> {
    text.split_terminator('\n').filter_map(line_epoch).max()
}

/// One `failed\tnext` line per usage-limit pause, `next` empty when the transcript never shows the
/// following turn. A Codex rollout (`rollout`) fails on its limit error and resumes at the next
/// task; a Claude Code transcript fails on its limit note and resumes at the next real user turn.
#[must_use]
pub fn intervals(text: &str, kind: &str) -> String {
    let mut pauses: Vec<(String, String)> = Vec::new();
    let mut failed: Option<String> = None;
    for line in text.split_terminator('\n') {
        let mut at = line_epoch(line).map(|e| e.to_string());
        if kind == "rollout" {
            if failed.is_some() && line.contains("\"type\":\"task_started\"") {
                if let (Some(f), Some(a)) = (&failed, &at) {
                    pauses.push((f.clone(), a.clone()));
                }
                failed = None;
                continue;
            }
            if line.contains("usage_limit_exceeded") {
                if at.is_none() {
                    at = COMPLETED.captures(line).map(|c| c[1].to_owned());
                }
                let Some(a) = at else { continue };
                if let Some(f) = failed.replace(a) {
                    pauses.push((f, String::new()));
                }
            }
            continue;
        }
        let user_turn = line.contains("\"type\":\"user\"")
            && !line.contains("\"isMeta\":true")
            && !line.contains("\"tool_use_id\"")
            && !line.contains("Usage limit reached");
        if user_turn {
            if let Some(f) = failed.take() {
                if let Some(a) = &at {
                    pauses.push((f.clone(), a.clone()));
                }
            }
        }
        if line.contains("Usage limit reached") && line.contains("\"isMeta\":true") {
            if let Some(a) = at {
                if let Some(f) = failed.replace(a) {
                    pauses.push((f, String::new()));
                }
            }
        }
    }
    if let Some(f) = failed {
        pauses.push((f, String::new()));
    }
    pauses
        .iter()
        .fold(String::new(), |out, (f, a)| out + f + "\t" + a + "\n")
}
