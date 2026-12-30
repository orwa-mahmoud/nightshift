//! What the app finds when it opens: starts left open, plans still at work and times that passed.

use std::sync::Arc;

use super::plan_runs::PlanRun;
use super::request::Place;
use super::starts::{add_missed, finish_start, starts, Ending};
use nightshift_domain::scheduled;
use nightshift_domain::scheduled::Schedule;

use super::{changed_at, listing, zone_of, Scheduler};
use crate::app::records::RecordError;

impl Scheduler {
    /// Read the schedules and settle what nobody ran while no app did.
    pub(super) fn settle(self: &Arc<Self>) {
        let (schedules, problems) = listing();
        for (file, reason) in &problems {
            eprintln!("ns ui: a schedule record cannot be read and will not run: {file}: {reason}");
        }
        for s in &schedules {
            self.take_up_left_open(s);
            self.catch_up(s);
        }
        {
            let mut inner = self.lock();
            inner.problems = problems;
            inner.schedules = schedules;
        }
        self.rearm_all();
    }

    /// The runs an earlier app left without an end: a prompt's ended with that app, and a plan's is
    /// followed until its shift leaves its work.
    fn take_up_left_open(&self, s: &Schedule) {
        let runs = starts(&Place::of(s), &s.id).unwrap_or_else(|e| {
            eprintln!("ns ui: reading the runs of {} failed: {e:?}", s.file);
            Vec::new()
        });
        for run in runs.iter().filter(|r| r.is_open()) {
            if run.shift.is_some() {
                self.follow(s, PlanRun::left_open(s, run));
                continue;
            }
            let start = &run.id;
            let ending = Ending {
                at: crate::system::clock::epoch_now(),
                outcome: "stopped",
                tokens: None,
            };
            match finish_start(s, start, &ending) {
                Ok(()) => eprintln!("ns ui: the run {start} of {} was left open when the app last stopped; it is recorded as stopped", s.id),
                Err(e) => eprintln!("ns ui: closing the run {start} of {} failed: {e:?}", s.id),
            }
        }
    }

    /// Follows the run of a plan until its shift leaves its work.
    pub(super) fn follow(&self, s: &Schedule, run: Result<Option<PlanRun>, RecordError>) {
        match run {
            Ok(Some(run)) => {
                let mut inner = self.lock();
                if !inner.plans.iter().any(|known| known.is(&run)) {
                    inner.plans.push(run);
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!(
                "ns ui: the shift the schedule {} started cannot be followed: {e:?}",
                s.id
            ),
        }
    }

    /// Records the end of each plan's run whose shift has left its work.
    pub(super) fn close_plans(&self) {
        let runs = std::mem::take(&mut self.lock().plans);
        let (at_work, over): (Vec<_>, Vec<_>) = runs.into_iter().partition(PlanRun::at_work);
        self.lock().plans.extend(at_work);
        for run in over {
            run.close();
        }
    }

    /// Settles the due times that passed while the app was closed or the computer slept: one start
    /// for them all, or a record that they were missed, as the schedule says.
    pub(super) fn catch_up(self: &Arc<Self>, s: &Schedule) {
        let Some(zone) = zone_of(s) else { return };
        let runs = match starts(&Place::of(s), &s.id) {
            Ok(runs) => runs,
            Err(e) => {
                eprintln!("ns ui: what {} missed is not known: {e:?}", s.file);
                return;
            }
        };
        // Every due time that was missed, none dropped, as one stretch from the first to the
        // last: a long closure is one record, not one file per minute.
        let missed = scheduled::missed(
            s,
            &runs,
            changed_at(s),
            crate::system::clock::epoch_now(),
            zone.as_ref(),
        );
        let Some((first, last)) = missed else {
            return;
        };
        if s.run_missed {
            self.fire_due(s);
            return;
        }
        if let Err(e) = add_missed(s, first, last) {
            eprintln!(
                "ns ui: recording the missed runs of {} from {first} to {last} failed: {e:?}",
                s.id
            );
        }
    }
}
