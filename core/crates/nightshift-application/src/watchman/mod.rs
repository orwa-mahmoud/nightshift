//! `ns watchman --host <host>`: the night watchman. It wakes every `watchMinutes`, stands down
//! on a stop-work order, an ended shift or the owner's own session end, clocks out a shift whose
//! work is done or whose deadline passed, and revives a session that died, wedged, went idle or
//! stopped at a usage limit, moving the coordinator along its fallback where the owner set one.
//! What differs between hosts is behind [`WatchHost`].

mod antigravity;
mod blocked;
mod claude;
mod codex;
mod cursor;
mod ending;
mod revival;
mod start;

pub(crate) use cursor::session_ended;
pub(crate) use ending::worker_ended;
pub use start::run;
pub(crate) use start::shipped;

use blocked::Block;
use revival::{pause, revive, switch_coordinator};

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use nightshift_domain::outage::{self, Outage};
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::process::{self, Alive};
use nightshift_infra::prompt::Prompt;
use nightshift_infra::revival::{Child, Revival, LOOK};
use nightshift_infra::shift_end::rule;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::waiting::{self, Agents, Waiting};
use nightshift_infra::watch::{self, Growth, Install};
use nightshift_infra::worker::last_words;
use nightshift_infra::{
    coordinator, hosts, idle, lease, punch_file, shift_log, shift_records, usage,
};

/// How a revival attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spawned {
    Revived,
    /// Session activity appeared while the revival was prepared.
    Aborted,
    Failed,
}

/// How a clock-out attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clocked {
    Ended,
    /// The session is still working; the clock-out waits.
    Waits,
    Failed,
    /// Failed, and the host already said why.
    FailedQuiet,
}

/// What is known of why a try failed.
#[derive(Default)]
struct Try {
    /// Why it started no session; empty when it did.
    unstarted: String,
    /// Where in the worker's output its own words begin.
    output_from: u64,
}

/// What a host's watchman does differently.
pub(crate) trait WatchHost {
    /// What the clock-out is, in the shift log's words.
    fn clock_out_how(&self) -> &'static str {
        "spawning the clock-out (attempt 1/1)"
    }
    /// Whether a stop-work order is clocked out by the watchman rather than stood down on.
    fn stop_clocks_out(&self) -> bool {
        false
    }
    /// Find where the host's records live, with nothing seen of them yet.
    fn setup(&mut self, w: &mut Watch);
    /// The site's verdict, and the limit's reset when the verdict waits on one.
    fn verdict(&mut self, w: &Watch, peek: bool) -> (String, Option<i64>);
    /// One revival attempt.
    fn spawn(&mut self, w: &mut Watch, attempt: usize, total: usize) -> Spawned;
    /// One clock-out attempt for `why` (`ticked`, `deadline`, `stop`).
    fn clock_out(&mut self, w: &mut Watch, why: &str) -> Clocked;
    /// The revival rung, as the shift log names it.
    fn rung_label(&self, w: &Watch, attempt: usize, total: usize) -> String;
    /// Give a dead revival's lease back to the recorded conversation.
    fn restore_lease(&self, w: &Watch) {
        lease::report("restored", lease::restore_interactive(&w.site));
    }
    /// Write the revival into the shift log: that it returned, `how` the session had stopped, and
    /// how to open its conversation. It is an event, and leaves no record of its own.
    fn log_revived(&self, w: &Watch, how: &str);
    /// Mark the wake's baseline for growth checks.
    fn rebaseline(&mut self, w: &Watch) {
        touch(&w.tick);
    }
    /// The record the host keeps of the conversation: its transcript or rollout.
    fn transcript(&self, w: &Watch) -> String {
        shift_records::session_line(&w.site, 2)
    }
    /// The command that resumes the conversation by hand; empty when there is none.
    fn resume_command(&self, w: &Watch) -> String {
        hosts::resume_command(w.host, &w.session(), &w.project)
    }
    /// Whether this wake holds without a verdict.
    fn hold(&mut self, _w: &mut Watch) -> bool {
        false
    }
}

