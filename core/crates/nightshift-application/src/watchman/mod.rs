//! `ns watchman --host <host>`: the night watchman. It wakes every `watchMinutes`, stands down
//! on a stop-work order, an ended shift or the owner's own session end, clocks out a shift whose
//! work is done or whose deadline passed, and revives a session that died, wedged, went idle or
//! stopped at a usage limit, moving the coordinator along its fallback where the owner set one.
//! What differs between hosts is behind [`WatchHost`].

mod antigravity;
mod blocked;
mod claude;
mod codex;
mod codex_wake;
mod cursor;
mod deaths;
mod ending;
mod host;
mod pace;
mod revival;
mod standing_down;
mod start;
mod watched;

use crate::system::process::Run as _;
use std::path::Path;

use crate::crew::coordinator;
use crate::installed::installs;
use crate::shift::idle;
use crate::shift::shift_end::rule;
use crate::shift::watch;
use crate::shift::watch::Install;
pub(crate) use cursor::session_ended;
pub(crate) use ending::worker_ended;
use revival::{pause, revive, switch_coordinator};
pub use start::run;
pub(crate) use start::shipped;

use pace::{sleep_for, Pace};
use standing_down::{clock_out_waits, over, shift_over, stand_downs, stood_down, waits_for_agents};
use watched::touch;

pub(crate) use host::WatchHost;
pub use host::{clock_out_pending, idle_verdict, process_verdict, Clocked};
pub(crate) use pace::WAIT_LOOK;
pub use watched::Watch;

/// Why a stand-down or retry stops: the first reason the site no longer needs a revival.
fn hold_reason(w: &Watch, h: &mut dyn WatchHost) -> Option<String> {
    if w.exists("stop") {
        return Some("stop-work order".into());
    }
    if w.plain("ended") || !w.exists("punch-list") {
        return Some("shift ended".into());
    }
    if w.all_done() {
        return Some("all boxes ticked".into());
    }
    if w.deadline_passed() {
        return Some("deadline passed".into());
    }
    if w.plain("session-end") {
        return Some("clean session end".into());
    }
    let (v, _) = h.verdict(w, true);
    Some(match v.as_str() {
        "alive" => "session activity".into(),
        "esc" => "owner Esc".into(),
        "tabs" => format!("a live {} session in the project", w.host),
        "unavailable" => "process evidence unavailable".into(),
        "wait" => "a usage limit that has not reset".into(),
        "auto-continue" => "Claude Code waiting for the usage limit to reset".into(),
        _ => return None,
    })
}

/// What a wake decided: stand down with this code, or carry on.
enum Wake {
    Exit(u8),
    Next,
}

fn watch_loop(w: &mut Watch, h: &mut dyn WatchHost) -> u8 {
    w.log(&format!("watchman armed · every {}m", w.interval_min));
    h.rebaseline(w);
    touch(&w.tick);
    let mut pace = Pace {
        wake: 0,
        standby_prev: String::new(),
        down_notified: false,
        signed_out: false,
        limit_far_reset: None,
        wait_min: w.interval_min,
        clock_wait_said: false,
        round_from: 0,
        seen_running: None,
        gone_since: None,
        outage: None,
    };
    let mut immediate = crate::system::env::var("NIGHTSHIFT_WATCH_IMMEDIATE").as_deref() == Ok("1");
    loop {
        if immediate {
            immediate = false;
        } else {
            sleep_for(w, h, &pace);
        }
        pace.wake += 1;
        if let Wake::Exit(code) = wake(w, h, &mut pace) {
            pace.outage_over(w, stood_down(w));
            return code;
        }
        let record = h.transcript(w);
        watch::hooks_observe(&w.site, w.host, &record, &mut w.growth);
        h.rebaseline(w);
        touch(&w.tick);
        if w.max_wakes > 0 && pace.wake >= w.max_wakes {
            return 7;
        }
    }
}

