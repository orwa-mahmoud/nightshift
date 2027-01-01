//! Cursor, with every model that runs in it: a folder for each session of its command line, a
//! transcript for each in a folder for each project, and one database for all sessions of its editor.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::agent_sessions::is_id;
use nightshift_domain::chat::Event;
use nightshift_domain::ports::agent_sessions::{AgentSessions, Found, Places, Session, Tie, Words};
use nightshift_domain::said;
use serde_json::Value;

use super::{asked, beginning, entries, json, store, text, Gathered};

const SETTINGS: &str = ".cursor";
/// The editor's database, in the folder of the system's applications.
const EDITOR: &str = "Cursor/User/globalStorage/state.vscdb";
/// Where sessions held through the agent protocol are.
const DIRECT: &str = "acp-sessions";
/// What a session of the command line keeps what was said in, and beside it where it worked.
const SAID: &str = "store.db";
const ABOUT: &str = "meta.json";
/// The name a session has until it gets one.
const UNNAMED: &str = "New Agent";

pub struct Cursor;

/// Adds the session whose folder is `folder`.
fn add(gathered: &mut Gathered, id: &str, folder: &Path) {
    let session = gathered.session(id);
    session.record = Some(folder.join(SAID)).filter(|said| said.is_file());
    let about = json(&folder.join(ABOUT)).unwrap_or_default();
    session.told = Words {
        title: text(&about, "/title"),
        folder: text(&about, "/cwd"),
        used: about["updatedAtMs"].as_i64(),
    };
    session.paths.push(folder.to_path_buf());
}

/// What the editor lists in its database.
#[derive(Default)]
struct Listed {
    sessions: Vec<Session>,
    /// The id of everything in it, also of drafts and of what its agents started themselves, which
    /// are no sessions.
    ids: BTreeSet<String>,
}

/// What the editor lists in its database at `path`.
fn of_editor(path: &Path) -> Result<Listed, String> {
    let told = |e: rusqlite::Error| format!("{}: {e}", path.display());
    let open = crate::sqlite::open_anothers(path)?;
    let mut query = open
        .prepare(
            "SELECT composerId, lastUpdatedAt, value, COALESCE(isSubagent, 0) FROM composerHeaders",
        )
        .map_err(told)?;
    let rows = query
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, bool>(3)?,
            ))
        })
        .map_err(told)?;
    let mut listed = Listed::default();
    for row in rows {
        let (id, used, about, is_started_by_agent) = row.map_err(told)?;
        listed.ids.insert(id.clone());
        let about: Value = about
            .and_then(|about| serde_json::from_str(&about).ok())
            .unwrap_or_default();
        if is_id(&id) && !is_started_by_agent && about["isDraft"] != true {
            listed.sessions.push(Session {
                id,
                told: Words {
                    title: text(&about, "/name"),
                    folder: text(&about, "/workspaceIdentifier/uri/fsPath"),
                    used: used.or_else(|| about["createdAt"].as_i64()),
                },
                tie: Some(Tie::Shared),
                ..Session::default()
            });
        }
    }
    Ok(listed)
}

/// The name in the database of a session of the command line, which keeps it as the digits of its JSON.
fn name_in(said: &Path) -> Result<Option<String>, String> {
    let told = |e: rusqlite::Error| format!("{}: {e}", said.display());
    let open = crate::sqlite::open_anothers(said)?;
    let mut query = open.prepare("SELECT value FROM meta").map_err(told)?;
    let values = query
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(told)?;
    for value in values {
        let digits = value.map_err(told)?;
        let bytes: Option<Vec<u8>> = (0..digits.len() / 2)
            .map(|at| u8::from_str_radix(digits.get(at * 2..at * 2 + 2)?, 16).ok())
            .collect();
        let about: Option<Value> = bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        if let Some(name) = about.and_then(|about| text(&about, "/name")) {
            return Ok(Some(name).filter(|name| name != UNNAMED));
        }
    }
    Ok(None)
}

