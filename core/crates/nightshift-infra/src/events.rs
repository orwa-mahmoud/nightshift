//! A run's event logs on disk: `events/<writer>.jsonl` in the run's own folder, one stream per
//! writer, appended to and never rewritten. Reading merges every stream of the run.

use std::fs;
use std::io::{self, Write as _};
use std::path::Path;

use nightshift_domain::events::{merge, stream_name, Event, Kind, Merged};
use serde_json::{Map, Value};

use crate::site::Site;

/// What an event says, before it is given its id and time.
pub struct Note<'a> {
    pub kind: Kind,
    pub worker: &'a str,
    pub item: &'a str,
    pub reason: &'a str,
    pub data: Map<String, Value>,
}

/// Append `note` to `writer`'s stream of `site`'s run, now, with a fresh id; `None` for a
/// workspace whose layout keeps no event logs (one Start has not yet migrated).
///
/// # Errors
/// The stream cannot be written.
pub fn append(site: &Site, writer: &str, note: Note<'_>) -> io::Result<Option<Event>> {
    append_as(site, writer, note, None)
}

/// Append `note` under the id `id` when the thing it records has one of its own, so recording it
/// twice leaves two identical events a reader counts once; a fresh id otherwise.
///
/// # Errors
/// The stream cannot be written.
pub fn append_as(
    site: &Site,
    writer: &str,
    note: Note<'_>,
    id: Option<String>,
) -> io::Result<Option<Event>> {
    let Some(dir) = site.path("events") else {
        return Ok(None);
    };
    fs::create_dir_all(&dir)?;
    if let Some(named) = &id {
        // Already recorded under its own id: a second copy would differ only in its time.
        let held = fs::read_to_string(dir.join(stream_name(writer))).unwrap_or_default();
        if held.contains(&format!("\"id\":{}", Value::from(named.as_str()))) {
            return Ok(None);
        }
    }
    let event = Event {
        id: id.unwrap_or_else(crate::ids::random_id),
        at: crate::clock::epoch_now(),
        kind: note.kind,
        worker: note.worker.to_owned(),
        item: note.item.to_owned(),
        reason: note.reason.to_owned(),
        data: note.data,
    };
    let file = dir.join(stream_name(writer));
    if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::other(format!("{} is a link", file.display())));
    }
    let mut stream = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)?;
    stream.write_all(format!("{}\n", event.line()).as_bytes())?;
    Ok(Some(event))
}

/// Append `note`, and say on stderr when it could not be: an event a hook or the watchman failed
/// to record must not stop the work it describes.
pub fn record(site: &Site, writer: &str, note: Note<'_>) {
    let kind = note.kind.word();
    if let Err(e) = append(site, writer, note) {
        eprintln!("nightshift: the {kind} event was not recorded for {writer}: {e}");
    }
}

/// A note with nothing but its kind and the worker and item it concerns.
#[must_use]
pub fn note<'a>(kind: Kind, worker: &'a str, item: &'a str, reason: &'a str) -> Note<'a> {
    Note {
        kind,
        worker,
        item,
        reason,
        data: Map::new(),
    }
}

/// This computer's id among the machines that share a workspace: a random id kept once in the
/// person's own config folder, so two machines syncing one folder never write the same stream.
#[must_use]
pub fn machine() -> String {
    let Some(file) = crate::paths::user_folder().map(|f| f.join("machine-id")) else {
        return "machine".to_owned();
    };
    if let Ok(id) = fs::read_to_string(&file) {
        let id = id.trim();
        if !id.is_empty() {
            return id.to_owned();
        }
    }
    let id = crate::ids::random_id();
    let made = file
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&file, format!("{id}\n")));
    if let Err(e) = made {
        eprintln!(
            "nightshift: the machine id was not kept at {}: {e}",
            file.display()
        );
    }
    id
}

/// The stream a `role` writes on this machine: the hooks of one session, one host's watchman,
/// the command line.
#[must_use]
pub fn writer(role: &str) -> String {
    format!("{role}-{}", machine())
}

/// Every stream of `site`'s run, merged; empty when the run has none.
#[must_use]
pub fn read(site: &Site) -> Merged {
    site.path("events")
        .map_or_else(Merged::default, |dir| read_folder(&dir))
}

/// Every stream in the events folder `dir`, merged; empty when it holds none.
#[must_use]
pub fn read_folder(dir: &Path) -> Merged {
    let mut streams: Vec<(String, String)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".jsonl"))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            match fs::read_to_string(e.path()) {
                Ok(text) => Some((name, text)),
                Err(err) => {
                    eprintln!("nightshift: the event stream {name} was not read: {err}");
                    None
                }
            }
        })
        .collect();
    streams.sort();
    merge(&streams)
}
