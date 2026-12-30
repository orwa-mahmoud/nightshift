//! What each live shift has waiting for the person: its open decisions and its open findings,
//! counted from the project's own lists of both, so a shift and its project never disagree.

use std::path::Path;

use crate::project::site::Site;
use crate::record::findings::{self, Found};
use nightshift_domain::plan_records::Decision;

use super::shifts::{self, Role, Shift};

/// How many decisions of a shift wait for an answer, and how many of its findings are open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Waits {
    pub decisions: usize,
    pub findings: usize,
}

/// Everything a project has open, read once for all of its shifts.
#[derive(Debug, Default)]
pub struct OpenWork {
    decisions: Vec<Decision>,
    findings: Vec<Found>,
}

impl OpenWork {
    /// The open decisions and findings of the project at `project`.
    ///
    /// # Errors
    /// The project's decisions or snag logs cannot be read.
    pub fn of(project: &Path) -> Result<Self, String> {
        let undecided = shifts::undecided(project).map_err(|e| format!("{e:?}"))?;
        Self::among(project, undecided)
    }

    /// [`OpenWork::of`], for a caller that has read [`shifts::undecided`] already.
    ///
    /// # Errors
    /// The project's snag logs cannot be read.
    pub fn among(project: &Path, undecided: Vec<Decision>) -> Result<Self, String> {
        let site = Site::open(project, None).map_err(|e| format!("{e:?}"))?;
        let mut decisions = undecided;
        decisions.retain(|d| !d.archived);
        Ok(Self {
            decisions,
            findings: findings::open(&site)?,
        })
    }

    /// What `shift` has waiting, its agents' decisions with its own; `None` while nothing does, for
    /// an agent, and for a filed shift, whose open work is the project's.
    #[must_use]
    pub fn waits_of(&self, project: &Path, shift: &Shift) -> Option<Waits> {
        if shift.role != Role::Shift || shift.archive.is_some() {
            return None;
        }
        let waits = Waits {
            decisions: shifts::parked_for(project, shift, &self.decisions).count(),
            findings: self
                .findings
                .iter()
                .filter(|found| found.shift == shift.live_name)
                .count(),
        };
        (waits != Waits::default()).then_some(waits)
    }
}