/// The watchman's state across wakes.
pub struct Watch {
    pub host: &'static str,
    pub site: Site,
    pub project: PathBuf,
    pub work_target: PathBuf,
    pub interval_min: u64,
    pub agent: String,
    pub agent_is_default: bool,
    pub max_wakes: u64,
    pub retry_spacing: String,
    pub prompt_resume: Prompt,
    /// The prompt of a session that goes on, before what still holds the shift is added.
    pub prompt_resume_base: Prompt,
    pub prompt_fresh: Prompt,
    /// The owner's fresh revival prompt as the rules give it, before the handoff is added.
    pub prompt_fresh_base: Prompt,
    pub notify: String,
    given: start::Given,
    orders: start::Orders,
    pub tick: PathBuf,
    pub pidfile: PathBuf,
    pub program: PathBuf,
    pub root: PathBuf,
    /// When this watchman started: a pulse older than that is not this watch's evidence.
    pub started: i64,
    pub recovery_refused: bool,
    /// What [`Watch::tell`] said since the shift last moved.
    told: RefCell<BTreeSet<String>>,
    last_try: RefCell<Try>,
    pub transcripts: PathBuf,
    growth: Growth,
}

fn touch(p: &Path) {
    if let Err(e) = std::fs::write(p, "") {
        eprintln!("nightshift: {} was not written: {e}", p.display());
    }
}

/// A record's size at the wake's baseline, to tell whether it grew since.
#[derive(Default)]
pub struct Baseline(Option<u64>);

fn size(path: &str) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|m| m.len())
}

impl Baseline {
    pub fn mark(&mut self, path: &str) {
        self.0 = size(path);
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }

    pub fn grew(&self, path: &str) -> bool {
        matches!((self.0, size(path)), (Some(seen), Some(now)) if now != seen)
    }
}

/// Whether a process named one of `programs` works in the project; `None` when the processes
/// cannot be read.
fn program_in_project(w: &Watch, programs: &[&str]) -> Option<bool> {
    let project = w.project.display().to_string();
    let mut any = false;
    for name in programs {
        any |= process::named(name)?
            .iter()
            .any(|p| process::cwd(p).as_deref() == Some(project.as_str()));
    }
    Some(any)
}

/// How a host shows up among processes: the programs its sessions run as, and the one whose
/// process tree marks the recorded session's own.
pub struct Programs {
    pub names: &'static [&'static str],
    pub tree: &'static str,
}

/// The verdict of a host known by its process alone: activity first, then the recorded
/// process (idle-checked unless `peek`), then a live session of the host elsewhere in the
/// project.
pub fn process_verdict(
    w: &Watch,
    programs: &Programs,
    record: &str,
    grew: bool,
    peek: bool,
) -> (String, Option<i64>) {
    if grew || w.pulse_alive() {
        return ("alive".into(), None);
    }
    let (pid, _) = w.recorded_pid();
    let rec = w.recorded_alive();
    let in_project = program_in_project(w, programs.names);
    if rec == Alive::Yes {
        let roots: Vec<u32> = pid.parse().into_iter().collect();
        if in_project == Some(true)
            && idle::host_outside_tree(programs.tree, &w.project.display().to_string(), &roots)
        {
            return ("tabs".into(), None);
        }
        if peek {
            return ("silent".into(), None);
        }
        return (
            idle_verdict(idle::take(&w.site, record, false, &roots)).into(),
            None,
        );
    }
    if in_project == Some(true) {
        return ("tabs".into(), None);
    }
    if rec == Alive::Unknown || (in_project.is_none() && rec != Alive::No) {
        return ("unavailable".into(), None);
    }
    ("dead".into(), None)
}

/// The verdict an idle check gives.
pub fn idle_verdict(idle: idle::Idle) -> &'static str {
    match idle {
        idle::Idle::Revive => "dead",
        idle::Idle::Unavailable => "unavailable",
        idle::Idle::Stuck => "stuck",
        idle::Idle::Quiet | idle::Idle::Unstoppable => "silent",
    }
}

/// After a clock-out revival returned: the shift ended and its lease is released, or the lease
/// goes back to the recorded conversation and the clock-out failed.
pub fn clock_out_pending(w: &Watch) -> Clocked {
    if w.plain("ended") {
        lease::report("released", lease::release(&w.site));
        return Clocked::Ended;
    }
    touch(&w.tick);
    lease::report("restored", lease::restore_interactive(&w.site));
    Clocked::Failed
}

