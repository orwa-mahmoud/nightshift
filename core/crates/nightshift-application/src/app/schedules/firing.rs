//! What happens when a schedule's time comes: a prompt is sent, a plan is started, or it waits its turn.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::plan_runs::PlanRun;
use super::request::Place;
use super::starts::{add_start, finish_start, Ending};
use super::wanted::{check, Wanted};
use nightshift_domain::scheduled;
use nightshift_domain::scheduled::Schedule;

use super::{key, ScheduleError, Scheduler};

/// The conversation a prompt's start began.
pub struct PromptSession {
    pub session_id: String,
    /// Says once how the prompt ended, by outcome key: `done`, `failed` or `stopped`.
    pub finished: std::sync::mpsc::Receiver<&'static str>,
    pub stop: Stop,
    pub used: Used,
}

/// What stops a scheduled prompt.
pub(super) type Stop = Arc<dyn Fn() + Send + Sync>;

/// The tokens a scheduled prompt has used, when its agent has said.
type Used = Box<dyn Fn() -> Option<u64> + Send>;

impl Scheduler {
    /// Run a schedule now, as its own time would, overlap rule included.
    ///
    /// # Errors
    /// No such schedule in that place.
    pub fn run_now(self: &Arc<Self>, place: &Place, id: &str) -> Result<(), ScheduleError> {
        let found = self
            .lock()
            .schedules
            .iter()
            .find(|s| s.id == id && Place::of(s) == *place)
            .cloned();
        let s = found.ok_or_else(|| {
            ScheduleError::Invalid(format!(
                "no schedule {id} in {}",
                if place.person {
                    "the person's schedules".to_owned()
                } else {
                    place
                        .project
                        .as_ref()
                        .map_or_default(|p| p.display().to_string())
                }
            ))
        })?;
        self.fire(&s);
        Ok(())
    }

    /// Runs a schedule that came due. A plan's start can take long, as its checks run first, and so
    /// can a cleanup: each goes on beside the timer, so no other schedule waits for it.
    pub(super) fn fire_due(self: &Arc<Self>, s: &Schedule) {
        if !s.starts_plan() && s.kind != scheduled::KIND_CLEAN {
            self.fire(s);
            return;
        }
        let k = key(s);
        if !self.lock().starting.insert(k.clone()) {
            eprintln!(
                "ns ui: the schedule {} came due again while it was starting",
                s.id
            );
            return;
        }
        let (me, s) = (Arc::clone(self), s.clone());
        std::thread::spawn(move || {
            me.fire(&s);
            me.lock().starting.remove(&k);
        });
    }

    fn fire(self: &Arc<Self>, s: &Schedule) {
        let k = key(s);
        let started = crate::system::clock::epoch_now();
        if self.held_back(s, &k, started) {
            return;
        }
        if s.starts_plan() {
            self.fire_plan(s, started);
            return;
        }
        if s.kind == scheduled::KIND_CLEAN {
            Self::fire_clean(s, started);
            return;
        }
        let Some((start_id, prompt)) = self.start_prompt(s, started) else {
            return;
        };
        self.lock()
            .running
            .insert(k.clone(), Arc::clone(&prompt.stop));
        let me = Arc::clone(self);
        let s = s.clone();
        std::thread::spawn(move || me.see_through(&s, &k, &start_id, &prompt));
    }

    /// Whether a schedule that comes due while its last prompt still works waits: queued when it
    /// queues, otherwise recorded as skipped.
    fn held_back(&self, s: &Schedule, k: &str, started: i64) -> bool {
        let mut inner = self.lock();
        if !inner.running.contains_key(k) {
            return false;
        }
        if s.queue {
            inner.queued.insert(k.to_owned());
            return true;
        }
        drop(inner);
        if let Err(e) = add_start(s, started, Some("skipped"), None, None) {
            eprintln!("ns ui: recording a skipped run of {} failed: {e:?}", s.id);
        }
        true
    }

