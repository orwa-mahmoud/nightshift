//! The runs that started a plan's shift. The shift goes on under its own watchman, so what says that
//! such a run ended is the shift: it is armed no more.

use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use nightshift_domain::scheduled::{Schedule, Start};

use super::super::records::RecordError;
use super::super::shifts;
use super::key;
use super::starts::{finish_start, Ending};

/// A run whose shift was at work when the app last looked.
pub(super) struct PlanRun {
    schedule: Schedule,
    run: String,
    project: PathBuf,
    shift: String,
    /// The marker the shift keeps while it is at work.
    armed: PathBuf,
}

impl PlanRun {
    /// The run `run` of `schedule`, which started `shift`; `None` when the schedule has no project.
    pub(super) fn of(
        schedule: &Schedule,
        run: &str,
        shift: &str,
    ) -> Result<Option<Self>, RecordError> {
        let Some(project) = schedule.project_path.as_deref().map(PathBuf::from) else {
            return Ok(None);
        };
        Ok(Some(Self {
            armed: shifts::armed_marker(&project, shift)?,
            schedule: schedule.clone(),
            run: run.to_owned(),
            project,
            shift: shift.to_owned(),
        }))
    }

    /// The run a record tells of, when it started a shift and says nothing of its end.
    pub(super) fn left_open(
        schedule: &Schedule,
        start: &Start,
    ) -> Result<Option<Self>, RecordError> {
        match start.shift.as_deref().filter(|_| start.is_open()) {
            Some(shift) => Self::of(schedule, &start.id, shift),
            None => Ok(None),
        }
    }

    /// Whether both are the same run of the same schedule.
    pub(super) fn is(&self, other: &Self) -> bool {
        self.run == other.run && self.schedule_key() == other.schedule_key()
    }

    pub(super) fn schedule_key(&self) -> String {
        key(&self.schedule)
    }

    pub(super) fn at_work(&self) -> bool {
        self.armed.is_there()
    }

    /// Records how the run ended, as its shift tells it. A shift that is not in the project any more
    /// tells nothing, and its run stays as it is.
    pub(super) fn close(&self) {
        let left = match shifts::left_work(&self.project, &self.shift) {
            Ok(Some(left)) => left,
            Ok(None) => return,
            Err(e) => {
                eprintln!(
                    "ns ui: how the shift {} of the schedule {} ended cannot be read: {e:?}",
                    self.shift, self.schedule.id
                );
                return;
            }
        };
        let ending = Ending {
            at: left.at.unwrap_or_else(crate::system::clock::epoch_now),
            outcome: if left.finished { "done" } else { "stopped" },
            tokens: left.tokens,
        };
        if let Err(e) = finish_start(&self.schedule, &self.run, &ending) {
            eprintln!(
                "ns ui: recording the end of the shift {} for the schedule {} failed: {e:?}",
                self.shift, self.schedule.id
            );
        }
    }
}
