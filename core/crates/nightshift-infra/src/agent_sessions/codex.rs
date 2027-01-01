//! Codex: a rollout for each session in a folder for each day, compressed once it is old, and its own
//! databases, which name the sessions and keep what they share.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::agent_sessions::{first_words, id_at_start};
use nightshift_domain::chat::Event;
use nightshift_domain::ports::agent_sessions::{AgentSessions, Found, Places, Session, Words};
use nightshift_domain::said;
use serde_json::Value;

use super::{asked, beginning, entries, store, text, Gathered};

const ROLLOUT: &str = "rollout-";
const PLAIN: &str = ".jsonl";
/// The ending of a rollout that is compressed.
const COMPRESSED: &str = ".jsonl.zst";
/// How long the moment in a rollout's name is, with the mark after it.
const MOMENT: usize = "2027-01-02T03-04-05-".len();
const KEEPS: [&str; 2] = ["sessions", "archived_sessions"];
/// The folders that keep something of a session under its id.
const BESIDE: [&str; 2] = ["generated_images", "shell_snapshots"];
/// How the databases that hold sessions are named, before their version: the list of them, and what was said.
const LIST: &str = "state_";
const SAID: &str = "thread_history_";
const DATABASE: &str = ".sqlite";

pub struct Codex;

/// The session a rollout's file name names.
fn session_of(name: &str) -> Option<&str> {
    let rest = name.strip_prefix(ROLLOUT)?;
    let id = rest.strip_suffix(COMPRESSED).or(rest.strip_suffix(PLAIN))?;
    id_at_start(id.get(MOMENT..)?)
}

/// The newest database of `home` whose name begins with `beginning`.
fn database(home: &Path, beginning: &str) -> Option<PathBuf> {
    entries(home)
        .ok()??
        .into_iter()
        .filter_map(|entry| {
            let version = entry.name.strip_prefix(beginning)?.strip_suffix(DATABASE)?;
            Some((version.parse::<u32>().ok()?, entry.path))
        })
        .max()
        .map(|(_, path)| path)
}

/// What the list at `database` says of each session. A list in another shape says nothing.
fn listed(database: &Path) -> Result<HashMap<String, Words>, String> {
    let told = |e: rusqlite::Error| format!("{}: {e}", database.display());
    let open = crate::sqlite::open_anothers(database)?;
    let mut query = open
        .prepare("SELECT id, cwd, COALESCE(name, ''), title FROM threads")
        .map_err(told)?;
    let rows = query
        .query_map([], |row| {
            let (name, title): (String, String) = (row.get(2)?, row.get(3)?);
            let words = Words {
                title: first_words(&name).or_else(|| first_words(&title)),
                folder: Some(row.get::<_, String>(1)?).filter(|folder| !folder.is_empty()),
                used: None,
            };
            Ok((row.get::<_, String>(0)?, words))
        })
        .map_err(told)?;
    rows.collect::<Result<_, _>>().map_err(told)
}

/// The names the person gave, from the file Codex adds a line to for each.
fn named(home: &Path) -> HashMap<String, String> {
    beginning(&home.join("session_index.jsonl"))
        .into_iter()
        .flatten()
        .filter_map(|line| Some((text(&line, "/id")?, text(&line, "/thread_name")?)))
        .collect()
}

fn gather(folder: &Path, gathered: &mut Gathered, unknown: &mut usize) -> io::Result<bool> {
    let Some(found) = entries(folder)? else {
        return Ok(false);
    };
    for entry in found {
        if entry.is_folder {
            gather(&entry.path, gathered, unknown)?;
        } else if let Some(id) = session_of(&entry.name) {
            let session = gathered.session(id);
            session.record = Some(entry.path.clone());
            session.paths.push(entry.path);
        } else {
            *unknown += 1;
        }
    }
    Ok(true)
}

impl AgentSessions for Codex {
    fn agent(&self) -> &'static str {
        "codex"
    }

    fn find(&self, places: &Places) -> io::Result<Option<Found>> {
        let mut found = Found::default();
        let mut installed = false;
        for home in &places.settings {
            installed |= home.is_dir();
            let mut gathered = Gathered::default();
            for keeps in KEEPS {
                found.places += usize::from(gather(
                    &home.join(keeps),
                    &mut gathered,
                    &mut found.unknown,
                )?);
            }
            for beside in BESIDE {
                gathered.add_beside(&home.join(beside))?;
            }
            let list = database(home, LIST);
            let mut told = match list.as_deref().map(listed) {
                Some(Ok(told)) => told,
                Some(Err(why)) => {
                    found.missed.push(why);
                    HashMap::new()
                }
                None => HashMap::new(),
            };
            for (id, name) in named(home) {
                told.entry(id).or_default().title = Some(name);
            }
            let mut sessions = gathered.sessions();
            for session in &mut sessions {
                session.told = told.remove(&session.id).unwrap_or_default();
            }
            found.sessions.extend(sessions);
            let both = [list, database(home, SAID)];
            found
                .stores
                .extend(both.into_iter().flatten().filter_map(|at| store(&at, 0)));
        }
        Ok(installed.then_some(found))
    }

    /// One that Codex has packed is read by Codex alone.
    fn transcript(&self, session: &Session) -> Option<PathBuf> {
        session
            .record
            .clone()
            .filter(|at| at.extension().is_some_and(|ending| ending == "jsonl"))
    }

    fn said(&self, line: &Value, _at: u64) -> Vec<Event> {
        said::codex(line)
    }

    fn opens_again(&self, _session: &Session) -> bool {
        true
    }

    fn words(&self, session: &Session) -> io::Result<Words> {
        let mut words = Words::default();
        let Some(record) = self.transcript(session) else {
            return Ok(words);
        };
        for line in beginning(&record)? {
            let said: &Value = &line["payload"];
            if line["type"] == "session_meta" {
                words.folder = text(said, "/cwd");
            }
            if said["type"] == "message" && said["role"] == "user" {
                words.title = asked(&said["content"]);
            }
            if words.title.is_some() {
                break;
            }
        }
        Ok(words)
    }
}