/// Adds to `gathered` the transcripts that the folder of one project, `project`, keeps.
fn add_transcripts(project: &Path, gathered: &mut Gathered) -> io::Result<()> {
    let of_project = entries(&project.join("agent-transcripts"))?;
    let worked_in = of_project
        .as_ref()
        .and_then(|_| json(&project.join(".workspace-trusted")))
        .and_then(|trusted| text(&trusted, "/workspacePath"));
    for entry in of_project.into_iter().flatten() {
        if entry.is_folder && is_id(&entry.name) {
            let session = gathered.session(&entry.name);
            if session.told.folder.is_none() {
                session.told.folder.clone_from(&worked_in);
            }
            session.paths.push(entry.path);
        }
    }
    Ok(())
}

/// Adds to `found` the sessions in the editor's database at `editor`, and ties to it those it keeps too.
fn add_editor(editor: &Path, found: &mut Found) {
    found.places += 1;
    let listed = of_editor(editor).unwrap_or_else(|why| {
        found.missed.push(why);
        Listed::default()
    });
    let is_read = found.missed.is_empty();
    for session in &mut found.sessions {
        // The editor writes a transcript too, of what it keeps in its database.
        let is_editors = if is_read {
            listed.ids.contains(&session.id)
        } else {
            session.record.is_none()
        };
        session.tie = is_editors.then_some(Tie::Shared);
    }
    let known: BTreeSet<&str> = found.sessions.iter().map(|s| s.id.as_str()).collect();
    let alone: Vec<Session> = listed
        .sessions
        .into_iter()
        .filter(|session| !known.contains(session.id.as_str()))
        .collect();
    found.stores.extend(store(editor, alone.len()));
    found.sessions.extend(alone);
}

impl AgentSessions for Cursor {
    fn agent(&self) -> &'static str {
        "cursor"
    }

    fn find(&self, places: &Places) -> io::Result<Option<Found>> {
        let settings = places.home.join(SETTINGS);
        let editor = places
            .applications
            .as_deref()
            .map(|applications| applications.join(EDITOR))
            .filter(|editor| editor.is_file());
        if !settings.is_dir() && editor.is_none() {
            return Ok(None);
        }
        let mut gathered = Gathered::default();
        let mut found = Found::default();
        let mut take = |folder: &Path, gathered: &mut Gathered| -> io::Result<()> {
            for entry in entries(folder)?.into_iter().flatten() {
                if entry.is_folder && is_id(&entry.name) {
                    add(gathered, &entry.name, &entry.path);
                } else {
                    found.unknown += usize::from(entry.is_folder);
                }
            }
            Ok(())
        };
        let chats = entries(&settings.join("chats"))?;
        let direct = settings.join(DIRECT);
        let transcripts = entries(&settings.join("projects"))?;
        for project in chats.iter().flatten().filter(|entry| entry.is_folder) {
            take(&project.path, &mut gathered)?;
        }
        take(&direct, &mut gathered)?;
        found.places = usize::from(chats.is_some())
            + usize::from(direct.is_dir())
            + usize::from(transcripts.is_some());
        for project in transcripts.into_iter().flatten() {
            add_transcripts(&project.path, &mut gathered)?;
        }
        found.sessions = gathered.sessions();
        if let Some(editor) = editor {
            add_editor(&editor, &mut found);
        }
        Ok(Some(found))
    }

    fn transcript(&self, session: &Session) -> Option<PathBuf> {
        let name = format!("{}.jsonl", session.id);
        let beside = session.paths.iter().map(|folder| folder.join(&name));
        beside.into_iter().find(|file| file.is_file())
    }

    fn said(&self, line: &Value, at: u64) -> Vec<Event> {
        said::cursor(line, at)
    }

    /// One that another program held through Cursor's agent protocol. That protocol takes up no session
    /// of Cursor's own command line or editor.
    fn opens_again(&self, session: &Session) -> bool {
        let held = session.paths.iter().filter_map(|folder| folder.parent());
        held.into_iter().any(|folder| folder.ends_with(DIRECT))
    }

    fn words(&self, session: &Session) -> io::Result<Words> {
        let transcript = session
            .paths
            .iter()
            .map(|folder| folder.join(&session.id).with_extension("jsonl"))
            .find(|file| file.is_file());
        let mut title = None;
        if let Some(transcript) = transcript {
            title = beginning(&transcript)?
                .filter(|line| line["role"] == "user")
                .find_map(|line| asked(&line["message"]["content"]));
        }
        if let (None, Some(said)) = (&title, &session.record) {
            title = name_in(said).map_err(io::Error::other)?;
        }
        Ok(Words {
            title,
            ..Words::default()
        })
    }
}
