//! How much room folders take on the disk. Every size a person sees comes from this one measure.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::fs::OnDisk as _;
use super::ports;

/// How often the disk of a shift or of a project is measured at most: walking it is slow.
pub const EVERY: Duration = Duration::from_mins(10);

/// The bytes `folders` take together.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
pub fn of(folders: &[PathBuf]) -> io::Result<u64> {
    ports().disk.of(folders)
}

/// Gives `each` every file and folder under `folders`, with the room it takes.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
pub fn walk(folders: &[PathBuf], mut each: impl FnMut(&Path, u64)) -> io::Result<()> {
    ports().disk.walk(folders, &mut each)
}

/// The room that removing the file or folder at `path` gives back.
///
/// # Errors
/// It cannot be asked.
pub fn freed_by(path: &Path) -> io::Result<u64> {
    ports().disk.freed_by(path)
}

/// The room the file or the folder at `path` takes, a link as itself and never what it leads to.
/// What is gone takes none; one that cannot be read counts as none, and standard error says so.
#[must_use]
pub fn taken_by(path: &Path) -> u64 {
    let taken = if path.is_link() {
        freed_by(path)
    } else {
        of(&[path.to_path_buf()])
    };
    match taken {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
        Err(e) => {
            eprintln!("ns: the room {} takes is not known: {e}", path.display());
            0
        }
    }
}
