//! The sessions that the agents of the computer keep on its disk: one adapter for each agent, with
//! where it keeps them and in what shape.

mod antigravity;
mod claude;
mod codex;
mod cursor;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufRead as _, BufReader, Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use nightshift_domain::ports::agent_sessions::{AgentSessions, Session, Store};
use serde_json::Value;

/// How much of the beginning of a record is looked through for who it is of and what was asked.
const BEGINNING: u64 = 4 * 1024 * 1024;
/// How much of its end is looked through for the title it has now.
const END: u64 = 256 * 1024;

/// The adapter of every agent, in the order they are shown.
pub fn all() -> Vec<Box<dyn AgentSessions>> {
    vec![
        Box::new(claude::Claude),
        Box::new(codex::Codex),
        Box::new(cursor::Cursor),
        Box::new(antigravity::Antigravity),
    ]
}

/// What is not there reads as nothing.
fn there<T>(read: io::Result<T>) -> io::Result<Option<T>> {
    match read {
        Ok(found) => Ok(Some(found)),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Something in a folder.
struct Entry {
    name: String,
    path: PathBuf,
    is_folder: bool,
}

/// What is in `folder`, but for links and what the system hides; `None` when the folder is not there.
fn entries(folder: &Path) -> io::Result<Option<Vec<Entry>>> {
    let named = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", folder.display()));
    let Some(listed) = there(std::fs::read_dir(folder)).map_err(named)? else {
        return Ok(None);
    };
    let mut found = Vec::new();
    for entry in listed {
        let entry = entry.map_err(named)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type().map_err(named)?;
        if !kind.is_symlink() && !name.starts_with('.') {
            found.push(Entry {
                name,
                path: entry.path(),
                is_folder: kind.is_dir(),
            });
        }
    }
    Ok(Some(found))
}

/// The JSON in the file at `path`; `None` when it is not there or is none.
fn json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The text at `pointer` of `of`, unless it is empty.
fn text(of: &Value, pointer: &str) -> Option<String> {
    of.pointer(pointer)?
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// What the person wrote in a message's `content`: a text, or the first of its parts that `words`
/// takes.
fn asked(content: &Value) -> Option<String> {
    use nightshift_domain::agent_sessions::first_words;
    match content {
        Value::String(text) => first_words(text),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part.get("text")?.as_str())
            .find_map(first_words),
        _ => None,
    }
}

/// The records at the beginning of the file at `path`, packed or not, one a line, as far as they are
/// read there.
fn beginning(path: &Path) -> io::Result<impl Iterator<Item = Value>> {
    Ok(
        BufReader::new(crate::agent_records::open(path)?.take(BEGINNING))
            .split(b'\n')
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_slice(&line).ok()),
    )
}

/// The records at the end of the file at `path`, the last one first.
fn end(path: &Path) -> io::Result<impl Iterator<Item = Value>> {
    let mut file = File::open(path)?;
    let from = file.metadata()?.len().saturating_sub(END);
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(END).read_to_end(&mut bytes)?;
    let mut lines: Vec<Value> = bytes
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect();
    lines.reverse();
    Ok(lines.into_iter())
}

/// Sessions by id, as the folders they are in are gone through.
#[derive(Default)]
struct Gathered(BTreeMap<String, Session>);

impl Gathered {
    /// The session `id`, which is new when nothing of it was seen before.
    fn session(&mut self, id: &str) -> &mut Session {
        self.0.entry(id.to_owned()).or_insert_with(|| Session {
            id: id.to_owned(),
            ..Session::default()
        })
    }

    /// Gives each session what is in `folder` under a name that begins with its id. What belongs to
    /// no session is left out.
    fn add_beside(&mut self, folder: &Path) -> io::Result<()> {
        for entry in entries(folder)?.into_iter().flatten() {
            let id = nightshift_domain::agent_sessions::id_at_start(&entry.name);
            if let Some(session) = id.and_then(|id| self.0.get_mut(id)) {
                session.paths.push(entry.path);
            }
        }
        Ok(())
    }

    fn sessions(self) -> Vec<Session> {
        self.0.into_values().collect()
    }
}

/// The database at `path` with what SQLite keeps beside it, as far as they are there; `None` when it is not.
fn store(path: &Path, sessions: usize) -> Option<Store> {
    path.is_file().then(|| Store {
        files: crate::sqlite::files(path)
            .into_iter()
            .filter(|file| file.is_file())
            .collect(),
        sessions,
    })
}

#[cfg(test)]
mod tests;
