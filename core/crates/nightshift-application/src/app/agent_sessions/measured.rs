//! What each session took when it was last measured, and what shows that this still holds.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use nightshift_domain::ports::agent_sessions::{AgentSessions, Found, Session, Words};
use serde_json::{json, Map, Value};

use crate::installed::core_release;
use crate::system::{disk_use, fs, write};

/// The file in the person's own data folder that keeps the sizes.
const FILE: &str = "agent-sessions.json";
/// The version of what is kept; another one is measured anew.
const VERSION: u64 = 1;

/// A file or a folder as it was: when it changed last, in nanoseconds since 1970, and its length.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    path: PathBuf,
    changed: u64,
    length: u64,
}

impl Seen {
    fn now(path: &Path) -> io::Result<Self> {
        let facts = fs::symlink_metadata(path)?;
        let since = facts.modified()?.duration_since(UNIX_EPOCH);
        Ok(Self {
            path: path.to_path_buf(),
            changed: since.map_or(0, |at| u64::try_from(at.as_nanos()).unwrap_or(u64::MAX)),
            length: facts.len(),
        })
    }

    fn stands(&self) -> bool {
        Self::now(&self.path).is_ok_and(|now| now == *self)
    }
}

/// What one session took, and what its record said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Measured {
    pub bytes: u64,
    pub words: Words,
    /// What changes when the session does: each of its folders, and each file that can grow.
    seen: Vec<Seen>,
}

impl Measured {
    fn now(agent: &dyn AgentSessions, paths: &[PathBuf]) -> io::Result<Self> {
        let mut bytes = 0;
        let mut inside = Vec::new();
        disk_use::walk(paths, |path, room| {
            bytes += room;
            inside.push(path.to_path_buf());
        })?;
        let mut seen = Vec::new();
        for path in paths {
            seen.push(Seen::now(path)?);
        }
        for path in inside {
            let is_watched =
                agent.grows(&path) || fs::symlink_metadata(&path).is_ok_and(|facts| facts.is_dir());
            if is_watched && !paths.contains(&path) {
                seen.push(Seen::now(&path)?);
            }
        }
        Ok(Self {
            bytes,
            words: Words::default(),
            seen,
        })
    }

    /// Whether everything that was measured is as it was, and is all there is in `paths`.
    fn stands(&self, paths: &[PathBuf]) -> bool {
        let known: HashSet<&Path> = self.seen.iter().map(|one| one.path.as_path()).collect();
        paths.iter().all(|path| known.contains(path.as_path()))
            && self.seen.iter().all(Seen::stands)
    }

    /// When the session was last written to, in milliseconds since 1970: its record with what is kept
    /// beside it under its name, else anything of it.
    fn used(&self, record: Option<&Path>) -> Option<i64> {
        let record = record.map(|path| path.to_string_lossy().into_owned());
        let is_record = |one: &&Seen| {
            one.length > 0
                && record
                    .as_ref()
                    .is_some_and(|record| one.path.to_string_lossy().starts_with(record))
        };
        let newest = self
            .seen
            .iter()
            .filter(is_record)
            .map(|one| one.changed)
            .max();
        let any = || self.seen.iter().map(|one| one.changed).max();
        i64::try_from(newest.or_else(any)? / 1_000_000).ok()
    }

    fn json(&self) -> Value {
        json!({
            "bytes": self.bytes,
            "title": self.words.title,
            "folder": self.words.folder,
            "used": self.words.used,
            "seen": self.seen.iter().map(|one| json!([
                one.path.to_string_lossy(), one.changed, one.length
            ])).collect::<Vec<_>>(),
        })
    }

    fn read(kept: &Value) -> Option<Self> {
        let text = |field: &str| kept[field].as_str().map(str::to_owned);
        Some(Self {
            bytes: kept["bytes"].as_u64()?,
            words: Words {
                title: text("title"),
                folder: text("folder"),
                used: kept["used"].as_i64(),
            },
            seen: kept["seen"]
                .as_array()?
                .iter()
                .map(|one| {
                    Some(Seen {
                        path: PathBuf::from(one[0].as_str()?),
                        changed: one[1].as_u64()?,
                        length: one[2].as_u64()?,
                    })
                })
                .collect::<Option<_>>()?,
        })
    }
}

/// What is remembered of every agent's sessions, by agent and by session.
#[derive(Default)]
pub struct Memory {
    agents: BTreeMap<String, BTreeMap<String, Measured>>,
    measured: usize,
    has_changed: bool,
}

