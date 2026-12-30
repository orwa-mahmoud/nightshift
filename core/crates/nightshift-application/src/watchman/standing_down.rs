//! When the watchman ends or stands by: the shift is over, disarmed, blocked, or waits for its agents.

use crate::project::state_dir::is_plain_file;
use crate::shift::idle;
use crate::shift::shift_records;
use crate::shift::waiting;
use crate::shift::waiting::{Agents, Waiting};
use crate::shift::watch;

use super::blocked::{self, Block};
use super::host::WatchHost;
use super::pace::Pace;
use super::watched::Watch;
use super::Wake;

/// The standby of a session that waits for the agents of its shift.
pub(super) const WAITS: &str = "agents";

/// What the shift waits for, when it is only for agents with processes of their own.
pub(super) fn waits(w: &Watch) -> Option<Waiting> {
    waiting::only_for(&w.site, Agents::Processes)
}

/// A session that ended its turn, or ended, because nothing is left to do but wait for agents: it
/// is not revived while they work. `false` for any other session.
pub(super) fn waits_for_agents(w: &Watch, h: &mut dyn WatchHost, pace: &mut Pace) -> bool {
    let Some(wait) = waits(w) else {
        return false;
    };
    if !matches!(h.verdict(w, true).0.as_str(), "dead" | "silent") {
        return false;
    }
    let grace = i64::try_from(w.interval_min * 60).unwrap_or(i64::MAX);
    idle::rest(&w.site, &h.transcript(w), &w.live_pids(), grace);
    pace.standby(
        w,
        WAITS,
        "silent-standby",
        &format!(
            "every open item waits for {} agent(s) at work — standing by until one of them ends",
            wait.agents
        ),
        "",
    );
    true
}

/// How an outage ended that the end of the watch cut short.
pub(super) fn stood_down(w: &Watch) -> &'static str {
    if w.plain("ended") {
        "the shift clocked out"
    } else if w.exists("stop") {
        "the shift was stopped"
    } else if shift_records::session_host(&w.site) != w.host || !is_plain_file(&w.pidfile) {
        "another watchman took over"
    } else {
        "the watchman stood down"
    }
}

/// The armed marker gone, or the last worker ended blocked: `Some` ends the watch.
pub(super) fn disarmed_or_blocked(w: &Watch, h: &dyn WatchHost) -> Option<Wake> {
    if !w.exists("armed") {
        w.note("owner-disarm", "");
        w.log("watchman: the armed marker is gone — standing down");
        return Some(Wake::Exit(0));
    }
    match blocked::look(w, h) {
        Block::Clear => None,
        Block::Holds => Some(Wake::Next),
        Block::StandsDown => Some(Wake::Exit(0)),
    }
}

/// The stand-downs every wake checks first. `Some` ends the watch, or this wake alone while a
/// blocked worker's shift still has agents at work.
pub(super) fn stand_downs(w: &Watch, h: &dyn WatchHost) -> Option<Wake> {
    if w.exists("armed") && !watch::holds(&w.pidfile) {
        if is_plain_file(&w.pidfile) {
            w.note("stand-down", "watchman pidfile taken over");
            w.log("watchman: another watchman owns this site — standing down");
        } else {
            w.note("stand-down", "watchman pidfile gone");
            w.log("watchman: the watchman pidfile is gone — standing down");
        }
        return Some(Wake::Exit(0));
    }
    // An order to stop, an ended shift and a deadline are settled whatever blocked the worker.
    let over = shift_over(w).is_some() || w.plain("ended");
    if !over || !w.exists("armed") {
        if let Some(wake) = disarmed_or_blocked(w, h) {
            return Some(wake);
        }
    }
    if w.exists("stop") && !h.stop_clocks_out() {
        w.note("owner-stop", "");
        w.log("watchman: stop-work order — standing down");
        return Some(Wake::Exit(0));
    }
    if w.plain("ended") {
        w.note("completed", "");
        return Some(Wake::Exit(0));
    }
    if !w.exists("punch-list") {
        w.note("stand-down", "punch list missing");
        return Some(Wake::Exit(0));
    }
    let owner = shift_records::session_host(&w.site);
    if owner != w.host {
        w.note("wrong-host", &owner);
        w.log(&format!(
            "watchman: shift is owned by {owner} — standing down"
        ));
        return Some(Wake::Exit(0));
    }
    None
}

/// Why the watch ends with a shift that is over for `why`.
pub(super) fn over(why: &str) -> &'static str {
    match why {
        "ticked" => "completed",
        "deadline" => "deadline",
        _ => "owner-stop",
    }
}

/// Why the shift is over, when it is: an order to stop, every item ticked, or the deadline.
pub(super) fn shift_over(w: &Watch) -> Option<&'static str> {
    if w.exists("stop") {
        Some("stop")
    } else if w.all_done() {
        Some("ticked")
    } else if w.deadline_passed() {
        Some("deadline")
    } else {
        None
    }
}

/// Whether the clock-out waits: while the session is still working, or stopped on a usage limit
/// that has not reset.
pub(super) fn clock_out_waits(w: &mut Watch, h: &mut dyn WatchHost, pace: &mut Pace) -> bool {
    let (v, reset) = h.verdict(w, true);
    if v == "alive" {
        if !pace.clock_wait_said {
            w.log("watchman: clock-out waits — session still working");
        }
        pace.clock_wait_said = true;
        return true;
    }
    if v == "wait" {
        let detail = reset.map_or_default(|r| r.to_string());
        pace.standby(w, "wait", "usage-limit", "the session stopped on a usage limit that has not reset — the clock-out waits for the reset", &detail);
        return true;
    }
    false
}
