//! The proleptic Gregorian calendar as day counts from 1970-01-01, the arithmetic behind every
//! moment the records write as a date and a time.

use std::time::{SystemTime, UNIX_EPOCH};

/// The days from 1970-01-01 to `y-m-d`.
#[must_use]
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date `days` after 1970-01-01, as year, month and day.
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The days in month `m` of year `y`; 0 for a month that is not one.
#[must_use]
pub fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    }
}

/// A system time in whole seconds since 1970-01-01; `None` before it.
#[must_use]
pub fn epoch_of(time: SystemTime) -> Option<i64> {
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

/// The epoch `epoch` as a UTC moment to the second, `2026-12-01T07:30:00Z`.
#[must_use]
pub fn utc_text(epoch: i64) -> String {
    let (y, m, d) = civil_from_days(epoch.div_euclid(86_400));
    let s = epoch.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        (s % 3600) / 60,
        s % 60
    )
}

/// The epoch of a UTC moment, `2026-12-01T07:30:00Z` or with milliseconds,
/// `2026-12-01T07:30:00.000Z`; `None` for any other text or a moment that is not on the calendar.
#[must_use]
pub fn utc_epoch(text: &str) -> Option<i64> {
    let bare = text.strip_suffix('Z')?;
    let (whole, fraction) = bare.split_at_checked(19)?;
    let fraction_ok = fraction.is_empty()
        || fraction
            .strip_prefix('.')
            .is_some_and(crate::words::is_digits);
    fraction_ok
        .then(|| crate::usage_scan::epoch_of(whole))
        .flatten()
}

/// The weekday of the date `days` after 1970-01-01: 0 for Monday through 6 for Sunday.
#[must_use]
pub fn weekday(days: i64) -> i64 {
    // 1970-01-01 was a Thursday.
    (days + 3).rem_euclid(7)
}

#[cfg(test)]
mod tests {
    use super::{civil_from_days, days_from_civil, utc_epoch, utc_text, weekday};

    #[test]
    fn a_utc_moment_reads_back_to_its_text() {
        let at = utc_epoch("2026-12-01T07:30:00Z").expect("a moment");
        assert_eq!(utc_text(at), "2026-12-01T07:30:00Z");
        assert_eq!(utc_epoch("2026-12-01T07:30:00.250Z"), Some(at));
        for wrong in [
            "2026-12-01T07:30:00",
            "2026-12-01T07:30:00.Z",
            "2026-02-30T00:00:00Z",
            "soon",
        ] {
            assert_eq!(utc_epoch(wrong), None, "{wrong}");
        }
        assert_eq!(weekday(days_from_civil(2026, 12, 13)), 6);
    }

    #[test]
    fn days_and_dates_are_one_mapping() {
        for (y, m, d) in [
            (1970, 1, 1),
            (2000, 2, 29),
            (2026, 12, 12),
            (1969, 12, 31),
            (2100, 3, 1),
        ] {
            assert_eq!(civil_from_days(days_from_civil(y, m, d)), (y, m, d));
        }
        assert_eq!(days_from_civil(1970, 1, 2), 1);
    }
}
