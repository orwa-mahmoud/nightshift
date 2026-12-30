//! The shift one watchman watches: its records, its log, and the agent's processes.

use crate::system::fs::OnDisk as _;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::crew::worker::last_words;
use crate::host::hosts;
use crate::host::prompt::Prompt;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::idle;
use crate::shift::lease;
use crate::shift::punch_file;
use crate::shift::revival::{Child, Revival, LOOK};
use crate::shift::shift_log;
use crate::shift::shift_records;
use crate::shift::watch;
use crate::shift::watch::Growth;
use crate::system::process;
use crate::system::process::Alive;
use nightshift_domain::outage;

use super::host::{Spawned, WatchHost};
use super::pace::slept;
use super::standing_down::waits;
use super::start;

/// What is known of why a try failed.
#[derive(Default)]
pub(super) struct Try {
    /// Why it started no session; empty when it did.
    unstarted: String,
    /// Where in the worker's output its own words begin.
    pub(super) output_from: u64,
    /// How its session's program exited; `None` when none ran to its end.
    pub(super) exit: Option<i32>,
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
    pub(super) given: start::Given,
    pub(super) orders: start::Orders,
    pub tick: PathBuf,
    pub pidfile: PathBuf,
    pub program: PathBuf,
    pub root: PathBuf,
    /// When this watchman started: a pulse older than that is not this watch's evidence.
    pub started: i64,
    pub recovery_refused: bool,
    /// What [`Watch::tell`] said since the shift last moved.
    pub(super) told: RefCell<BTreeSet<String>>,
    pub(super) last_try: RefCell<Try>,
    pub transcripts: PathBuf,
    pub(super) growth: Growth,
}

pub(super) fn touch(p: &Path) {
    if let Err(e) = crate::system::fs::write(p, "") {
        eprintln!("nightshift: {} was not written: {e}", p.display());
    }
}

/// One step of a try, kept in the watchman's own log for whoever looks into it.
pub fn detail(line: &str) {
    eprintln!(
        "{} · {line}",
        crate::system::clock::local_now(crate::system::clock::Precision::Second)
    );
}

impl Watch {
    pub fn log(&self, line: &str) {
        shift_log::note(&self.site, line);
    }

    /// Tell the owner `message`: a notice in the shift, and their own notify command.
    pub fn tell_owner(&self, message: &str) {
        crate::shift::watch::park_minute(&self.site, message);
        if self.notify.is_empty() {
            return;
        }
        if let Some(wrong) = crate::shift::notify::ring(&self.notify, message) {
            self.log(&format!("watchman: {wrong}"));
        }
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
            Child::Exited(status) => {
                self.last_try.borrow_mut().exit = Some(status);
                return None;
            }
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
        self.run_child_seen(r, &mut || {})
    }

    /// [`Watch::run_child`], with `seen` called at each look at the session while it runs.
    pub fn run_child_seen(&self, r: &Revival<'_>, seen: &mut dyn FnMut()) -> Child {
        let output = self
            .path("worker-output")
            .map_or_default(|p| p.display().to_string());
        let look = LOOK.as_secs();
        let mut looked = crate::system::clock::epoch_now();
        let mut spell = idle::Spell::default();
        crate::shift::revival::run_child(&self.site, r, &mut |pid| {
            let now = crate::system::clock::epoch_now();
            let before = std::mem::replace(&mut looked, now);
            seen();
            slept(self, look, before, now);
            // Neither a sleep nor a wait for agents is idleness.
            if idle::computer_slept(look, before, now) || waits(self).is_some() {
                spell = idle::Spell::default();
                return;
            }
            let fresh = !watch::pulse_stale(&self.site, self.interval_min, Some(self.started));
            spell.look(&self.site, &output, fresh, pid);
        })
    }

    pub(super) fn begin_try(&self) {
        let output = self
            .path("worker-output")
            .and_then(|p| crate::system::fs::metadata(p).ok());
        *self.last_try.borrow_mut() = Try {
            unstarted: String::new(),
            output_from: output.map_or(0, |m| m.len()),
            exit: None,
        };
    }

    /// The try brought the session back where it was open, and no program of its own ran. `error` is
    /// what its last turn had failed on, empty when it had come to its end.
    pub fn woken(&self, error: &str) {
        let mut last = self.last_try.borrow_mut();
        error.clone_into(&mut last.unstarted);
        last.exit = error.is_empty().then_some(0);
    }

    /// Whether the session of the last try ended as a finished turn does, not by failing.
    pub(super) fn ended_well(&self) -> bool {
        self.last_try.borrow().exit == Some(0)
    }

    /// Why the last try failed.
    pub(super) fn cause(&self) -> String {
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

    pub(super) fn path(&self, key: &str) -> Option<PathBuf> {
        self.site.path(key)
    }

    pub(super) fn plain(&self, key: &str) -> bool {
        self.path(key).is_some_and(|p| is_plain_file(&p))
    }

    pub(super) fn exists(&self, key: &str) -> bool {
        self.path(key).is_some_and(|p| p.holds_file())
    }

    pub fn open_boxes(&self) -> Option<usize> {
        self.path("punch-list")
            .and_then(|p| punch_file::count(&p, ' '))
    }

    pub fn session(&self) -> String {
        shift_records::session_line(&self.site, 1)
    }

    pub(super) fn all_done(&self) -> bool {
        crate::shift::closing::shift_done(&self.site)
    }

    pub(super) fn deadline_passed(&self) -> bool {
        crate::shift::deadline::in_force(&self.site)
            .is_some_and(|t| crate::system::clock::epoch_now() >= t)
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
        lease::load(&self.site).is_some_and(|l| crate::shift::fence::lease_pid_live(&l))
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
            if crate::shift::fence::lease_pid_live(&l) && l.pid != pid {
                pids.extend(l.pid.parse::<u32>().ok());
            }
        }
        pids
    }

    /// Refuse a revival under `scope`, saying why and what the owner can do. It ends the round of
    /// tries: the next one would be refused the same.
    pub fn refuse_scope(&mut self, scope: &str) {
        self.recovery_refused = true;
        let refusal = crate::shift::recovery::refusal(scope).unwrap_or_default();
        self.tell(&format!(
            "watchman: {refusal}. Recovery cannot restore this configured scope."
        ));
        self.tell(&format!(
            "watchman: the work is untouched. {}",
            crate::shift::recovery::repair(&self.site, scope)
        ));
        self.did_not_start(&refusal);
        self.note("recovery-scope-unavailable", "");
    }

    /// Let the pid file go, when it is this watchman's.
    pub(super) fn let_go(&self) {
        if watch::holds(&self.pidfile) {
            if let Err(e) = crate::system::fs::remove_file(&self.pidfile) {
                eprintln!(
                    "nightshift: {} was not removed: {e}",
                    self.pidfile.display()
                );
            }
        }
    }

    /// Refresh the work-target link a revival starts in.
    pub fn link_work_target(&self) {
        if let Err(e) = crate::project::setup::ensure_work_target_link(&self.site) {
            eprintln!("nightshift: the work-target link was not refreshed: {e}");
        }
    }

    pub(super) fn limit_record(&self, h: &dyn WatchHost) -> PathBuf {
        let t = h.transcript(self);
        PathBuf::from(if t.is_empty() {
            shift_records::session_line(&self.site, 2)
        } else {
            t
        })
    }
}
