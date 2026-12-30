//! What the program was started with, and where.

use std::env::VarError;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

use super::ports;

/// The variable `name`, as the system holds it.
#[must_use]
pub fn var_os(name: impl AsRef<OsStr>) -> Option<OsString> {
    ports().environment.var(name.as_ref())
}

/// The variable `name`, as text.
///
/// # Errors
/// It is not set, or is not text.
pub fn var(name: impl AsRef<OsStr>) -> Result<String, VarError> {
    var_os(name)
        .ok_or(VarError::NotPresent)?
        .into_string()
        .map_err(VarError::NotUnicode)
}

/// Set the variable `name` for this process and what it starts.
pub fn set_var(name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) {
    ports().environment.set_var(name.as_ref(), value.as_ref());
}

/// Take the variable `name` away from this process and what it starts.
pub fn remove_var(name: impl AsRef<OsStr>) {
    ports().environment.unset(name.as_ref());
}

/// The folder the program works in.
///
/// # Errors
/// It is gone, or cannot be read.
pub fn current_dir() -> io::Result<PathBuf> {
    ports().environment.folder()
}

/// Work in `folder` from now on.
///
/// # Errors
/// It is not there, or cannot be entered.
pub fn set_current_dir(folder: impl AsRef<Path>) -> io::Result<()> {
    ports().environment.enter(folder.as_ref())
}

/// The program's own file.
///
/// # Errors
/// The system does not tell.
pub fn current_exe() -> io::Result<PathBuf> {
    ports().environment.program()
}

/// The folder for what may go at any time.
#[must_use]
pub fn temp_dir() -> PathBuf {
    ports().environment.temporary()
}

/// This process's id.
#[must_use]
pub fn process_id() -> u32 {
    ports().environment.process()
}

/// The id of the process that started this one; `None` where the system does not say.
#[must_use]
pub fn parent_id() -> Option<u32> {
    ports().environment.parent()
}

/// End the program with `status`.
pub fn exit(status: i32) -> ! {
    ports().environment.leave(status)
}