/// One step of a try, kept in the watchman's own log for whoever looks into it.
pub fn detail(line: &str) {
    eprintln!(
        "{} · {line}",
        nightshift_infra::clock::local_now(nightshift_infra::clock::Precision::Second)
    );
}

impl Watch {
    pub fn log(&self, line: &str) {
        shift_log::note(&self.site, line);
    }

    /// Say that the revival came back after the session `how`, and how a person opens the
    /// conversation it works in, where the host has a command for it.
    pub fn revived(&self, how: &str) {
        let way = hosts::resume_command(self.host, &self.session(), &self.project);
        let thread = if way.is_empty() {
            way
        } else {
            format!(": {way}")
        };
        self.log(&format!(
            "watchman: revival returned after the session {how} — the night continues{thread}"
        ));
    }

    /// Say `line` in the shift log once: a try that fails the same way again adds nothing to it
    /// until the shift moves.
    pub fn tell(&self, line: &str) {
        if self.told.borrow_mut().insert(line.to_owned()) {
            self.log(line);
        } else {
            detail(line);
        }
    }

    /// The try ends before a session starts, because of `why`.
    pub fn did_not_start(&self, why: &str) {
        detail(&format!("watchman: no session was started: {why}"));
        why.clone_into(&mut self.last_try.borrow_mut().unstarted);
    }

    /// What a try comes to whose session did not run to its end; `None` for one that did.
    pub fn cut_short(&self, child: Child) -> Option<Spawned> {
        match child {
            Child::Exited(_) => return None,
            Child::HandedOver => return Some(Spawned::Aborted),
            Child::LeaseRefused => {
                self.did_not_start("the shift's lease could not be handed over");
            }
            Child::NotStarted(why) => self.did_not_start(&why),
        }
        Some(Spawned::Failed)
    }

    /// Run the session of a revival to its end, and look after it meanwhile: the time the computer
    /// sleeps is recorded, and a session that hangs is stopped.
    pub fn run_child(&self, r: &Revival<'_>) -> Child {
        let output = self
            .path("worker-output")
            .map_or_default(|p| p.display().to_string());
        let look = LOOK.as_secs();
        let mut looked = nightshift_infra::clock::epoch_now();
        let mut spell = idle::Spell::default();
        nightshift_infra::revival::run_child(&self.site, r, &mut |pid| {
            let now = nightshift_infra::clock::epoch_now();
            let before = std::mem::replace(&mut looked, now);
            slept(self, look, before, now);
            // Neither a sleep nor a wait for agents is idleness.
            if computer_slept(look, before, now) || waits(self).is_some() {
                spell = idle::Spell::default();
                return;
            }
            let fresh = !watch::pulse_stale(&self.site, self.interval_min, Some(self.started));
            spell.look(&self.site, &output, fresh, pid);
        })
    }

    fn begin_try(&self) {
        let output = self.path("worker-output").and_then(|p| p.metadata().ok());
        *self.last_try.borrow_mut() = Try {
            unstarted: String::new(),
            output_from: output.map_or(0, |m| m.len()),
        };
    }

    /// Why the last try failed.
    fn cause(&self) -> String {
        let last = self.last_try.borrow();
        if last.unstarted.is_empty() {
            outage::cause(&last_words(&self.site, last.output_from))
        } else {
            last.unstarted.clone()
        }
    }

    pub fn note(&self, code: &str, detail: &str) {
        watch::note(&self.site, code, detail);
    }

    fn path(&self, key: &str) -> Option<PathBuf> {
        self.site.path(key)
    }

    fn plain(&self, key: &str) -> bool {
        self.path(key).is_some_and(|p| is_plain_file(&p))
    }

    fn exists(&self, key: &str) -> bool {
        self.path(key).is_some_and(|p| p.is_file())
    }

    pub fn open_boxes(&self) -> Option<usize> {
        self.path("punch-list")
            .and_then(|p| punch_file::count(&p, ' '))
    }

    pub fn session(&self) -> String {
        shift_records::session_line(&self.site, 1)
    }

    fn all_done(&self) -> bool {
        nightshift_infra::closing::shift_done(&self.site)
    }

