//! Time zones for schedules: an IANA zone by name, from the database built into the core so every
//! platform reads the same rules, or the computer's own zone.

use chrono::{Datelike, LocalResult, NaiveDate, Offset, TimeZone, Timelike};
use chrono_tz::{Tz, TZ_VARIANTS};
use nightshift_domain::fits::ZONE;
use nightshift_domain::scheduled::{Wall, Zone};

/// How far before a skipped time to read the offset the clocks had before they jumped.
const BEFORE_A_GAP: i64 = 12 * 3600;

struct Clock<Z: TimeZone>(Z);

/// An instant as a UTC date and time; an epoch past the calendar's range reads as its edge.
fn utc(epoch: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp(epoch, 0)
        .unwrap_or(if epoch < 0 {
            chrono::DateTime::<chrono::Utc>::MIN_UTC
        } else {
            chrono::DateTime::<chrono::Utc>::MAX_UTC
        })
        .naive_utc()
}

impl<Z: TimeZone> Clock<Z> {
    fn offset_at(&self, epoch: i64) -> i64 {
        i64::from(
            self.0
                .offset_from_utc_datetime(&utc(epoch))
                .fix()
                .local_minus_utc(),
        )
    }
}

impl<Z: TimeZone> Zone for Clock<Z> {
    fn wall(&self, epoch: i64) -> Wall {
        let at = self.0.from_utc_datetime(&utc(epoch));
        Wall {
            year: i64::from(at.year()),
            month: i64::from(at.month()),
            day: i64::from(at.day()),
            hour: i64::from(at.hour()),
            minute: i64::from(at.minute()),
        }
    }

    fn instant(&self, w: Wall) -> i64 {
        let naive = u32::try_from(w.month)
            .ok()
            .zip(u32::try_from(w.day).ok())
            .and_then(|(m, d)| NaiveDate::from_ymd_opt(i32::try_from(w.year).ok()?, m, d))
            .and_then(|d| {
                d.and_hms_opt(
                    u32::try_from(w.hour).ok()?,
                    u32::try_from(w.minute).ok()?,
                    0,
                )
            })
            .unwrap_or_default();
        match self.0.from_local_datetime(&naive) {
            LocalResult::Single(at) | LocalResult::Ambiguous(at, _) => at.timestamp(),
            // The clocks skip this time: it happens as far past it as they jumped, read with the
            // offset they had before the jump.
            LocalResult::None => {
                let as_utc = naive.and_utc().timestamp();
                as_utc - self.offset_at(as_utc - BEFORE_A_GAP)
            }
        }
    }
}

/// Checks that the database knows the zone `name`.
///
/// # Errors
/// It does not, and the zones like it.
pub fn check(name: &str) -> Result<(), String> {
    match name.parse::<Tz>() {
        Ok(_) => Ok(()),
        Err(_) => Err(ZONE.refusal(name, alike(name))),
    }
}

/// The zones like `said`: the ones whose name holds it, else its city, else the ones of its region.
fn alike(said: &str) -> Vec<&'static str> {
    let said = said.to_lowercase();
    let region = said.split_once('/').map(|(region, _)| format!("{region}/"));
    let city = said.rsplit('/').next().unwrap_or_default();
    [said.as_str(), city, region.as_deref().unwrap_or(&said)]
        .into_iter()
        .map(holding)
        .find(|zones| !zones.is_empty())
        .unwrap_or_default()
}

/// The zones whose name holds `part`, which is in small letters.
fn holding(part: &str) -> Vec<&'static str> {
    TZ_VARIANTS
        .iter()
        .map(|zone| zone.name())
        .filter(|name| name.to_lowercase().contains(part))
        .collect()
}

/// The zone `name` names, or the computer's own zone without one.
///
/// # Errors
/// The name is not a zone the database knows.
pub fn zone(name: Option<&str>) -> Result<Box<dyn Zone>, String> {
    match name {
        None => Ok(Box::new(Clock(chrono::Local))),
        Some(n) => n
            .parse::<Tz>()
            .map(|tz| Box::new(Clock(tz)) as Box<dyn Zone>)
            .map_err(|e| format!("{n} is not a time zone: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use nightshift_domain::scheduled::Wall;

    use super::{check, zone};

    #[test]
    fn a_skipped_time_happens_past_the_jump_and_a_named_zone_reads_its_offset() {
        let berlin = zone(Some("Europe/Berlin")).unwrap();
        // 2027-03-28 02:30 does not happen in Berlin: the clocks jump from 02:00 to 03:00.
        let gap = berlin.instant(Wall {
            year: 2027,
            month: 3,
            day: 28,
            hour: 2,
            minute: 30,
        });
        assert_eq!(
            berlin.wall(gap),
            Wall {
                year: 2027,
                month: 3,
                day: 28,
                hour: 3,
                minute: 30
            }
        );
        let dubai = zone(Some("Asia/Dubai")).unwrap();
        let at = dubai.instant(Wall {
            year: 2026,
            month: 12,
            day: 1,
            hour: 7,
            minute: 30,
        });
        assert_eq!(at, 1_796_095_800);
        assert!(zone(Some("Mars/Olympus")).is_err());
    }

    #[test]
    fn an_unknown_zone_is_refused_with_the_ones_like_it() {
        assert_eq!(check("Asia/Dubai"), Ok(()));
        for (said, like) in [
            ("asia/dubai", "Asia/Dubai"),
            ("Europe/Dubai", "Asia/Dubai"),
            ("Europe/Munich", "Europe/Berlin"),
        ] {
            let why = check(said).expect_err("no zone has that name");
            assert!(why.contains(like), "{said}: {why}");
        }
        let why = check("Mars/Olympus").expect_err("no zone has that name");
        assert!(why.contains("region/city"), "{why}");
    }
}
