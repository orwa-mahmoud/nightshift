//! What each host says is left of its subscription, read from the records Nightshift already
//! looks at and kept in the shift's event logs, one event per change. Nothing is asked of a host
//! or a model to learn it.

use std::io;
use std::path::Path;

use nightshift_domain::allowance::{
    self as said, changes, last_readings, Observation, Origin, Seen, Source,
};
use nightshift_domain::allowance::{Availability, Reading};
use nightshift_domain::events::stream_name;

use crate::host_adapter::HostAdapter;
use crate::site::Site;
use crate::{archive, clock, conversations, events};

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
    Some((line, written(path)?))
}

/// When the record at `path` was last written.
pub(crate) fn written(path: &Path) -> Option<i64> {
    let at = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let at = at.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    i64::try_from(at).ok()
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

/// What an agent's hosts said, kept while its folder is made anew: each stream's name and text.
pub struct Kept(Vec<(String, String)>);

/// What was recorded for the agent of `site`, to [`put_back`] once its folder was made anew. An agent
/// started again on an item goes on from what the one before it used up.
#[must_use]
pub fn keep(site: &Site) -> Kept {
    Kept(
        site.path("events")
            .map_or_default(|dir| events::streams(&dir, STREAM)),
    )
}

/// Put back what [`keep`] took.
///
/// # Errors
/// The shift's events folder could not be written.
pub fn put_back(site: &Site, Kept(streams): &Kept) -> io::Result<()> {
    let Some(dir) = site.path("events").filter(|_| !streams.is_empty()) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir)?;
    for (name, text) in streams {
        crate::write::replace(&dir.join(name), text)?;
    }
    Ok(())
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
    write(site, &seen, |limited| adapter.allowance(record, limited))
}

/// What a process other than the agent's own reads of what it printed. It cannot say which account
/// the agent uses; the agent's own hooks may have.
fn printed<'a>(adapter: &dyn HostAdapter, session: &'a str) -> Seen<'a> {
    Seen {
        source: Source::new(adapter.name(), None, session),
        worker: session,
        origin: Origin::WorkerOutput,
        now: clock::epoch_now(),
        working: false,
    }
}

/// Record what a headless worker of `session` printed to `log`.
///
/// # Errors
/// The shift's event log could not be read or written.
pub fn observe_output(
    site: &Site,
    adapter: &dyn HostAdapter,
    session: &str,
    log: &Path,
) -> io::Result<()> {
    write(site, &printed(adapter, session), |limited| {
        adapter.allowance(log, limited)
    })
}

/// Record what the host printed at `at` of its limits in the line `line` of a conversation the app
/// holds in the folder `cwd`, when that conversation, `session`, works a shift. `false` while it
/// works none.
///
/// # Errors
/// The shift's event log could not be read or written.
pub fn observe_chat(
    cwd: &Path,
    adapter: &dyn HostAdapter,
    session: &str,
    line: &str,
    at: i64,
) -> io::Result<bool> {
    let Some(site) = crate::workspace::workspace_root(cwd)
        .ok()
        .and_then(|ws| Site::open(&ws, None).ok())
        .map(|site| site.for_session(session))
        .filter(|site| crate::pulse::usage_wanted(site, session))
    else {
        return Ok(false);
    };
    write(&site, &printed(adapter, session), |_| {
        said::claude_stream(std::iter::once(line), at)
    })?;
    Ok(true)
}

fn write(
    site: &Site,
    seen: &Seen<'_>,
    readings: impl FnOnce(&[Reading]) -> Vec<Reading>,
) -> io::Result<()> {
    let Some(dir) = site.path("events") else {
        return Ok(());
    };
    let stream = stream();
    let label;
    let mut seen = seen.clone();
    if archive::shares(site, &dir.join(stream_name(&stream))) {
        label = conversations::remember(site, &seen.source.host, seen.worker)?;
        seen.worker = &label;
        seen.source = Source::new(&seen.source.host, seen.source.account.as_deref(), &label);
    }
    let history: Vec<Observation> = events::read_stream(&dir, &stream)?
        .iter()
        .filter_map(Observation::of)
        .collect();
    if seen.source.account.is_none() {
        if let Some(source) = said::settled(&history, &seen.source.host, seen.worker) {
            seen.source = source;
        }
    }
    let limited: Vec<Reading> = last_readings(&history, &seen.source)
        .into_iter()
        .filter(|r| r.availability == Availability::Limited)
        .collect();
    for change in changes(&history, &seen, &readings(&limited)) {
        events::append_event(&dir, &stream, &change.event())?;
    }
    Ok(())
}
