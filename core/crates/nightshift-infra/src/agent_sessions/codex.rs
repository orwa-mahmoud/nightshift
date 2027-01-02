//! Codex: a rollout for each session in a folder for each day, compressed once it is old, and its own
//! databases, which name the sessions and keep what they share.

use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead as _, BufReader, Read as _};
use std::path::{Path, PathBuf};

use nightshift_domain::agent_sessions::first_words;
use nightshift_domain::chat::Event;
use nightshift_domain::codex_rollout::{is_packed, thread_of, KEEPS};
use nightshift_domain::ports::agent_sessions::{AgentSessions, Found, Places, Session, Tie, Words};
use nightshift_domain::said;
use serde_json::Value;

use super::{asked, beginning, entries, store, text, Gathered, BEGINNING};

/// The folders that keep something of a session under its id.
const BESIDE: [&str; 3] = [
    "generated_images",
    "shell_snapshots",
    "tui-thread-reference-capabilities",
];
/// How the databases that hold sessions are named, before their version: the list of them, and what was said.
const LIST: &str = "state_";
const SAID: &str = "thread_history_";
const DATABASE: &str = ".sqlite";

pub struct Codex;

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

/// The sessions of which the database at `said`, where Codex keeps what was said by its place in the
/// whole conversation, shows that they begin with their own first words.
fn begun_by_themselves(said: &Path) -> Result<HashSet<String>, String> {
    let told = |e: rusqlite::Error| format!("{}: {e}", said.display());
    let open = crate::sqlite::open_anothers(said)?;
    let mut query = open
        .prepare(
            "SELECT thread_id FROM thread_turns GROUP BY thread_id HAVING MIN(rollout_ordinal) <= 1 \
             UNION SELECT thread_id FROM thread_history_projection_state WHERE next_rollout_ordinal <= 1",
        )
        .map_err(told)?;
    let rows = query.query_map([], |row| row.get(0)).map_err(told)?;
    rows.collect::<Result<_, _>>().map_err(told)
}

/// Where a session's record has the beginning of its conversation.
enum Begins {
    InItself,
    /// In the record of this other session, which it was forked from.
    In(String),
    /// Where its record cannot be read, so it may be in another's.
    Untold,
}

/// The session that the one of `record` was forked from, which has the beginning of its conversation.
fn origin(record: &Path) -> io::Result<Option<String>> {
    let mut first = Vec::new();
    BufReader::new(crate::agent_records::open(record)?.take(BEGINNING))
        .read_until(b'\n', &mut first)?;
    let first: Option<Value> = serde_json::from_slice(&first).ok();
    Ok(first.and_then(|first| text(&first, "/payload/history_base/thread_id")))
}

/// Where the record of `session` begins. `by_themselves` are those known to hold all of it, so that
/// their compressed record need not be opened.
fn begins(session: &Session, by_themselves: &HashSet<String>) -> Begins {
    let Some(record) = &session.record else {
        return Begins::InItself;
    };
    if is_packed(record) && by_themselves.contains(&session.id) {
        return Begins::InItself;
    }
    match origin(record) {
        Ok(origin) => origin.map_or(Begins::InItself, Begins::In),
        Err(_) => Begins::Untold,
    }
}

/// Marks each of `sessions` that another one goes on from, or may. `said` is the database of what was
/// said, which only a Codex that lets a session go on from another has.
fn tie(sessions: &mut [Session], said: Option<&Path>) -> Result<(), String> {
    let Some(said) = said else {
        return Ok(());
    };
    let by_themselves = begun_by_themselves(said);
    let known = by_themselves.as_ref().cloned().unwrap_or_default();
    // A record's name begins with the moment the session started.
    let started = |session: &Session| Some(session.record.as_ref()?.file_name()?.to_os_string());
    let mut origins = HashSet::new();
    let mut last_untold = None;
    for session in &*sessions {
        match begins(session, &known) {
            Begins::InItself => {}
            Begins::In(origin) => {
                origins.insert(origin);
            }
            Begins::Untold => last_untold = last_untold.max(started(session)),
        }
    }
    for session in sessions {
        session.tie = if origins.contains(&session.id) {
            Some(Tie::Continued)
        } else if session.record.is_some() && started(session) < last_untold {
            Some(Tie::Untold)
        } else {
            None
        };
    }
    by_themselves.map(|_| ())
}

fn gather(folder: &Path, gathered: &mut Gathered, unknown: &mut usize) -> io::Result<bool> {
    let Some(found) = entries(folder)? else {
        return Ok(false);
    };
    for entry in found {
        if entry.is_folder {
            gather(&entry.path, gathered, unknown)?;
        } else if let Some(id) = thread_of(&entry.name) {
            let session = gathered.session(id);
            // Where both forms are, only the plain one is written to.
            if session.record.as_deref().is_none_or(is_packed) {
                session.record = Some(entry.path.clone());
            }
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
            let said = database(home, SAID);
            if let Err(why) = tie(&mut sessions, said.as_deref()) {
                found.missed.push(why);
            }
            found.sessions.extend(sessions);
            let both = [list, said];
            found
                .stores
                .extend(both.into_iter().flatten().filter_map(|at| store(&at, 0)));
        }
        Ok(installed.then_some(found))
    }

    /// A compressed one that was forked from another is asked of Codex, which reads the two together.
    fn transcript(&self, session: &Session) -> Option<PathBuf> {
        let record = session.record.clone()?;
        let is_forked = is_packed(&record) && matches!(origin(&record), Ok(Some(_)));
        (!is_forked).then_some(record)
    }

    fn said(&self, line: &Value, _at: u64) -> Vec<Event> {
        said::codex(line)
    }

    fn opens_again(&self, _session: &Session) -> bool {
        true
    }

    fn words(&self, session: &Session) -> io::Result<Words> {
        let mut words = Words::default();
        let Some(record) = &session.record else {
            return Ok(words);
        };
        for line in beginning(record)? {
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