/// Re-run the watchman from another plugin copy's binary, replacing this process's work.
fn reexec(w: &Watch, root: &Path) -> Option<u8> {
    let program = crate::installed::plugin::core_exe(root)?;
    let mut cmd = crate::system::process::Command::new(&program);
    cmd.args(["watchman", "--host", w.host, "--project"])
        .arg(&w.project)
        .args(["--max-wakes", &w.max_wakes.to_string()])
        .env("NIGHTSHIFT_WATCH_IMMEDIATE", "1")
        .env("NIGHTSHIFT_PLUGIN_ROOT", root);
    if let Some(shift) = w.site.selected_shift().filter(|s| !s.is_empty()) {
        cmd.args(["--shift", &shift]);
    }
    if let Some(interval) = &w.given.interval {
        cmd.args(["--interval", interval]);
    }
    if let Some(agent) = &w.given.agent {
        cmd.args(["--agent", agent]);
    }
    if let Err(e) = crate::system::fs::remove_file(&w.pidfile) {
        eprintln!("nightshift: {} was not released: {e}", w.pidfile.display());
    }
    match cmd.status() {
        Ok(s) => Some(u8::try_from(s.code().unwrap_or(1)).unwrap_or(1)),
        Err(e) => {
            w.tell(&format!(
                "watchman: could not re-run {}: {e}",
                program.display()
            ));
            None
        }
    }
}

/// Bring the core of the copy the host updated to, which the update leaves out. Whether that copy
/// has it, so a session started now has its hooks and the watch can go over to it.
fn bring_core(w: &Watch) -> bool {
    let Some(root) = installs::lacks_core(w.host) else {
        return true;
    };
    let version = crate::installed::plugin::version(&root, Some(w.host));
    match crate::installed::core_fetch::install(&root) {
        Ok(()) => {
            w.log(&format!(
                "watchman: the plugin was updated to {version}, and the core it needs is installed"
            ));
            watch::core_there(&w.site);
            true
        }
        Err(why) => {
            // An installer's reason and its repair are two lines; a log line and a notice are one.
            let why = why.lines().collect::<Vec<_>>().join(" ");
            w.note("core-missing", &version);
            w.tell(&format!("watchman: the plugin was updated to {version}, and the core it needs could not be installed: {why} — trying again at every look"));
            if let Some(message) = watch::core_missing(&w.site, &root, &why) {
                w.tell_owner(&message);
            }
            false
        }
    }
}

/// Which copy runs this watch: `Some` ends this process's watch.
fn settle(w: &Watch, pace: &mut Pace) -> Result<(), Option<u8>> {
    let has_core = bring_core(w);
    match watch::install_plan(&w.site, w.host, &w.root) {
        Install::Stay => Ok(()),
        Install::Reexec { root, message } => {
            w.tell(&message);
            pace.outage_over(w, "another watchman took over");
            reexec(w, &root).map_or(Ok(()), |code| Err(Some(code)))
        }
        // The copy to go over to is there, and only its core is missing.
        Install::Pending { .. } | Install::StandDown { .. } if !has_core => Err(None),
        Install::Pending { reason, message } => {
            w.note("install-pending", reason);
            w.log(&format!("{message} — checking once more on the next wake"));
            Err(None)
        }
        Install::StandDown { reason, message } => {
            let cmd = crate::shift::watchman_start::command(&w.site, Some(&w.root));
            let code = if reason == "hooks-unusable" {
                "install-mismatch"
            } else {
                "install-removed"
            };
            w.note(code, reason);
            w.log(&format!("{message} — standing down. Run {cmd}"));
            watch::park(&w.site, &format!("{message}. Run {cmd}"));
            Err(Some(0))
        }
    }
}

