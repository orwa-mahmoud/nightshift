//! How much room folders take on the disk. Every size a person sees comes from this one measure.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nightshift_domain::freed::{Freed, Held, Removal};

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

/// Gives `each` every file and folder under `folders`, with the room it takes; a file that was given
/// under another name already takes none.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
pub fn walk(folders: &[PathBuf], mut each: impl FnMut(&Path, u64)) -> io::Result<()> {
    ports().disk.walk(folders, &mut each)
}

/// [`walk`], with whether anything else holds each of them too.
///
/// # Errors
/// A file or a folder cannot be read; the message names it.
pub fn walk_held(folders: &[PathBuf], mut each: impl FnMut(&Path, u64, &Held)) -> io::Result<()> {
    ports().disk.walk_held(folders, &mut each)
}

/// The room of the file, folder or link at `path` itself, and whether anything else holds it too.
///
/// # Errors
/// It cannot be read.
pub fn held(path: &Path) -> io::Result<Held> {
    ports().disk.held(path)
}

/// What removing `path`, with everything in it, gives back; a link goes as itself. What is gone gives
/// back nothing; where it cannot be read nothing is claimed, and standard error says so.
#[must_use]
pub fn freed_by(path: &Path) -> Freed {
    let removal = || {
        let mut removal = Removal::default();
        if path.is_link() {
            removal.take((), held(path)?);
            return Ok(removal);
        }
        walk_held(&[path.to_path_buf()], |_, _, held| removal.take((), *held))?;
        Ok(removal)
    };
    known(path, "gives back", removal().map(Removal::total))
}

/// The room the file or the folder at `path` takes, a link as itself and never what it leads to.
/// What is gone takes none; one that cannot be read counts as none, and standard error says so.
#[must_use]
pub fn taken_by(path: &Path) -> u64 {
    let taken = if path.is_link() {
        held(path).map(|held| held.room)
    } else {
        of(&[path.to_path_buf()])
    };
    known(path, "takes", taken)
}

/// What the disk told of `path`: nothing for what is gone or cannot be read.
fn known<T: Default>(path: &Path, what: &str, told: io::Result<T>) -> T {
    told.unwrap_or_else(|e| {
        if e.kind() != io::ErrorKind::NotFound {
            eprintln!(
                "ns: the room that {} {what} is not known: {e}",
                path.display()
            );
        }
        T::default()
    })
}