fn file() -> Option<PathBuf> {
    core_release::user_data().map(|folder| folder.join(FILE))
}

/// What a store goes by among the sessions of its agent.
fn store_key(files: &[PathBuf]) -> String {
    files
        .first()
        .map_or_default(|path| path.display().to_string())
}

impl Memory {
    /// As it was last kept; nothing when that cannot be read, which only costs a new measurement.
    pub fn read() -> Self {
        let kept: Option<Value> = file()
            .and_then(|file| fs::read(file).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let agents = kept
            .filter(|kept| kept["version"] == VERSION)
            .and_then(|kept| kept["agents"].as_object().cloned())
            .unwrap_or_default();
        let of_agent = |sessions: &Value| -> BTreeMap<String, Measured> {
            sessions
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(id, kept)| Some((id.clone(), Measured::read(kept)?)))
                .collect()
        };
        Self {
            agents: agents
                .iter()
                .map(|(agent, sessions)| (agent.clone(), of_agent(sessions)))
                .collect(),
            ..Self::default()
        }
    }

    /// Whether the agent had sessions when it was last looked at.
    pub fn has_any(&self, agent: &str) -> bool {
        self.agents.get(agent).is_some_and(|all| !all.is_empty())
    }

    /// How many sessions and stores were measured since it was read.
    pub fn measured(&self) -> usize {
        self.measured
    }

    /// What is remembered as `key` while it stands, else as `make` finds it now.
    fn or_measured(
        &mut self,
        agent: &str,
        key: &str,
        paths: &[PathBuf],
        make: impl FnOnce() -> io::Result<Measured>,
    ) -> Option<Measured> {
        let of_agent = self.agents.entry(agent.to_owned()).or_default();
        if let Some(known) = of_agent.get(key).filter(|known| known.stands(paths)) {
            return Some(known.clone());
        }
        self.measured += 1;
        match make() {
            Ok(found) => {
                self.has_changed = true;
                of_agent.insert(key.to_owned(), found.clone());
                Some(found)
            }
            Err(why) => {
                eprintln!("ns: {key} of {agent} could not be measured: {why}");
                None
            }
        }
    }

    /// What `session` takes and says; `None` for one that shares its files with others, and for one
    /// that cannot be read.
    pub fn session(&mut self, agent: &dyn AgentSessions, session: &Session) -> Option<Measured> {
        if session.paths.is_empty() {
            return None;
        }
        self.or_measured(agent.agent(), &session.id, &session.paths, || {
            let mut made = Measured::now(agent, &session.paths)?;
            made.words = agent.words(session).unwrap_or_else(|why| {
                let (id, agent) = (&session.id, agent.agent());
                eprintln!("ns: what the session {id} of {agent} is about could not be read: {why}");
                Words::default()
            });
            made.words.used = made.used(session.record.as_deref());
            Ok(made)
        })
    }

    /// The room that `files`, which hold many sessions of `agent`, take.
    pub fn store(&mut self, agent: &dyn AgentSessions, files: &[PathBuf]) -> Option<u64> {
        let make = || Measured::now(agent, files);
        self.or_measured(agent.agent(), &store_key(files), files, make)
            .map(|of| of.bytes)
    }

    /// Forgets what `agent` keeps no more.
    pub fn keep_only(&mut self, agent: &str, found: &Found) {
        let there: HashSet<String> = found
            .sessions
            .iter()
            .map(|session| session.id.clone())
            .chain(found.stores.iter().map(|store| store_key(&store.files)))
            .collect();
        // What an agent had is kept while none of its folders is found: that is how a change shows.
        if let Some(known) = self.agents.get_mut(agent).filter(|_| !there.is_empty()) {
            let before = known.len();
            known.retain(|key, _| there.contains(key));
            self.has_changed |= known.len() != before;
        }
    }

    /// Writes it down, when something in it is new.
    ///
    /// # Errors
    /// The file cannot be written.
    pub fn keep(&self) -> io::Result<()> {
        let Some(file) = file().filter(|_| self.has_changed) else {
            return Ok(());
        };
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        let agents: Map<String, Value> = self
            .agents
            .iter()
            .map(|(agent, sessions)| {
                let sessions: Map<String, Value> = sessions
                    .iter()
                    .map(|(id, of)| (id.clone(), of.json()))
                    .collect();
                (agent.clone(), Value::Object(sessions))
            })
            .collect();
        write::replace_private(
            &file,
            &json!({ "version": VERSION, "agents": agents }).to_string(),
        )
    }
}
