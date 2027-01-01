//! The system's Trash, from which a person can put back what was moved there.

use std::io;
use std::path::{Path, PathBuf};

/// The Trash of the person who runs the program.
pub trait Trash: Send + Sync {
    /// Whether the system has a Trash for what is at `path`.
    fn takes(&self, path: &Path) -> bool;
    /// Moves each of `sets` there, one answer for each. A set goes whole: when a path of it cannot be
    /// moved, those before it are put back where they were.
    fn put(&self, sets: &[Vec<PathBuf>]) -> Vec<io::Result<()>>;
}
