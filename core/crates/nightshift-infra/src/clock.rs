//! Times as a person at this computer reads them: local date and time with the computer's own UTC
//! offset, `2026-10-08 07:12 (UTC+04:00)`. Fields a program reads back keep UTC epochs.

use chrono::{DateTime, Local, TimeZone};

/// Whether a time is written to the minute or to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precision {
    Minute,
    Second,
}

fn render(moment: &DateTime<Local>, precision: Precision) -> String {
    let stamp = match precision {
        Precision::Minute => moment.format("%Y-%m-%d %H:%M"),
        Precision::Second => moment.format("%Y-%m-%d %H:%M:%S"),
    };
    let offset = moment.format("%:z");
    format!("{stamp} (UTC{offset})")
}

/// The UNIX epoch `seconds` in local time, or `None` when it is not a representable moment.
#[must_use]
pub fn local_time(seconds: i64, precision: Precision) -> Option<String> {
    Local
        .timestamp_opt(seconds, 0)
        .single()
        .map(|m| render(&m, precision))
}

/// The local date of the UNIX epoch `seconds`, `YYYY-MM-DD`, or `None` when it is not a
/// representable moment.
#[must_use]
pub fn local_day(seconds: i64) -> Option<String> {
    Local
        .timestamp_opt(seconds, 0)
        .single()
        .map(|m| m.format("%Y-%m-%d").to_string())
}

/// The next local moment at `hour:minute`, today when it is still ahead, as
/// `YYYY-MM-DDTHH:MM:SS`; `None` for a time that is not on the clock.
#[must_use]
pub fn next_local(hour: u32, minute: u32) -> Option<String> {
    let now = Local::now();
    let today = now.date_naive().and_hms_opt(hour, minute, 0)?;
    let at = if today > now.naive_local() {
        today
    } else {
        today + chrono::Duration::days(1)
    };
    Some(at.format("%Y-%m-%dT%H:%M:%S").to_string())
}

/// Now, in local time.
#[must_use]
pub fn local_now(precision: Precision) -> String {
    render(&Local::now(), precision)
}

/// Now, in local time without its offset, `2026-12-12 09:37:55`: what a marker that a person
/// reads beside the shift log says.
#[must_use]
pub fn plain_now() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// A local `YYYY-MM-DDTHH:MM:SS` time as a UNIX epoch, the form a hand-written deadline takes.
#[must_use]
pub fn parse_local(text: &str) -> Option<i64> {
    chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
        .ok()?
        .and_local_timezone(Local)
        .single()
        .map(|d| d.timestamp())
}

/// Now, as a UNIX epoch.
#[must_use]
pub fn epoch_now() -> i64 {
    Local::now().timestamp()
}

/// Today's local date, `YYYY-MM-DD`.
#[must_use]
pub fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

/// The local time as a file name takes it, `2026-12-12T093755`.
#[must_use]
pub fn file_stamp() -> String {
    Local::now().format("%Y-%m-%dT%H%M%S").to_string()
}

/// The UTC time as a compact stamp, `20261212T093755Z`: what names a set-aside reading or a
/// support bundle.
#[must_use]
pub fn utc_stamp() -> String {
    chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string()
}

/// Now in UTC to the second, `2026-12-12T08:00:00Z`: when a scheduled run started or ended.
#[must_use]
pub fn utc_moment() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// The UTC moment to the millisecond, `2026-12-06T05:00:00.000Z`: how the app stamps a chat's
/// events and transcript.
#[must_use]
pub fn utc_millis() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

/// The local time with its numeric offset, `2026-12-12 09:37:55 +0400`: when a worker ended.
#[must_use]
pub fn offset_stamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S %z").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_time_carries_its_offset() {
        let text = local_time(0, Precision::Second).expect("the epoch is a moment");
        assert!(text.contains(" (UTC") && text.ends_with(')'), "{text}");
        assert_eq!(text.len(), "1970-01-01 00:00:00 (UTC+00:00)".len());
    }
}