    fn deadline_passed(&self) -> bool {
        nightshift_infra::deadline::in_force(&self.site)
            .is_some_and(|t| nightshift_infra::clock::epoch_now() >= t)
    }

    /// The recorded conversation's process: its pid and start time.
    pub fn recorded_pid(&self) -> (String, String) {
        (
            shift_records::session_line(&self.site, 3)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect(),
            shift_records::session_line(&self.site, 4).trim().to_owned(),
        )
    }

    /// Whether the recorded process is the one still running; `No` when none is recorded.
    pub fn recorded_alive(&self) -> Alive {
        let (pid, start) = self.recorded_pid();
        if pid.is_empty() {
            Alive::No
        } else {
            process::recorded(&pid, &start)
        }
    }

    /// Whether the lease's own process is alive.
    pub fn lease_pid_live(&self) -> bool {
        lease::load(&self.site).is_some_and(|l| nightshift_infra::fence::lease_pid_live(&l))
    }

    /// A pulse since this watch began, or one too recent to call stale.
    pub fn pulse_alive(&self) -> bool {
        watch::pulse_fresh(&self.site, self.interval_min)
            || !watch::pulse_stale(&self.site, self.interval_min, Some(self.started))
    }

    /// The live processes of the shift: the recorded one, then the lease's when it differs.
    pub fn live_pids(&self) -> Vec<u32> {
        let (pid, start) = self.recorded_pid();
        let mut pids: Vec<u32> = Vec::new();
        if !pid.is_empty() && process::recorded(&pid, &start) == Alive::Yes {
            pids.extend(pid.parse::<u32>().ok());
        }
        if let Some(l) = lease::load(&self.site) {
            if nightshift_infra::fence::lease_pid_live(&l) && l.pid != pid {
                pids.extend(l.pid.parse::<u32>().ok());
            }
        }
        pids
    }

    /// Refuse a revival under `scope`, saying why and what the owner can do. It ends the round of
    /// tries: the next one would be refused the same.
    pub fn refuse_scope(&mut self, scope: &str) {
        self.recovery_refused = true;
        let refusal = nightshift_infra::recovery::refusal(scope).unwrap_or_default();
        self.tell(&format!(
            "watchman: {refusal}. Recovery cannot restore this configured scope."
        ));
        self.tell(&format!(
            "watchman: the work is untouched. {}",
            nightshift_infra::recovery::repair(&self.site, scope)
        ));
        self.did_not_start(&refusal);
        self.note("recovery-scope-unavailable", "");
    }

    /// Let the pid file go, when it is this watchman's.
    fn let_go(&self) {
        if watch::holds(&self.pidfile) {
            if let Err(e) = std::fs::remove_file(&self.pidfile) {
                eprintln!(
                    "nightshift: {} was not removed: {e}",
                    self.pidfile.display()
                );
            }
        }
    }

    /// Refresh the work-target link a revival starts in.
    pub fn link_work_target(&self) {
        if let Err(e) = nightshift_infra::setup::ensure_work_target_link(&self.site) {
            eprintln!("nightshift: the work-target link was not refreshed: {e}");
        }
    }

    fn limit_record(&self, h: &dyn WatchHost) -> PathBuf {
        let t = h.transcript(self);
        PathBuf::from(if t.is_empty() {
            shift_records::session_line(&self.site, 2)
        } else {
            t
        })
    }
}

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

/// The loop's own changing state.
struct Pace {
    wake: u64,
    standby_prev: String,
    down_notified: bool,
    /// The last launch was refused because the agent's CLI is signed out.
    signed_out: bool,
    limit_far_reset: Option<i64>,
    wait_min: u64,
    clock_wait_said: bool,
    /// When the round of tries under way began.
    round_from: i64,
    /// When the session was last seen running without a word, as a long command leaves it.
    seen_running: Option<i64>,
    /// Since when the session last found gone was gone.
    gone_since: Option<i64>,
    outage: Option<Trying>,
}

/// An outage under way.
struct Trying {
    since: i64,
    rounds: u32,
    tries: usize,
    cause: String,
}

