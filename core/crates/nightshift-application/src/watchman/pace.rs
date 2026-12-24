//! How often the watchman looks, and what it counts between two looks: tries, outages, limits and naps.

use nightshift_domain::outage;
use nightshift_domain::outage::Outage;
use nightshift_infra::{idle, watch};

use super::host::WatchHost;
use super::standing_down::{shift_over, waits, WAITS};
use super::watched::{detail, Watch};

/// The loop's own changing state.
pub(super) struct Pace {
    pub(super) wake: u64,
    pub(super) standby_prev: String,
    pub(super) down_notified: bool,
    /// The last launch was refused because the agent's CLI is signed out.
    pub(super) signed_out: bool,
    pub(super) limit_far_reset: Option<i64>,
    pub(super) wait_min: u64,
    pub(super) clock_wait_said: bool,
    /// When the round of tries under way began.
    pub(super) round_from: i64,
    /// When the session was last seen running without a word, as a long command leaves it.
    pub(super) seen_running: Option<i64>,
    /// Since when the session last found gone was gone.
    pub(super) gone_since: Option<i64>,
    pub(super) outage: Option<Trying>,
}

/// An outage under way.
pub(super) struct Trying {
    since: i64,
    rounds: u32,
    pub(super) tries: usize,
    cause: String,
}

impl Pace {
    pub(super) fn standby(
        &mut self,
        w: &Watch,
        verdict: &str,
        code: &str,
        line: &str,
        detail: &str,
    ) {
        w.note(code, detail);
        if self.standby_prev != verdict {
            w.tell(&format!("watchman: {line}"));
        }
        verdict.clone_into(&mut self.standby_prev);
        self.down_notified = false;
        // Looking starts no session, so the wait between tries does not hold it back.
        self.wait_min = w.interval_min;
    }

    /// A round of `tries` failed for `cause`: the first one starts an outage, which the shift log
    /// is told as `started` unless it was told already, and each one after it for the same cause
    /// only makes the next wait longer.
    pub(super) fn failed(&mut self, w: &Watch, cause: &str, tries: usize, started: Option<&str>) {
        let is_same = |o: &Trying| outage::is_same_cause(&o.cause, cause);
        if !self.outage.as_ref().is_some_and(is_same) {
            self.outage_over(w, &outage::changed_to(cause));
            if let Some(line) = started {
                w.log(line);
            }
        }
        let o = self.outage.get_or_insert_with(|| Trying {
            since: self.round_from,
            rounds: 0,
            tries: 0,
            cause: cause.to_owned(),
        });
        o.rounds += 1;
        o.tries += tries;
        self.wait_min = outage::wait_minutes(w.interval_min, o.rounds);
        detail(&format!(
            "watchman: {} tries failed ({cause}) — next look in {}m",
            o.tries, self.wait_min
        ));
    }

    /// The outage under way ended as `ended` says; nothing when there is none.
    pub(super) fn outage_over(&mut self, w: &Watch, ended: &str) {
        let Some(o) = self.outage.take() else {
            return;
        };
        let at = |seconds| {
            nightshift_infra::clock::local_time(seconds, nightshift_infra::clock::Precision::Minute)
                .unwrap_or_default()
        };
        let over = Outage {
            from: at(o.since),
            to: at(nightshift_infra::clock::epoch_now()),
            tries: o.tries,
            cause: o.cause,
            ended: ended.to_owned(),
        };
        w.log(&over.line());
    }

    /// The shift moves again: what held it is forgotten, and the watch looks at its own pace.
    pub(super) fn moved(&mut self, w: &Watch, ended: &str) {
        self.outage_over(w, ended);
        self.down_notified = false;
        self.signed_out = false;
        self.wait_min = w.interval_min;
        w.told.borrow_mut().clear();
    }
}

/// How often a sleeping watchman looks whether its wait is over, in seconds.
pub(crate) const WAIT_LOOK: u64 = 15;

/// How much longer than asked a nap may take on a busy computer, in seconds.
const NAP_OVERRUN: u64 = 120;

/// Whether a nap of `nap` seconds that took from `from` to `to` is one the computer slept through:
/// its timers stand still meanwhile, and its clock goes on.
pub(super) fn computer_slept(nap: u64, from: i64, to: i64) -> bool {
    u64::try_from(to - from).is_ok_and(|took| took > nap + NAP_OVERRUN)
}

/// Record the time the computer slept through a nap: the session and its agents slept with it, and
/// none of that time was work or idleness, whatever call was under way.
pub(super) fn slept(w: &Watch, nap: u64, from: i64, to: i64) {
    if !computer_slept(nap, from, to) || !w.exists("armed") {
        return;
    }
    if let Err(e) = nightshift_infra::shift_history::quiet(&w.site, from, to) {
        w.log(&format!(
            "watchman: the time the computer slept was not recorded: {e}"
        ));
    }
    if let Err(e) = idle::leave_out_sleep(&w.site, from, to) {
        w.log(&format!(
            "watchman: the time the computer slept still counts as idle: {e}"
        ));
    }
}

/// Whether the watch is over, so the next wake only stands down: an order to stop, the shift no
/// longer armed as it `was`, or another watchman in this one's place. Whoever could not end this
/// process, from inside an agent's sandbox say, waits for no more than one look.
fn is_over(w: &Watch, h: &dyn WatchHost, was_armed: bool) -> bool {
    (w.exists("stop") && !h.stop_clocks_out())
        || (was_armed && !w.exists("armed"))
        || !watch::holds(&w.pidfile)
}

/// Sleep until the next wake, or until the watch [`is_over`]. With no session left to be told, a
/// wait for agents ends the sleep as soon as one of them ends, so the coordinator is brought back
/// for it at once.
pub(super) fn sleep_for(w: &Watch, h: &dyn WatchHost, pace: &Pace) {
    let base = std::env::var("NIGHTSHIFT_WATCH_SLEEP")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(w.interval_min * 60);
    let seconds = base * pace.wait_min / w.interval_min.max(1);
    let mut left = seconds;
    let was_armed = w.exists("armed");
    while left > 0 {
        // Only the tries are spaced out: what ends the shift or shows it moving is seen in time.
        if seconds - left >= base
            && (!w.exists("armed") || shift_over(w).is_some() || w.pulse_alive())
        {
            return;
        }
        let nap = left.min(WAIT_LOOK);
        let from = nightshift_infra::clock::epoch_now();
        std::thread::sleep(std::time::Duration::from_secs(nap));
        left -= nap;
        slept(w, nap, from, nightshift_infra::clock::epoch_now());
        if is_over(w, h, was_armed)
            || (pace.standby_prev == WAITS && w.live_pids().is_empty() && waits(w).is_none())
        {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{computer_slept, WAIT_LOOK};

    #[test]
    fn only_a_nap_that_took_far_longer_than_asked_is_the_computer_asleep() {
        let nine_hours = 9 * 3_600;
        assert!(computer_slept(WAIT_LOOK, 1_000, 1_000 + nine_hours));
        assert!(!computer_slept(WAIT_LOOK, 1_000, 1_040), "a busy computer");
        assert!(
            !computer_slept(WAIT_LOOK, 1_000, 900),
            "its clock was set back"
        );
    }
}
