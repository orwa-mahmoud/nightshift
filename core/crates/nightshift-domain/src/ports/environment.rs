//! What the program was started with, and where.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

/// The program's own surroundings.
pub trait Environment: Send + Sync {
    /// The environment variable of this name.
    fn var(&self, name: &OsStr) -> Option<OsString>;
    /// Set an environment variable, for this program and what it starts.
    fn set_var(&self, name: &OsStr, value: &OsStr);
    /// The folder the program works in.
    ///
    /// # Errors
    /// It is gone or cannot be read.
    fn folder(&self) -> io::Result<PathBuf>;
    /// Work in another folder.
    ///
    /// # Errors
    /// It cannot be entered.
    fn enter(&self, folder: &Path) -> io::Result<()>;
    /// Take the environment variable of this name away, for this program and what it starts.
    fn unset(&self, name: &OsStr);
    /// The file the program runs from.
    ///
    /// # Errors
    /// The system does not say.
    fn program(&self) -> io::Result<PathBuf>;
    /// Where temporary files go.
    fn temporary(&self) -> PathBuf;
    /// The program's own process id.
    fn process(&self) -> u32;
    /// The id of the process that started this one; `None` where the system does not say.
    fn parent(&self) -> Option<u32>;
    /// End the program with this status.
    fn leave(&self, status: i32) -> !;
}
