//! What an apply of `ns migrate-state` leaves for the model to finish, and the lines that end it:
//! the filed shifts with no history entry by name, then what is left with the guide to follow, or
//! that the migration is complete.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::installed::plugin;
use crate::project::site::Site;
use crate::record::older_records;
use nightshift_domain::migrate::Record;

use crate::app::history;

/// The page that says how to finish, in the plugin's folder.
const PAGE: &str = "skills/nightshift/references/history/old-records.md";
const COMPLETE: &str = "The migration is complete: every filed shift has its history entry, and every record has its place.";

/// Where an agent reads how to finish what is left.
fn guide() -> String {
    let page = plugin::root().map_or_else(|| PathBuf::from(PAGE), |root| root.join(PAGE));
    format!(
        "Bring old records up to date: follow the \"Bring old records up to date\" section of the Archive skill, whose page is {}. It says how to settle each record named above, what to fill in and where each fact may come from.",
        page.display()
    )
}

/// The work an apply left.
#[derive(Default)]
pub(super) struct Left {
    /// The apply moved or rewrote a record, so paths written in the others may be old.
    rewrote: bool,
    /// The folders of the filed shifts that have no history entry.
    no_entry: Vec<String>,
    /// How many planning notes are, or may be, a shift's and are not filed with it. The plan names
    /// each one.
    notes: usize,
    /// How many records nothing could place. The plan names each one.
    unplaced: usize,
    /// How many files stay because another file holds their place. The plan names each one.
    stay: usize,
}

impl Left {
    /// What is left in `workspace` now that `plan` was applied.
    ///
    /// # Errors
    /// The archive, its history index or a planning note cannot be read.
    pub(super) fn after(workspace: &Path, plan: &[Record]) -> Result<Self, String> {
        // The apply may have changed the settings that say where records are.
        let site = Site::open(workspace, None)
            .map_err(|e| format!("the layout table cannot be read: {e}"))?;
        let no_entry = history::without_entry(workspace).map_err(|e| e.to_string())?;
        let notes = older_records::read(&site)?
            .iter()
            .filter(|note| note.shift().is_some() || note.unsure())
            .count();
        Ok(Self {
            rewrote: plan.iter().any(rewrites),
            no_entry,
            notes,
            unplaced: plan
                .iter()
                .filter(|r| matches!(r, Record::Unplaced(_)))
                .count(),
            stay: plan
                .iter()
                .filter(|r| matches!(r, Record::Stays(..)))
                .count(),
        })
    }

    /// The lines that end the apply.
    pub(super) fn said(&self) -> String {
        let mut out = String::new();
        for folder in &self.no_entry {
            put!(out, "  left      {folder} (no history entry)\n");
        }
        let counts = [
            counted(
                self.no_entry.len(),
                "filed shift has no history entry",
                "filed shifts have no history entry",
            ),
            counted(
                self.notes,
                "planning note is not filed",
                "planning notes are not filed",
            ),
            counted(
                self.unplaced,
                "record could not be placed",
                "records could not be placed",
            ),
            counted(
                self.stay,
                "file stays where another file holds its place",
                "files stay where another file holds their place",
            ),
        ];
        let counts: Vec<String> = counts.into_iter().flatten().collect();
        if !counts.is_empty() {
            put!(out, "Work is left: {}. {}\n", counts.join(", "), guide());
        } else if self.rewrote {
            put!(out, "{}\n", guide());
        } else {
            put!(out, "{COMPLETE}\n");
        }
        out
    }
}

/// Whether `record` moves a record or writes one again.
fn rewrites(record: &Record) -> bool {
    matches!(
        record,
        Record::Move(..) | Record::Link(..) | Record::Path(..) | Record::Page(_)
    )
}

/// How many there are, in words; `None` when there is none.
fn counted(many: usize, one: &str, several: &str) -> Option<String> {
    match many {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{many} {several}")),
    }
}
