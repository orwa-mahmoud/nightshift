//! What the watchman asks of the agent it watches, and what came of starting or ending it.

use std::path::Path;

use crate::crew::agent_news::News;
use crate::host::hosts;
use crate::shift::idle;
use crate::shift::lease;
use crate::shift::shift_records;
use crate::system::agent_records;
use crate::system::fs::OnDisk as _;
use crate::system::process;
use crate::system::process::Alive;

use super::watched::{touch, Watch};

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
    /// What the shift's agents did that its session cannot have heard, on a host where the end of a
    /// command left running does not bring the session back; empty for nothing.
    fn unheard(&self, _w: &Watch) -> Vec<News> {
        Vec::new()
    }
    /// Bring the session back for what it has not heard. Whether it goes on.
    fn call_back(&mut self, _w: &mut Watch) -> bool {
        false
    }
    /// Whether this wake holds without a verdict.
    fn hold(&mut self, _w: &mut Watch) -> bool {
        false
    }
}

/// A record's size at the wake's baseline, to tell whether it grew since.
#[derive(Default)]
pub struct Baseline(Option<u64>);

fn size(path: &str) -> Option<u64> {
    let path = Path::new(path);
    agent_records::kept(path)
        .holds_file()
        .then(|| agent_records::length(path).ok())?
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

/// The processes of a host's sessions that run as one of `names` and work in the project; `None`
/// when the processes cannot be read.
fn sessions_in_project(w: &Watch, programs: &Programs, names: &[&str]) -> Option<Vec<u32>> {
    let project = w.project.display().to_string();
    let mut found = Vec::new();
    for name in names {
        let here = process::named(name)?.into_iter().filter(|pid| {
            process::cwd(pid).as_deref() == Some(project.as_str())
                && !process::command_line(pid).is_some_and(|line| (programs.is_service)(&line))
        });
        found.extend(here.filter_map(|pid| pid.parse::<u32>().ok()));
    }
    Some(found)
}

/// How a host shows up among processes: the programs its sessions run as, the one whose process tree
/// marks the recorded session's own, and which command lines are a service that outlives every
/// session.
pub struct Programs {
    pub names: &'static [&'static str],
    pub tree: &'static str,
    pub is_service: fn(&str) -> bool,
}

/// The verdict of a host known by its process alone: whether it `moved` first, then the recorded
/// process (idle-checked unless `peek`), then a live session of the host elsewhere in the
/// project.
pub fn process_verdict(
    w: &Watch,
    programs: &Programs,
    record: &str,
    moved: bool,
    peek: bool,
) -> (String, Option<i64>) {
    if moved {
        return ("alive".into(), None);
    }
    let (pid, _) = w.recorded_pid();
    let rec = w.recorded_alive();
    let in_project = sessions_in_project(w, programs, programs.names);
    if rec == Alive::Yes {
        let roots: Vec<u32> = pid.parse().into_iter().collect();
        if sessions_in_project(w, programs, &[programs.tree])
            .is_some_and(|sessions| idle::any_outside_tree(&sessions, &roots))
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
    if in_project.as_ref().is_some_and(|s| !s.is_empty()) {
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
