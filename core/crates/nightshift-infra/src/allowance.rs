//! What each host says is left of its subscription, read from the records Nightshift already
//! looks at and kept in the shift's event logs, one event per change. Nothing is asked of a host
//! or a model to learn it.

use std::io;
use std::path::Path;

use nightshift_domain::allowance::{changes, last_readings, Observation, Origin, Seen, Source};
use nightshift_domain::allowance::{Availability, Reading};

use crate::host_adapter::HostAdapter;
use crate::site::Site;
use crate::{clock, events};

/// The end of a record the readers look at: what the host said since the last tool call.
const TAIL_BYTES: u64 = 262_144;

/// The end of the record at `path`; empty when it is not a plain file.
pub(crate) fn tail(path: &Path) -> String {
    crate::limits::tail(path, TAIL_BYTES).unwrap_or_default()
}

/// The last line of the record at `path` that is not blank, and when the record was last written.
pub(crate) fn last_line(path: &Path) -> Option<(String, i64)> {
    let line = tail(path)
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .map(str::to_owned)?;
    let written = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let at = written
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((line, i64::try_from(at).ok()?))
}

/// The role the streams of observations are named for.
pub const STREAM: &str = "allowance";

/// The stream the observations of this machine go to.
fn stream() -> String {
    events::writer(STREAM)
}

/// Every observation of `site`'s shift, oldest first, from each machine that worked on it.
#[must_use]
pub fn read(site: &Site) -> Vec<Observation> {
    events::read(site)
        .events
        .iter()
        .filter_map(Observation::of)
        .collect()
}

/// Every observation in the events folder `dir`, oldest first, each with its event's id.
#[must_use]
pub fn told_in(dir: &Path) -> Vec<(String, Observation)> {
    events::read_streams(dir, STREAM)
        .events
        .iter()
        .filter_map(|e| Some((e.id.clone(), Observation::of(e)?)))
        .collect()
}

/// Record what `record`, the conversation of `session`, says is left, with the account its host
/// is signed in to. `working` is whether the session is at work now, as a tool call shows.
///
/// # Errors
/// The shift's event log could not be read or written.
pub fn observe(
    site: &Site,
    adapter: &dyn HostAdapter,
    session: &str,
    record: &Path,
    working: bool,
) -> io::Result<()> {
    let account = adapter.allowance_account(site, session);
    let seen = Seen {
        source: Source::new(adapter.name(), account.as_deref(), session),
        worker: session,
        origin: Origin::Record,
        now: clock::epoch_now(),
        working,
    };
    write(site, adapter, record, &seen)
}

/// Record what a headless worker of `session` printed to `log`. The process that reads the log is
/// not the worker's, so it cannot say which account the worker used.
///
/// # Errors
/// The shift's event log could not be read or written.
pub fn observe_output(
    site: &Site,
    adapter: &dyn HostAdapter,
    session: &str,
    log: &Path,
) -> io::Result<()> {
    let seen = Seen {
        source: Source::new(adapter.name(), None, session),
        worker: session,
        origin: Origin::WorkerOutput,
        now: clock::epoch_now(),
        working: false,
    };
    write(site, adapter, log, &seen)
}

fn write(site: &Site, adapter: &dyn HostAdapter, record: &Path, seen: &Seen<'_>) -> io::Result<()> {
    let Some(dir) = site.path("events") else {
        return Ok(());
    };
    let stream = stream();
    let history: Vec<Observation> = events::read_stream(&dir, &stream)?
        .iter()
        .filter_map(Observation::of)
        .collect();
    let limited: Vec<Reading> = last_readings(&history, &seen.source)
        .into_iter()
        .filter(|r| r.availability == Availability::Limited)
        .collect();
    for change in changes(&history, seen, &adapter.allowance(record, &limited)) {
        events::append_event(&dir, &stream, &change.event())?;
    }
    Ok(())
}
