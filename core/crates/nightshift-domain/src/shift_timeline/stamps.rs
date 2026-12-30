//! The times a shift's records are written with, read as one kind and written as another.

use std::sync::LazyLock;

use regex::Regex;

use super::sources::EPOCH_RANGE;
use crate::calendar::{civil_from_days, days_from_civil, month_days};

const CLOCK: &str = r"([0-9]{4})-([0-9]{2})-([0-9]{2})[ T]([0-9]{2}):([0-9]{2})(?::([0-9]{2}))?";

const OFFSET: &str = r"\s+(?:\(UTC([+-])([0-9]{2}):([0-9]{2})\)|([+-])([0-9]{2})([0-9]{2}))";

static STAMP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{CLOCK}{OFFSET}$")).expect("compiles"));

static STAMP_IN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("{CLOCK}{OFFSET}")).expect("compiles"));

pub(super) fn epoch(value: Option<&str>) -> Option<i64> {
    let v = value?;
    if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    v.parse().ok().filter(|n| EPOCH_RANGE.contains(n))
}

/// A recorded local time and its offset, as an epoch and the offset in minutes.
fn stamp_parts(found: &regex::Captures) -> Option<(i64, i64)> {
    let field = |at: usize| found.get(at).and_then(|m| m.as_str().parse::<i64>().ok());
    let (year, month, day) = (field(1)?, field(2)?, field(3)?);
    let (hour, minute) = (field(4)?, field(5)?);
    let second = found.get(6).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let sign = found.get(7).or_else(|| found.get(10))?.as_str();
    let offset_hours = field(8).or_else(|| field(11))?;
    let offset_minutes = field(9).or_else(|| field(12))?;
    let real = (1..=12).contains(&month)
        && (1..=month_days(year, month)).contains(&day)
        && hour <= 23
        && minute <= 59
        && second <= 59
        && offset_hours <= 14
        && offset_minutes <= 59;
    if !real {
        return None;
    }
    let offset = if sign == "-" { -1 } else { 1 } * (offset_hours * 60 + offset_minutes);
    let local = days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second;
    Some((local - offset * 60, offset))
}

pub(super) fn stamp(value: &str) -> Option<(i64, i64)> {
    stamp_parts(&STAMP.captures(value.trim())?)
}

/// The moment a runtime record's own stamp names, however it writes the offset, as a UNIX epoch.
#[must_use]
pub fn instant(value: &str) -> Option<i64> {
    stamp(value).map(|(at, _)| at)
}

pub(super) fn stamp_in(value: &str) -> Option<(i64, i64)> {
    stamp_parts(&STAMP_IN.captures(value)?)
}

/// `2026-11-18T06:00:00+04:00`: the moment `epoch` in the offset it was recorded at, in minutes.
#[must_use]
pub fn format_at(epoch: i64, offset: i64) -> String {
    let local = epoch + offset * 60;
    let (y, m, d) = civil_from_days(local.div_euclid(86_400));
    let secs = local.rem_euclid(86_400);
    let sign = if offset < 0 { '-' } else { '+' };
    let abs = offset.abs();
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}{sign}{:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60,
        abs / 60,
        abs % 60
    )
}
