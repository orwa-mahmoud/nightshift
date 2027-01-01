//! An index of a project's decisions, built from its records and safe to delete.

use std::any::Any;
use std::path::Path;

use crate::plan_records::Decision;

/// A file that holds decisions as the index is told about it: its path below the records folder,
/// and when and how large the file was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    pub path: String,
    pub modified_ns: i64,
    pub size: i64,
}

/// How decisions are ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// By when they were parked.
    #[default]
    Parked,
    Answered,
    Shift,
    Title,
    State,
}

/// Which decisions are wanted. An empty field asks for nothing in particular.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// The states wanted, as `State::word` spells them; none means every state.
    pub states: Vec<String>,
    /// `Some(true)` only notices, `Some(false)` only decisions, `None` both.
    pub notice: Option<bool>,
    pub shift: String,
    pub item: String,
    pub by: String,
    /// `person` or `agent`; empty asks for either, and for a record that names neither.
    pub decided_by: String,
    /// The first and last day parked, `YYYY-MM-DD`.
    pub parked_from: String,
    pub parked_to: String,
    pub answered_from: String,
    pub answered_to: String,
    /// Words to find in the title and the text.
    pub words: String,
    pub sort: Sort,
    pub descending: bool,
}

impl Sort {
    /// The sort a request names.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "parked" => Some(Self::Parked),
            "answered" => Some(Self::Answered),
            "shift" => Some(Self::Shift),
            "title" => Some(Self::Title),
            "state" => Some(Self::State),
            _ => None,
        }
    }
}

/// The indexes there are, one file each.
pub trait RecordIndexes: Send + Sync {
    /// Open the index at `file`, creating its tables; one written by another version of them is
    /// emptied, to be filled again from the records.
    ///
    /// # Errors
    /// The file cannot be opened or written, with the path.
    fn open(&self, file: &Path) -> Result<Box<dyn RecordIndex>, String>;

    /// Delete the index at `file` with the files SQLite keeps beside it; one that is not there is
    /// already gone.
    ///
    /// # Errors
    /// A file is there and cannot be removed, with its path.
    fn remove(&self, file: &Path) -> Result<(), String>;

    /// Delete the index at `file` for good, once it is free, with the lock beside it.
    ///
    /// # Errors
    /// It cannot be held, or a file is there and cannot be removed, with its path.
    fn forget(&self, file: &Path) -> Result<(), String>;

    /// Wait for this index to be free and hold it until the answer is dropped. Opening, filling,
    /// reading and rebuilding are one piece of work: another request, or another `ns`, that found the
    /// index half built would empty it or take the file away under this one.
    ///
    /// # Errors
    /// The lock beside the index cannot be made or taken, with its path.
    fn hold(&self, file: &Path) -> Result<Box<dyn Any>, String>;
}

/// An open index.
pub trait RecordIndex {
    /// Bring the index in step with the files that exist now: `stamps` names each, and `read` gives
    /// the decisions of one that is new or changed: one, every one a list holds, or none. What a
    /// file no longer on disk held leaves the index. Answers how many decisions were read again.
    ///
    /// # Errors
    /// The index cannot be read or written.
    fn refresh(
        &mut self,
        stamps: &[Stamp],
        read: &mut dyn FnMut(&str) -> Result<Vec<Decision>, String>,
    ) -> Result<usize, String>;

    /// The decisions `query` asks for, in its order; ties fall in id order.
    ///
    /// # Errors
    /// The index cannot be read.
    fn decisions(&self, query: &Query) -> Result<Vec<Decision>, String>;
}