impl Pace {
    fn standby(&mut self, w: &Watch, verdict: &str, code: &str, line: &str, detail: &str) {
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
    fn failed(&mut self, w: &Watch, cause: &str, tries: usize, started: Option<&str>) {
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
    fn outage_over(&mut self, w: &Watch, ended: &str) {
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
    fn moved(&mut self, w: &Watch, ended: &str) {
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
fn computer_slept(nap: u64, from: i64, to: i64) -> bool {
    u64::try_from(to - from).is_ok_and(|took| took > nap + NAP_OVERRUN)
}

/// Record the time the computer slept through a nap: the session and its agents slept with it, and
/// none of that time was work or idleness, whatever call was under way.
fn slept(w: &Watch, nap: u64, from: i64, to: i64) {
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
fn sleep_for(w: &Watch, h: &dyn WatchHost, pace: &Pace) {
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

/// The standby of a session that waits for the agents of its shift.
const WAITS: &str = "agents";

/// What the shift waits for, when it is only for agents with processes of their own.
fn waits(w: &Watch) -> Option<Waiting> {
    waiting::only_for(&w.site, Agents::Processes)
}

/// A session that ended its turn, or ended, because nothing is left to do but wait for agents: it
/// is not revived while they work. `false` for any other session.
fn waits_for_agents(w: &Watch, h: &mut dyn WatchHost, pace: &mut Pace) -> bool {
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
    let mut immediate = std::env::var("NIGHTSHIFT_WATCH_IMMEDIATE").as_deref() == Ok("1");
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

/// How an outage ended that the end of the watch cut short.
fn stood_down(w: &Watch) -> &'static str {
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
fn disarmed_or_blocked(w: &Watch, h: &dyn WatchHost) -> Option<Wake> {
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
fn stand_downs(w: &Watch, h: &dyn WatchHost) -> Option<Wake> {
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

/// Re-run the watchman from another plugin copy's binary, replacing this process's work.
fn reexec(w: &Watch, root: &Path) -> Option<u8> {
    let program = nightshift_infra::plugin::core_exe(root)?;
    let mut cmd = std::process::Command::new(&program);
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
    if let Err(e) = std::fs::remove_file(&w.pidfile) {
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

/// Which copy runs this watch: `Some` ends this process's watch.
fn settle(w: &Watch, pace: &mut Pace) -> Result<(), Option<u8>> {
    match watch::install_plan(&w.site, w.host, &w.root) {
        Install::Stay => Ok(()),
        Install::Reexec { root, message } => {
            w.tell(&message);
            pace.outage_over(w, "another watchman took over");
            reexec(w, &root).map_or(Ok(()), |code| Err(Some(code)))
        }
        Install::Pending { reason, message } => {
            w.note("install-pending", reason);
            w.log(&format!("{message} — checking once more on the next wake"));
            Err(None)
        }
        Install::StandDown { reason, message } => {
            let cmd = nightshift_infra::watchman_start::command(&w.site, Some(&w.root));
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

/// Why the watch ends with a shift that is over for `why`.
fn over(why: &str) -> &'static str {
    match why {
        "ticked" => "completed",
        "deadline" => "deadline",
        _ => "owner-stop",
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
    revive_or_stand_by(w, h, pace)
}

/// Why the shift is over, when it is: an order to stop, every item ticked, or the deadline.
fn shift_over(w: &Watch) -> Option<&'static str> {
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
fn clock_out_waits(w: &mut Watch, h: &mut dyn WatchHost, pace: &mut Pace) -> bool {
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
    match verdict.as_str() {
        "alive" => pace.limit_far_reset = None,
        "wait" | "auto-continue" | "idle" | "limited" => {
            if pace.limit_far_reset.is_none() {
                let far = reset.unwrap_or_else(|| coordinator::limit_reset(w.host, &record));
                if coordinator::reset_too_far(&w.site, far) {
                    pace.limit_far_reset = Some(far);
                }
            }
            if pace.limit_far_reset.is_some() {
                verdict = "limit-far".into();
            }
        }
        _ => {}
    }
    let detail = reset.take().map_or_default(|r| r.to_string());
    if matches!(verdict.as_str(), "wedge" | "limited" | "dead" | "idle") {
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
            pace.seen_running = Some(nightshift_infra::clock::epoch_now());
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
            let when = nightshift_infra::clock::local_time(
                far,
                nightshift_infra::clock::Precision::Minute,
            )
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
