//! Files that another program holds open, where that keeps them from being moved.

use std::io;
use std::path::Path;

pub use nightshift_domain::ports::open_files::HeldOpen;

use super::ports;

/// A file under `folder` that another program still holds open after a moment's wait.
#[must_use]
pub fn held_in(folder: &Path) -> Option<HeldOpen> {
    ports().open_files.held_in(folder)
}

/// `act`, tried again for a moment while the system says a file is in use.
///
/// # Errors
/// What `act` answered last.
pub fn patiently(mut act: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    ports().open_files.patiently(&mut act)
}
