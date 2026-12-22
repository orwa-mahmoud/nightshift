//! The shift log: one line per event, stamped to the second in local time. Agents write lines in
//! it too, so the runtime keeps a digest of each line of its own beside the log.

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

use nightshift_domain::outage;
use nightshift_domain::progress::digest;

use crate::clock::{local_now, Precision};
use crate::revise::revise;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// Append `line` to the shift log, creating its folder. Nothing when the workspace has no state
/// folder any more: a removed workspace ends the shift.
///
/// # Errors
/// The log cannot be opened or written.
pub fn append(site: &Site, line: &str) -> io::Result<()> {
    append_stamped(site, &format!("{} · {line}", local_now(Precision::Second)))
}

/// Append `line`, which opens with its own time: what happened earlier than it is told.
fn append_stamped(site: &Site, line: &str) -> io::Result<()> {
    if !site.state().root().is_dir() {
        return Ok(());
    }
    let Some(log) = site.path("shift-log") else {
        return Ok(());
    };
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)?;
    }
    // The digest goes first: a line in the log is never taken for an agent's.
    if let Some(own) = site.path("shift-log-own") {
        let digests = line
            .lines()
            .fold(String::new(), |out, l| out + &digest(l.trim_end()) + "\n");
        append_to(&own, &digests)?;
    }
    append_to(&log, &format!("{line}\n"))
}

fn append_to(path: &Path, text: &str) -> io::Result<()> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// Append a line that opens with its own time, saying on stderr when the log could not take it.
pub fn note_stamped(site: &Site, line: &str) {
    if let Err(e) = append_stamped(site, line) {
        eprintln!("nightshift: the shift log was not written ({line}): {e}");
    }
}

/// Tell each outage in the log in its two lines, where an older log has several for every try. A
/// log that cannot be rewritten, or that somebody is writing to, stays as it is.
pub fn fold_outages(site: &Site) {
    let Some(log) = site.path("shift-log").filter(|p| is_plain_file(p)) else {
        return;
    };
    let folded = fs::read_to_string(&log).and_then(|text| {
        let short = outage::fold(&text);
        if short != text {
            revise(&log, text.as_bytes(), Some(short.as_bytes()))?;
        }
        Ok(())
    });
    if let Err(e) = folded {
        eprintln!("nightshift: {} was not shortened: {e}", log.display());
    }
}

/// As [`note`], unless the log says it already.
pub fn note_once(site: &Site, line: &str) {
    let said = site
        .path("shift-log")
        .and_then(|log| fs::read_to_string(log).ok())
        .is_some_and(|text| text.lines().any(|l| l.ends_with(&format!(" · {line}"))));
    if !said {
        note(site, line);
    }
}

/// Append `line`, saying on stderr when the log could not take it: a lost line never stops the
/// work that wrote it.
pub fn note(site: &Site, line: &str) {
    if let Err(e) = append(site, line) {
        eprintln!("nightshift: the shift log was not written ({line}): {e}");
    }
}
