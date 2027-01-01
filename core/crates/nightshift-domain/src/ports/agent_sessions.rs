//! The sessions that the agents of the computer keep on its disk, each agent in a way of its own.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::chat::Event;

/// Where an agent may keep what it keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Places {
    /// The person's own folder.
    pub home: PathBuf,
    /// The settings folders of the agent's accounts, for an agent that can have several.
    pub settings: Vec<PathBuf>,
    /// The folder where the system's desktop applications keep their data.
    pub applications: Option<PathBuf>,
}

/// One session, as the agent's folders show it without opening its records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    /// Every file and folder that is this session's alone. Empty for one kept in a [`Store`].
    pub paths: Vec<PathBuf>,
    /// The file the agent writes while the session goes on.
    pub record: Option<PathBuf>,
    /// What an index of the agent says of it, which may change while its own files do not.
    pub told: Words,
    /// What ties it to other sessions, so that it cannot be taken away without harm; `None` when
    /// nothing does.
    pub tie: Option<Tie>,
}

/// What ties a session to others of its agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tie {
    /// The agent keeps it, or a part of it, in files it shares with others.
    Shared,
    /// Another session goes on from it and reads its beginning there.
    Continued,
    /// Another session goes on from one that cannot be told, and it may be this one.
    Untold,
}

/// What a session is about, as far as it is known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    /// The title it was given, else the first words of the person.
    pub title: Option<String>,
    /// The folder it worked in.
    pub folder: Option<String>,
    /// When it was last used, in milliseconds since 1970.
    pub used: Option<i64>,
}

impl Words {
    /// These, with what they leave open taken from `other`.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        Self {
            title: self.title.or(other.title),
            folder: self.folder.or(other.folder),
            used: self.used.or(other.used),
        }
    }
}

/// Files in which an agent keeps many sessions together, so the room of one cannot be told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Store {
    pub files: Vec<PathBuf>,
    /// How many sessions have all they are in it.
    pub sessions: usize,
}

/// What an agent keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub sessions: Vec<Session>,
    pub stores: Vec<Store>,
    /// How many of the folders the agent is known to keep sessions in are there.
    pub places: usize,
    /// How many things in those folders are in no known shape.
    pub unknown: usize,
    /// Why a part of what it keeps could not be read, for each such part.
    pub missed: Vec<String>,
}

/// A process that says it works a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worker {
    pub session: String,
    pub pid: String,
    /// When the process started, as the system words it.
    pub start: String,
}

/// The endings of the files agents write on and on. Anything else is written once, which its folder shows.
const GROWING: [&str; 7] = [
    "jsonl",
    "json",
    "db",
    "db-wal",
    "pb",
    "sqlite",
    "sqlite-wal",
];

/// The sessions of one agent. Nothing here changes, moves or removes anything of the agent's.
pub trait AgentSessions: Send + Sync {
    /// The agent's key, as its host goes by.
    fn agent(&self) -> &'static str;
    /// Every session the agent keeps; `None` when it is not installed.
    ///
    /// # Errors
    /// A folder is there and cannot be read.
    fn find(&self, places: &Places) -> io::Result<Option<Found>>;
    /// What the session's own record says of it.
    ///
    /// # Errors
    /// The record cannot be read.
    fn words(&self, session: &Session) -> io::Result<Words>;
    /// The file that tells what was said in the session, a step on a line; `None` when the agent keeps
    /// it in no form that is read here.
    fn transcript(&self, session: &Session) -> Option<PathBuf>;
    /// What a line of that file says, which begins at the byte `at` of it.
    fn said(&self, line: &Value, at: u64) -> Vec<Event>;
    /// Whether the agent can take the session up again once it has ended.
    fn opens_again(&self, session: &Session) -> bool;
    /// The processes the agent itself notes as working a session; `None` for an agent that notes none.
    /// A session's record that a process holds open tells the same.
    fn workers(&self, _places: &Places) -> Option<Vec<Worker>> {
        None
    }
    /// Whether the file at `path` can grow while the folder it is in stays as it is.
    fn grows(&self, path: &Path) -> bool {
        path.extension()
            .is_some_and(|ending| GROWING.iter().any(|known| ending == *known))
    }
}