    /// Starts the schedule's prompt and records the start. A prompt that does not start is
    /// recorded as failed; one whose start cannot be recorded is stopped.
    fn start_prompt(&self, s: &Schedule, started: i64) -> Option<(String, PromptSession)> {
        let prompt = match self.launcher.start_prompt(s) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("ns ui: the scheduled prompt {} did not start: {e}", s.id);
                if let Err(e) = add_start(s, started, Some("failed"), None, None) {
                    eprintln!("ns ui: recording the failed run of {} failed: {e:?}", s.id);
                }
                return None;
            }
        };
        match add_start(s, started, None, Some(&prompt.session_id), None) {
            Ok(id) => Some((id, prompt)),
            Err(e) => {
                eprintln!(
                    "ns ui: recording the run of the prompt {} failed, so it is stopped: {e:?}",
                    s.id
                );
                (prompt.stop)();
                None
            }
        }
    }

    /// Waits for a scheduled prompt to end, within the schedule's limit when it has one, records the
    /// end, and fires the schedule again when it came due meanwhile.
    fn see_through(
        self: &Arc<Self>,
        s: &Schedule,
        k: &str,
        start_id: &str,
        prompt: &PromptSession,
    ) {
        let finished = &prompt.finished;
        let limit = s
            .limit_minutes
            .and_then(|m| u64::try_from(m).ok())
            .map(|m| Duration::from_secs(m * 60));
        let outcome = match limit {
            Some(l) => finished.recv_timeout(l).unwrap_or_else(|_| {
                // The stop runs after the lock is let go: it waits for the agent to exit.
                let stop = self.lock().running.get(k).cloned();
                if let Some(stop) = stop {
                    stop();
                }
                "stopped"
            }),
            None => finished.recv().unwrap_or("stopped"),
        };
        self.lock().running.remove(k);
        let ending = Ending {
            at: crate::system::clock::epoch_now(),
            outcome,
            tokens: (prompt.used)(),
        };
        if let Err(e) = finish_start(s, start_id, &ending) {
            eprintln!("ns ui: recording the end of {} failed: {e:?}", s.id);
        }
        if let Some(s) = self.next_queued(k) {
            self.fire(&s);
        }
    }

    /// The schedule under the key `k` as its record stands now, when a run of it waited for the last
    /// one to end. One that was removed meanwhile runs no more.
    pub(super) fn next_queued(&self, k: &str) -> Option<Schedule> {
        let mut inner = self.lock();
        if !inner.queued.remove(k) {
            return None;
        }
        inner.schedules.iter().find(|s| key(s) == k).cloned()
    }

    /// Run Cleaner on the schedule's project, previewing or applying as the schedule says: no
    /// agent starts, and the start is recorded done or failed.
    fn fire_clean(s: &Schedule, started: i64) {
        let Some(project) = &s.project_path else {
            eprintln!("ns ui: the cleanup schedule {} names no project", s.id);
            if let Err(e) = add_start(s, started, Some("failed"), None, None) {
                eprintln!("ns ui: recording the run of {} failed: {e:?}", s.id);
            }
            return;
        };
        let mut args = vec!["clean".to_owned(), "--project".to_owned(), project.clone()];
        if s.clean.as_deref() == Some("apply") {
            args.push("--apply".to_owned());
        }
        let outcome =
            match crate::app::verbs::run_accepted(Path::new(project), &args, &[], |c| c == 0) {
                Ok(_) => "done",
                Err(e) => {
                    eprintln!("ns ui: the scheduled cleanup {} failed: {e:?}", s.id);
                    "failed"
                }
            };
        let recorded = add_start(s, started, Some(outcome), None, None);
        if let Err(e) = recorded {
            eprintln!("ns ui: recording the run of {} failed: {e:?}", s.id);
        }
    }

    fn fire_plan(&self, s: &Schedule, started: i64) {
        let shift = match (&s.project_path, &s.plan) {
            (Some(project), Some(plan)) => check(&Wanted::of(s)).and_then(|seat| {
                let mut env =
                    crate::app::agents::worker_environment(&seat.host, seat.connection.as_deref())?;
                env.extend(crate::attestation::app_env(false));
                let request = crate::app::shift_actions::Start {
                    target: crate::app::shift_actions::Target::Plan(plan.clone()),
                    host: seat.host,
                    connection: seat.connection,
                    background: true,
                    model: seat.model,
                    effort: seat.effort,
                    settings: None,
                    branch: None,
                    branch_instruction: None,
                    trust_folder: false,
                    profile: crate::app::shift_actions::ProfileAsk::Unset,
                };
                crate::app::shift_actions::start(Path::new(project), &request, &env)
                    .map(|started| started.shift)
                    .map_err(|e| format!("{e:?}"))
            }),
            _ => Err(format!(
                "the schedule {} starts a plan but names no project or plan",
                s.id
            )),
        };
        let recorded = match shift {
            Ok(shift) => add_start(s, started, None, None, Some(&shift))
                .map(|run| self.follow(s, PlanRun::of(s, &run, &shift))),
            Err(e) => {
                eprintln!("ns ui: the scheduled plan {} did not start: {e}", s.id);
                add_start(s, started, Some("failed"), None, None).map(drop)
            }
        };
        if let Err(e) = recorded {
            eprintln!("ns ui: recording the run of {} failed: {e:?}", s.id);
        }
    }
}
