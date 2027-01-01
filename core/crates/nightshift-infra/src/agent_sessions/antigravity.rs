//! Antigravity: a database for each conversation, a folder for what its agent wrote down and made, and
//! a list of what each is about, for its command line and its editor alike.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::agent_sessions::{first_words, id_at_start, is_id};
use nightshift_domain::chat::Event;
use nightshift_domain::ports::agent_sessions::{AgentSessions, Found, Places, Session, Words};
use nightshift_domain::said;
use nightshift_domain::url_text::percent_decoded;
use serde_json::Value;

use super::{asked, beginning, entries, json, store, text, Gathered};

/// The folders of the command line and of the editor.
const SETTINGS: [&str; 2] = [".gemini/antigravity-cli", ".gemini/antigravity"];
/// What holds what was said, and the folder of what the agent wrote down.
const SAID: &str = "conversations";
const WROTE: &str = "brain";
/// The endings of a conversation's file.
const ENDINGS: [&str; 2] = ["db", "pb"];
/// The folders that keep something of a conversation under its id.
const BESIDE: [&str; 2] = ["annotations", "presence"];
const LIST: &str = "cache/conversation_metadata.json";
const SUMMARIES: &str = "conversation_summaries.db";
const TRANSCRIPT: &str = ".system_generated/logs/transcript.jsonl";

pub struct Antigravity;

/// The folder a `file://` address names.
fn folder_at(address: &str) -> Option<String> {
    let path = percent_decoded(address.strip_prefix("file://")?)?;
    // Windows puts a `/` before the letter of the disk.
    let on_disk = path.as_bytes().get(2) == Some(&b':');
    Some(if on_disk { path[1..].to_owned() } else { path })
}

/// What the list of `settings` says of each conversation.
fn listed(settings: &Path) -> HashMap<String, Words> {
    let list = json(&settings.join(LIST)).unwrap_or_default();
    let Some(all) = list["conversations"].as_object() else {
        return HashMap::new();
    };
    all.iter()
        .map(|(id, about)| {
            let about = &about["summary"];
            let title = text(about, "/Title")
                .or_else(|| first_words(about["Preview"].as_str().unwrap_or_default()));
            let folder = text(about, "/WorkspaceURIs/0").and_then(|at| folder_at(&at));
            let words = Words {
                title,
                folder,
                used: None,
            };
            (id.clone(), words)
        })
        .collect()
}

/// The files of every session that the folder `settings` keeps. `found` takes the folders there are, and
/// what in them belongs to no session.
fn gathered(settings: &Path, found: &mut Found) -> io::Result<Gathered> {
    let mut gathered = Gathered::default();
    let said = entries(&settings.join(SAID))?;
    let wrote = entries(&settings.join(WROTE))?;
    found.places += usize::from(said.is_some()) + usize::from(wrote.is_some());
    for entry in said.into_iter().flatten() {
        let Some(id) = id_at_start(&entry.name) else {
            found.unknown += 1;
            continue;
        };
        let session = gathered.session(id);
        let is_record = entry
            .path
            .extension()
            .is_some_and(|e| ENDINGS.iter().any(|k| e == *k));
        if is_record {
            session.record = Some(entry.path.clone());
        }
        session.paths.push(entry.path);
    }
    for entry in wrote.into_iter().flatten() {
        if entry.is_folder && is_id(&entry.name) {
            gathered.session(&entry.name).paths.push(entry.path);
        }
    }
    for beside in BESIDE {
        gathered.add_beside(&settings.join(beside))?;
    }
    Ok(gathered)
}

impl AgentSessions for Antigravity {
    fn agent(&self) -> &'static str {
        "antigravity"
    }

    fn find(&self, places: &Places) -> io::Result<Option<Found>> {
        let mut found = Found::default();
        let mut installed = false;
        for settings in SETTINGS.map(|at| places.home.join(at)) {
            installed |= settings.is_dir();
            let gathered = gathered(&settings, &mut found)?;
            let mut told = listed(&settings);
            let mut sessions = gathered.sessions();
            for session in &mut sessions {
                session.told = told.remove(&session.id).unwrap_or_default();
            }
            found.sessions.extend(sessions);
            found.stores.extend(store(&settings.join(SUMMARIES), 0));
        }
        Ok(installed.then_some(found))
    }

    fn transcript(&self, session: &Session) -> Option<PathBuf> {
        session
            .paths
            .iter()
            .map(|folder| folder.join(TRANSCRIPT))
            .find(|file| file.is_file())
    }

    fn said(&self, line: &Value, _at: u64) -> Vec<Event> {
        said::antigravity(line)
    }

    fn opens_again(&self, _session: &Session) -> bool {
        true
    }

    fn words(&self, session: &Session) -> io::Result<Words> {
        let Some(transcript) = self.transcript(session) else {
            return Ok(Words::default());
        };
        let said = |line: &Value| asked(&line["content"]);
        let title = beginning(&transcript)?
            .filter(|line| line["type"] == "USER_INPUT")
            .find_map(|line| said(&line));
        Ok(Words {
            title,
            ..Words::default()
        })
    }
}
