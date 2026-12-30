//! What time it is, and what the clock on the wall says.

use std::time::{Duration, Instant, SystemTime};

use crate::calendar::{civil_from_days, epoch_of};
use crate::scheduled::Zone;

/// When a time on the computer's wall clock happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happens {
    /// The clocks skip it.
    Never,
    /// At this instant, in epoch seconds.
    Once(i64),
    /// The clocks show it twice: the earlier instant, then the later.
    Twice(i64, i64),
}

/// The computer's clock and its time zones.
pub trait Clock: Send + Sync {
    /// The time now.
    fn now(&self) -> SystemTime;
    /// A point to measure how long something takes from.
    fn instant(&self) -> Instant;
    /// Wait for this long.
    fn sleep(&self, time: Duration);
    /// How many seconds the computer's wall clock is ahead of UTC at an instant, in epoch seconds.
    /// None for an instant the calendar cannot hold.
    fn offset_at(&self, epoch: i64) -> Option<i32>;
    /// When the computer's wall clock shows a time, given as the epoch seconds it would be in UTC.
    fn happens(&self, wall: i64) -> Happens;
    /// The zone of this name, or the computer's own.
    ///
    /// # Errors
    /// No zone has that name.
    fn zone(&self, name: Option<&str>) -> Result<Box<dyn Zone>, String>;
    /// The name of every zone there is.
    fn zones(&self) -> Vec<&'static str>;

    /// The day it is on the computer's wall clock, `2026-12-20`.
    fn today(&self) -> String {
        const DAY: i64 = 24 * 60 * 60;
        let now = epoch_of(self.now()).unwrap_or_default();
        let ahead = self.offset_at(now).map_or(0, i64::from);
        let (y, m, d) = civil_from_days((now + ahead).div_euclid(DAY));
        format!("{y:04}-{m:02}-{d:02}")
    }
}
