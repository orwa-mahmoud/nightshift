//! The adapter for what the program was started with.

use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::ports::environment::Environment;

/// This process's own surroundings.
pub struct ProcessEnvironment;

impl Environment for ProcessEnvironment {
    fn var(&self, name: &OsStr) -> Option<OsString> {
        env::var_os(name)
    }

    fn set_var(&self, name: &OsStr, value: &OsStr) {
        env::set_var(name, value);
    }

    fn folder(&self) -> io::Result<PathBuf> {
        env::current_dir()
    }

    fn enter(&self, folder: &Path) -> io::Result<()> {
        env::set_current_dir(folder)
    }

    fn program(&self) -> io::Result<PathBuf> {
        env::current_exe()
    }

    fn temporary(&self) -> PathBuf {
        env::temp_dir()
    }

    fn process(&self) -> u32 {
        std::process::id()
    }

    fn unset(&self, name: &OsStr) {
        std::env::remove_var(name);
    }

    fn parent(&self) -> Option<u32> {
        parent()
    }

    fn leave(&self, status: i32) -> ! {
        std::process::exit(status)
    }
}

#[cfg(unix)]
#[allow(clippy::unnecessary_wraps, reason = "Windows does not say")]
fn parent() -> Option<u32> {
    Some(std::os::unix::process::parent_id())
}

#[cfg(not(unix))]
fn parent() -> Option<u32> {
    None
}
