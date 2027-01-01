//! An index of a project's decisions, built from its records and safe to delete.

use std::any::Any;
use std::path::Path;

use nightshift_domain::plan_records::Decision;
use nightshift_domain::ports::record_index::RecordIndex;
pub use nightshift_domain::ports::record_index::{Query, Sort, Stamp};

use super::ports;

/// A project's index, open.
pub struct Index(Box<dyn RecordIndex>);

impl Index {
    /// Open the index at `file`, making it when it is not there.
    ///
    /// # Errors
    /// It cannot be made or opened.
    pub fn open(file: &Path) -> Result<Self, String> {
        ports().record_indexes.open(file).map(Self)
    }

    /// Bring the index up to the records `stamps` names, reading with `read` those that changed;
    /// gives how many it read.
    ///
    /// # Errors
    /// A record cannot be read, or the index cannot be written.
    pub fn refresh(
        &mut self,
        stamps: &[Stamp],
        mut read: impl FnMut(&str) -> Result<Vec<Decision>, String>,
    ) -> Result<usize, String> {
        self.0.refresh(stamps, &mut read)
    }

    /// The decisions `query` asks for, in the order it asks for.
    ///
    /// # Errors
    /// The index cannot be read.
    pub fn decisions(&self, query: &Query) -> Result<Vec<Decision>, String> {
        self.0.decisions(query)
    }
}

/// Delete the index at `file`; one that is not there is already gone.
///
/// # Errors
/// It is there and cannot be removed.
pub fn remove(file: &Path) -> Result<(), String> {
    ports().record_indexes.remove(file)
}

/// Delete the index at `file` for good, once it is free, with the lock beside it.
///
/// # Errors
/// It cannot be held or removed.
pub fn forget(file: &Path) -> Result<(), String> {
    ports().record_indexes.forget(file)
}

/// Wait for the index at `file` to be free and hold it until the answer is dropped.
///
/// # Errors
/// It cannot be held.
pub fn hold(file: &Path) -> Result<Box<dyn Any>, String> {
    ports().record_indexes.hold(file)
}
