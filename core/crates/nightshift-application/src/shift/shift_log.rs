//! The shift log: one line per event, stamped to the second in local time. Agents write lines in
//! it too, so the runtime keeps a digest of each line of its own beside the log.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;

use nightshift_domain::outage;
use nightshift_domain::progress::digest;

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::revise::revise;
use crate::record::shared_text::kept;
use crate::system::clock::{local_now, Precision};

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
    if !site.state().root().holds_folder() {
        return Ok(());
    }
    let Some(log) = site.path("shift-log") else {
        return Ok(());
    };
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)?;
    }
    let line = kept(site, &log, line);
    // The digest goes first: a line in the log is never taken for an agent's.
    if let Some(own) = site.path("shift-log-own") {
        let digests = line
            .lines()
            .fold(String::new(), |out, l| out + &digest(l.trim_end()) + "\n");
        crate::system::write::append(&own, &digests)?;
    }
    crate::system::write::append(&log, &format!("{line}\n"))
}

/// What the shift log says, damaged characters replaced; empty when there is none.
#[must_use]
pub fn text(site: &Site) -> String {
    site.path("shift-log")
        .map_or_default(|log| crate::record::record_files::shown(&log))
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
    let said = site.path("shift-log").is_some_and(|log| {
        let told = format!(" · {}", kept(site, &log, line));
        text(site).lines().any(|l| l.ends_with(&told))
    });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_said_once_in_a_log_with_a_damaged_byte() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let state = scratch.path().join(".nightshift");
        fs::create_dir_all(state.join("shifts/night/runtime")).expect("the shift");
        fs::write(state.join("state-version"), "5\n").expect("the version");
        let site = Site::open(scratch.path(), Some("night".to_owned())).expect("the site opens");
        let log = site.path("shift-log").expect("its log");
        fs::write(&log, b"2026-12-25 01:00:00 \xb7 caf\xe9\n").expect("the damaged log");
        note_once(&site, "the limit is reached");
        note_once(&site, "the limit is reached");
        assert_eq!(text(&site).matches("the limit is reached").count(), 1);
    }
}
