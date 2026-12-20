//! Who commits a Builder's work, as the plan's `Commits:` line under `## Shift` says: each Builder
//! on its own branch, or the Coordinator there once it was reviewed.

use crate::plan_edit;
use crate::shift_choices::{said, HEADING};

const LINE: &str = "Commits";

/// Who makes the commits on a Builder's branch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Commits {
    /// The Builder commits as it works.
    #[default]
    Builders,
    /// The Builder leaves its edits, and the Coordinator commits them on that branch.
    Coordinator,
}

impl Commits {
    /// What the punch list `text` says; the Builders when it says nothing.
    #[must_use]
    pub fn of(text: &str) -> Self {
        let section = plan_edit::section_text(text, HEADING).unwrap_or_default();
        match said(&section, LINE) {
            Some(who) if who.to_lowercase().contains("coordinator") => Self::Coordinator,
            _ => Self::Builders,
        }
    }
}
