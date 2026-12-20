//! Who commits a Builder's work, as the plan's `Commits:` line under `## Shift` says: each Builder
//! on its own branch, or the Coordinator there once it was reviewed.

use crate::plan_edit::{self, Edit, ShiftLine};
use crate::shift_choices::{said, HEADING};

pub(crate) const LINE: &str = "Commits";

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
        Self::said(text).unwrap_or_default()
    }

    /// Who the punch list `text` names; `None` when it has no such line, or one that names neither.
    #[must_use]
    pub fn said(text: &str) -> Option<Self> {
        let section = plan_edit::section_text(text, HEADING).unwrap_or_default();
        let who = said(&section, LINE)?.to_lowercase();
        if who.contains("coordinator") {
            Some(Self::Coordinator)
        } else {
            who.contains("builder").then_some(Self::Builders)
        }
    }

    /// The choice as the app and the line name it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Builders => "builders",
            Self::Coordinator => "coordinator",
        }
    }

    /// The choice its key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Builders, Self::Coordinator]
            .into_iter()
            .find(|c| c.key() == key)
    }

    /// The edit that writes `to` on a plan; `None` takes the line off.
    #[must_use]
    pub fn edit(to: Option<Self>) -> Edit {
        Edit::Shift {
            set: vec![ShiftLine {
                name: LINE,
                earlier: None,
                words: to.map_or_default(|c| c.key().to_owned()),
            }],
        }
    }
}
