//! The system's Trash.

use std::io;
use std::path::{Path, PathBuf};

use super::ports;

/// Whether the system has a Trash for what is at `path`.
#[must_use]
pub fn takes(path: &Path) -> bool {
    ports().trash.takes(path)
}

/// Moves each of `sets` there, one answer for each. A set goes whole or stays where it is.
#[must_use]
pub fn put(sets: &[Vec<PathBuf>]) -> Vec<io::Result<()>> {
    ports().trash.put(sets)
}
