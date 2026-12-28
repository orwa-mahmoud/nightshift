//! The adapter for the clock: the system's time, and the computer's own time zone.

use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Local, LocalResult, Offset as _, TimeZone as _};
use nightshift_domain::calendar::epoch_of;
use nightshift_domain::ports::clock::{Clock, Happens};
use nightshift_domain::scheduled::Zone;

/// The system's own clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn instant(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }

    fn offset_at(&self, epoch: i64) -> Option<i32> {
        let at = DateTime::from_timestamp(epoch, 0)?;
        Some(at.with_timezone(&Local).offset().fix().local_minus_utc())
    }

    fn happens(&self, wall: i64) -> Happens {
        let Some(wall) = DateTime::from_timestamp(wall, 0) else {
            return Happens::Never;
        };
        match Local.from_local_datetime(&wall.naive_utc()) {
            LocalResult::None => Happens::Never,
            LocalResult::Single(at) => Happens::Once(at.timestamp()),
            LocalResult::Ambiguous(first, second) => {
                Happens::Twice(first.timestamp(), second.timestamp())
            }
        }
    }

    fn zone(&self, name: Option<&str>) -> Result<Box<dyn Zone>, String> {
        crate::zones::zone(name)
    }

    fn zones(&self) -> Vec<&'static str> {
        crate::zones::names()
    }
}

/// Now, in whole seconds since 1970.
pub(crate) fn epoch_now() -> i64 {
    epoch_of(SystemTime::now()).unwrap_or_default()
}
