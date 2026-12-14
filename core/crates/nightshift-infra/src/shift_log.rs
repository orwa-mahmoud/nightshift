//! The shift log: one line per event, stamped to the second in local time.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};

use crate::clock::{local_now, Precision};
use crate::site::Site;

/// Append `line` to the shift log, creating its folder. Nothing when the workspace has no state
/// folder any more: a removed workspace ends the shift.
///
/// # Errors
/// The log cannot be opened or written.
pub fn append(site: &Site, line: &str) -> io::Result<()> {
    if !site.state().root().is_dir() {
        return Ok(());
    }
    let Some(log) = site.path("shift-log") else {
        return Ok(());
    };
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(&log)?;
    writeln!(file, "{} · {line}", local_now(Precision::Second))
}

/// Append `line`, saying on stderr when the log could not take it: a lost line never stops the
/// work that wrote it.
pub fn note(site: &Site, line: &str) {
    if let Err(e) = append(site, line) {
        eprintln!("nightshift: the shift log was not written ({line}): {e}");
    }
}
