//! A shift's event logs on disk: `events/<writer>.jsonl` in the shift's own folder, one stream per
//! writer, appended to and never rewritten. Reading merges every stream of the shift.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io::{self, Write as _};
use std::path::Path;

use nightshift_domain::events::{merge, stream_name, Event, Kind, Merged};
use serde_json::{Map, Value};

use crate::project::site::Site;
use crate::record::shared_text::Shared;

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
    append_shared(site, writer, note, id, crate::system::clock::epoch_now())
}

/// Append `note`, which tells what happened at `at`, to `writer`'s stream of `site`'s run: as a
/// shared record tells it where Git shares the stream.
fn append_shared(
    site: &Site,
    writer: &str,
    note: Note<'_>,
    id: Option<String>,
    at: i64,
) -> io::Result<Option<Event>> {
    let Some(dir) = site.path("events") else {
        return Ok(None);
    };
    let Some(mut shared) = Shared::at(site, &dir.join(stream_name(writer))) else {
        return append_dated(&dir, writer, note, id, at);
    };
    // The stream's name says that its id is a conversation's; the note's fields may only hold it.
    let writer = shared.text(writer);
    let (worker, reason) = (shared.text(note.worker), shared.text(note.reason));
    let data = note
        .data
        .into_iter()
        .map(|(name, value)| (name, shared.value(value)))
        .collect();
    let note = Note {
        worker: &worker,
        reason: &reason,
        data,
        ..note
    };
    append_dated(&dir, &writer, note, id, at)
}

/// Append `note` to `writer`'s stream in the events folder `dir`, as [`append_as`] does. A line
/// an interrupted write left without its newline is ended first, so it stays one unreadable line
/// and never runs into the event after it.
///
/// # Errors
/// The stream cannot be written, or is a link.
pub fn append_in(
    dir: &Path,
    writer: &str,
    note: Note<'_>,
    id: Option<String>,
) -> io::Result<Option<Event>> {
    append_dated(dir, writer, note, id, crate::system::clock::epoch_now())
}

/// The same for what happened at `at`.
fn append_dated(
    dir: &Path,
    writer: &str,
    note: Note<'_>,
    id: Option<String>,
    at: i64,
) -> io::Result<Option<Event>> {
    let file = dir.join(stream_name(writer));
    if let Some(named) = &id {
        // Already recorded under its own id: a second copy would differ only in its time.
        let held = fs::read_to_string(&file).unwrap_or_default();
        if held.contains(&format!("\"id\":{}", Value::from(named.as_str()))) {
            return Ok(None);
        }
    }
    let event = Event {
        id: id.unwrap_or_else(crate::record::ids::random_id),
        at,
        kind: note.kind,
        worker: note.worker.to_owned(),
        item: note.item.to_owned(),
        reason: note.reason.to_owned(),
        data: note.data,
    };
    append_event(dir, writer, &event)?;
    Ok(Some(event))
}

/// Append `event`, which has its own id and time, to `writer`'s stream in the events folder `dir`.
///
/// # Errors
/// The stream cannot be written, or is a link.
pub fn append_event(dir: &Path, writer: &str, event: &Event) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let file = dir.join(stream_name(writer));
    if file.is_link() {
        return Err(io::Error::other(format!("{} is a link", file.display())));
    }
    let mut stream = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(&file)?;
    let torn = ends_torn(&mut stream)?;
    stream.write_all(format!("{}{}\n", if torn { "\n" } else { "" }, event.line()).as_bytes())
}

/// Whether the stream's last line lacks its newline: an append an interruption cut short.
fn ends_torn(stream: &mut fs::File) -> io::Result<bool> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    if stream.metadata()?.len() == 0 {
        return Ok(false);
    }
    stream.seek(SeekFrom::End(-1))?;
    let mut last = [0_u8; 1];
    stream.read_exact(&mut last)?;
    Ok(last[0] != b'\n')
}

/// Append `note`, and say on stderr when it could not be: an event a hook or the watchman failed
/// to record must not stop the work it describes.
pub fn record(site: &Site, writer: &str, note: Note<'_>) {
    let kind = note.kind.word();
    if let Err(e) = append(site, writer, note) {
        eprintln!("nightshift: the {kind} event was not recorded for {writer}: {e}");
    }
}

/// [`record`] for what happened at `at` and is only written down now.
pub fn record_at(site: &Site, writer: &str, note: Note<'_>, at: i64) {
    let kind = note.kind.word();
    if let Err(e) = append_shared(site, writer, note, None, at) {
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
    let Some(file) = crate::project::paths::user_folder().map(|f| f.join("machine-id")) else {
        return "machine".to_owned();
    };
    if let Ok(id) = fs::read_to_string(&file) {
        let id = id.trim();
        if !id.is_empty() {
            return id.to_owned();
        }
    }
    let id = crate::record::ids::random_id();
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

/// Every stream of `site`'s run, merged; empty when the shift has none.
#[must_use]
pub fn read(site: &Site) -> Merged {
    site.path("events")
        .map_or_else(Merged::default, |dir| read_folder(&dir))
}

/// The events of `writer`'s own stream in the events folder `dir`, oldest first; empty when it has
/// none.
///
/// # Errors
/// The stream is there and cannot be read.
pub fn read_stream(dir: &Path, writer: &str) -> io::Result<Vec<Event>> {
    let name = stream_name(writer);
    match fs::read_to_string(dir.join(&name)) {
        Ok(text) => Ok(merge(&[(name, text)]).events),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Every stream in the events folder `dir`, merged; empty when it holds none.
#[must_use]
pub fn read_folder(dir: &Path) -> Merged {
    read_streams(dir, "")
}

/// The streams in the events folder `dir` whose names open with `role`, merged.
#[must_use]
pub fn read_streams(dir: &Path, role: &str) -> Merged {
    merge(&streams(dir, role))
}

/// Each stream in `dir` whose name opens with `role`: its file's name and its text, by name.
#[must_use]
pub fn streams(dir: &Path, role: &str) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with(role) && name.ends_with(".jsonl")
        })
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
    all.sort();
    all
}