fn clock_out(w: &mut Watch, h: &mut dyn WatchHost, why: &str, pace: &mut Pace) -> Wake {
    match why {
        "ticked" => w.log(&format!(
            "watchman: every box ticked but the shift never clocked out — {}",
            h.clock_out_how()
        )),
        "deadline" => w.log(&format!(
            "watchman: quitting time passed with the site quiet — {}",
            h.clock_out_how()
        )),
        _ => w.log(&format!(
            "watchman: stop-work order with the site quiet — {}",
            h.clock_out_how()
        )),
    }
    let mut clocked = h.clock_out(w, why);
    let failed = matches!(clocked, Clocked::Failed | Clocked::FailedQuiet);
    if failed && why == "deadline" && !w.deadline_passed() {
        w.log("watchman: the deadline was extended while the shift was clocking out — it goes on");
        pace.clock_wait_said = true;
        clocked = Clocked::Waits;
    }
    match clocked {
        Clocked::Ended => {
            w.note(over(why), "");
            Wake::Exit(0)
        }
        Clocked::Waits => {
            if !pace.clock_wait_said {
                w.log("watchman: clock-out waits — session still working");
            }
            pace.clock_wait_said = true;
            Wake::Next
        }
        // Its agent came back and the shift still stands, as it does where the agent runs no hook.
        Clocked::Failed if ending::end_shift(&w.site, w.host, "watchman", why, "gone") => {
            w.note(over(why), "");
            Wake::Exit(0)
        }
        Clocked::Failed => {
            w.note("clock-out-failed", "");
            w.log("watchman: clock-out attempt 1/1 returned without releasing the shift — standing down");
            Wake::Exit(0)
        }
        Clocked::FailedQuiet => {
            w.note("clock-out-failed", "");
            Wake::Exit(0)
        }
    }
}

fn wake(w: &mut Watch, h: &mut dyn WatchHost, pace: &mut Pace) -> Wake {
    if let Some(done) = stand_downs(w, h) {
        return done;
    }
    let looked_every = w.interval_min;
    if !start::follow_rules(w) {
        return Wake::Exit(0);
    }
    if w.interval_min != looked_every {
        pace.wait_min = w.interval_min;
    }
    match settle(w, pace) {
        Ok(()) => {}
        Err(Some(code)) => return Wake::Exit(code),
        Err(None) => return Wake::Next,
    }
    if h.hold(w) {
        return Wake::Next;
    }
    if let Some(why) = shift_over(w) {
        if !h.stop_clocks_out() && clock_out_waits(w, h, pace) {
            return Wake::Next;
        }
        return clock_out(w, h, why, pace);
    }
    if w.plain("session-end") {
        w.note("clean-session-end", "");
        w.log("watchman: clean session end — the owner closed it; standing down (start re-arms)");
        return Wake::Exit(0);
    }
    deaths::item_finished(w);
    if h.call_back(w) {
        idle::note_busy(&w.site);
        pace.standby_prev.clear();
        pace.moved(w, "the shift moves again");
        return Wake::Next;
    }
    revive_or_stand_by(w, h, pace)
}

fn verdict_after_limits(w: &Watch, verdict: String) -> String {
    if matches!(verdict.as_str(), "usage-limited" | "idle") {
        if rule(
            &w.site,
            "watchAfterUsageLimit",
            "NIGHTSHIFT_WATCH_AFTER_USAGE_LIMIT",
        ) == "false"
        {
            return "usage-limit".into();
        }
        if verdict == "usage-limited" {
            return "limited".into();
        }
    }
    verdict
}

/// The verdict once a usage limit that resets too far away to wait for is counted.
fn held_by_far_limit(
    w: &Watch,
    pace: &mut Pace,
    verdict: String,
    reset: Option<i64>,
    record: &Path,
) -> String {
    match verdict.as_str() {
        "alive" => pace.limit_far_reset = None,
        "wait" | "auto-continue" | "idle" | "limited" => {
            if pace.limit_far_reset.is_none() {
                let far = reset.unwrap_or_else(|| coordinator::limit_reset(w.host, record));
                pace.limit_far_reset = coordinator::reset_too_far(&w.site, far).then_some(far);
            }
            if pace.limit_far_reset.is_some() {
                return "limit-far".into();
            }
        }
        _ => {}
    }
    verdict
}

