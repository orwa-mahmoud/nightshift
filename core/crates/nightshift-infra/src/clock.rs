//! Times as a person at this computer reads them: local date and time with the computer's own UTC
//! offset, `2026-10-08 07:12 (UTC+04:00)`. Fields a program reads back keep UTC epochs.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local, TimeZone};

/// A UTC moment to the second, `2026-12-12T08:00:00Z`.
const UTC_MOMENT: &str = "%Y-%m-%dT%H:%M:%SZ";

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
        .ok()
        .and_then(local_epoch)
}

/// The local wall-clock time `at` as a UNIX epoch. On a day the clock changes, the first of an hour
/// it shows twice, and for a time it skips the moment as far past the change.
#[must_use]
pub fn local_epoch(at: chrono::NaiveDateTime) -> Option<i64> {
    let on_the_clock = |at: chrono::NaiveDateTime| {
        at.and_local_timezone(Local)
            .earliest()
            .map(|moment| moment.timestamp())
    };
    let hour = chrono::Duration::hours(1);
    on_the_clock(at).or_else(|| Some(on_the_clock(at - hour)? + hour.num_seconds()))
}

/// A moment a person names, as a UNIX epoch: whole seconds, an ISO time with its offset or `Z`, or
/// one on this computer's clock, with or without its seconds.
///
/// # Errors
/// What `text` is instead, or the local time that the clock skips or shows twice that day.
pub fn parse_moment(text: &str) -> Result<i64, String> {
    let text = text.trim();
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        return text
            .parse()
            .map_err(|_| format!("{text} is past the last date the clock can hold"));
    }
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        return Ok(at.timestamp());
    }
    let local = ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"]
        .into_iter()
        .find_map(|form| chrono::NaiveDateTime::parse_from_str(text, form).ok())
        .ok_or_else(|| {
            format!("\"{text}\" is not a time: write it as 2026-12-20T18:00, with an offset such as +04:00 for another zone, or as a UNIX epoch")
        })?;
    local
        .and_local_timezone(Local)
        .single()
        .map(|at| at.timestamp())
        .ok_or_else(|| format!("the clock here skips {text} or shows it twice that day; add the offset, as in +04:00"))
}

/// When a record says a thing happened, as a UNIX epoch: its full stamp, a moment as
/// [`parse_moment`] reads one, or a day alone, which counts from its start. `None` for other text.
#[must_use]
pub fn recorded_at(stamp: &str) -> Option<i64> {
    nightshift_domain::scheduled::parse_stamp(stamp)
        .or_else(|| parse_moment(stamp).ok())
        .or_else(|| parse_moment(&format!("{stamp}T00:00")).ok())
}

/// The moment `at` as someone who wrote at `from` would name it, on this computer's clock.
#[must_use]
pub fn moment_after(from: i64, at: i64) -> Option<nightshift_domain::owner_words::Moment> {
    const DAY: i64 = 24 * 60 * 60;
    let local = |epoch| Local.timestamp_opt(epoch, 0).single();
    let meant = local(at)?;
    Some(nightshift_domain::owner_words::Moment {
        hour: chrono::Timelike::hour(&meant),
        minute: chrono::Timelike::minute(&meant),
        soon: (0..=DAY).contains(&(at - from)),
    })
}

/// Now, as a UNIX epoch.
#[must_use]
pub fn epoch_now() -> i64 {
    Local::now().timestamp()
}

/// How many seconds ago `at` was. A moment ahead of the clock was written before the clock was set
/// back, so it is as old as it is ahead, never new until the clock reaches it.
#[must_use]
pub fn seconds_since(at: i64) -> i64 {
    epoch_now().saturating_sub(at).saturating_abs()
}

/// Now, in milliseconds since 1970.
#[must_use]
pub fn epoch_millis() -> i64 {
    Local::now().timestamp_millis()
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
    chrono::Utc::now().format(UTC_MOMENT).to_string()
}

/// The UNIX epoch `seconds` as [`utc_moment`] writes it, or `None` when it is not a representable
/// moment.
#[must_use]
pub fn utc_moment_at(seconds: i64) -> Option<String> {
    DateTime::from_timestamp(seconds, 0).map(|m| m.format(UTC_MOMENT).to_string())
}

/// A file's time as a UNIX epoch; `None` for one before 1970.
#[must_use]
pub fn epoch_of(time: SystemTime) -> Option<i64> {
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

/// When `file` last changed, as a UNIX epoch; `None` when its folder does not say.
#[must_use]
pub fn changed_at(file: &Path) -> Option<i64> {
    epoch_of(std::fs::metadata(file).ok()?.modified().ok()?)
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
    fn a_moment_is_an_epoch_an_iso_time_or_a_local_one() {
        assert_eq!(parse_moment("1797724800"), Ok(1_797_724_800));
        assert_eq!(parse_moment("1970-01-01T01:00:00+01:00"), Ok(0));
        assert_eq!(parse_moment("1970-01-01T00:00:10Z"), Ok(10));
        assert_eq!(
            parse_moment("2026-12-20T18:00").ok(),
            parse_local("2026-12-20T18:00:00")
        );
        for wrong in ["", "tomorrow", "12", "2026-13-01T00:00", "-5"] {
            assert_eq!(parse_moment(wrong).is_ok(), wrong == "12", "{wrong}");
        }
    }

    #[test]
    fn a_recorded_day_counts_from_its_start() {
        assert_eq!(
            recorded_at("2026-01-05"),
            parse_local("2026-01-05T00:00:00")
        );
        assert_eq!(recorded_at("1970-01-01 01:00 (UTC+01:00)"), Some(0));
        assert_eq!(recorded_at(""), None);
        assert_eq!(recorded_at("last week"), None);
    }

    #[test]
    fn a_local_time_carries_its_offset() {
        let text = local_time(0, Precision::Second).expect("the epoch is a moment");
        assert!(text.contains(" (UTC") && text.ends_with(')'), "{text}");
        assert_eq!(text.len(), "1970-01-01 00:00:00 (UTC+00:00)".len());
    }
}
