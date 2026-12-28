//! Files that a program holds open, where that keeps others from moving or removing them.

use std::io;
use std::path::{Path, PathBuf};

/// A file that a program holds open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldOpen {
    pub file: PathBuf,
    /// The program that holds it, when the system names it.
    pub by: Option<String>,
}

/// Which files are open elsewhere.
pub trait OpenFiles: Send + Sync {
    /// The first file in `folder` that another program keeps open and so keeps in place.
    fn held_in(&self, folder: &Path) -> Option<HeldOpen>;
    /// Do `act`, again for a moment while another program has the file open.
    ///
    /// # Errors
    /// What `act` answered last.
    fn patiently(&self, act: &mut dyn FnMut() -> io::Result<()>) -> io::Result<()>;
}