fn revive_or_stand_by(w: &mut Watch, h: &mut dyn WatchHost, pace: &mut Pace) -> Wake {
    if waits_for_agents(w, h, pace) {
        return Wake::Next;
    }
    let (raw, mut reset) = h.verdict(w, false);
    let mut verdict = verdict_after_limits(w, raw);
    if matches!(verdict.as_str(), "alive" | "esc" | "tabs") {
        idle::note_busy(&w.site);
    }
    if verdict == "alive" {
        coordinator::clear(&w.site);
    }
    let record = w.limit_record(h);
    match coordinator::decide(&w.site, &verdict, &record) {
        coordinator::Decision::Switch { dest, why, reset } => {
            if let Some(code) = switch_coordinator(w, &dest, why, reset) {
                return Wake::Exit(code);
            }
        }
        coordinator::Decision::Hold(line) => {
            pace.standby(w, "hold", "usage-limit", &line, "");
            return Wake::Next;
        }
        coordinator::Decision::Stay => {}
    }
    verdict = held_by_far_limit(w, pace, verdict, reset, &record);
    let detail = reset.take().map_or_default(|r| r.to_string());
    if matches!(verdict.as_str(), "wedge" | "limited" | "dead" | "idle") {
        if let Some(message) = watch::hooks_held(&w.site, w.host) {
            w.log(&format!("watchman: {message}"));
            w.tell_owner(&message);
        }
        return revive(w, h, pace, &verdict);
    }
    stand_by(w, pace, &verdict, detail)
}

/// A verdict that does not revive: carry on, stand by for it, or end the watch.
fn stand_by(w: &Watch, pace: &mut Pace, verdict: &str, detail: String) -> Wake {
    match verdict {
        "gone" => return Wake::Exit(0),
        "alive" => {
            pace.standby_prev.clear();
            pace.moved(w, "the shift moves again");
        }
        "esc" => {
            w.note("esc-standby", "");
            if pace.standby_prev != "esc" {
                pause(w, "owner pressed Esc");
                w.log("watchman: owner pressed Esc — standing by, not resuming (STOP ends the shift; resuming re-arms)");
            }
            "esc".clone_into(&mut pace.standby_prev);
            pace.down_notified = false;
        }
        "silent" => {
            pace.seen_running = Some(crate::system::clock::epoch_now());
            pace.standby(
                w,
                "silent",
                "silent-standby",
                "the shift session is alive with a quiet transcript — long silent work; standing by",
                "",
            );
        }
        "tabs" => pace.standby(
            w,
            "tabs",
            "silent-standby",
            &format!("a {} session is live in this project — standing by", w.host),
            "",
        ),
        "wait" => pace.standby(
            w,
            "wait",
            "usage-limit",
            "the session stopped on a usage limit that has not reset — standing by until it does",
            &detail,
        ),
        "auto-continue" => pace.standby(
            w,
            "auto-continue",
            "idle-after-limit",
            "idle-after-limit — Claude Code is waiting for the usage limit to reset; standing by",
            &detail,
        ),
        "usage-limit" => {
            if pace.standby_prev != "usage-limit" {
                pause(w, "usage limit");
            }
            let d = if detail.is_empty() {
                "revival after a usage limit is off".to_owned()
            } else {
                detail
            };
            pace.standby(w, "usage-limit", "usage-limit", "the session stopped on a usage limit and revival after a usage limit is off (watchAfterUsageLimit) — standing by for the owner", &d);
        }
        "limit-far" => {
            if pace.standby_prev != "limit-far" {
                pause(w, "usage limit");
            }
            let far = pace.limit_far_reset.unwrap_or(0);
            let when =
                crate::system::clock::local_time(far, crate::system::clock::Precision::Minute)
                    .unwrap_or_default();
            pace.standby(w, "limit-far", "usage-limit", &format!("the usage limit resets {when}, more than {}h away (watchLimitMaxWaitHours) — not reviving; standing by for the owner", coordinator::max_wait_hours(&w.site)), &far.to_string());
        }
        "unavailable" => pace.standby(
            w,
            "unavailable",
            "process-evidence-unavailable",
            "process evidence unavailable — standing down, not reviving",
            "",
        ),
        "stuck" => pace.standby(
            w,
            "stuck",
            "idle-stuck",
            "idle recovery failed twice — not reviving again",
            "",
        ),
        _ => {}
    }
    Wake::Next
}
