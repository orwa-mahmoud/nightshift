//! Every session that the agents keep on the computer: what each takes, where it worked, whether it runs
//! and what of Nightshift still points to it. Sizes are remembered, so only what changed is measured.

mod measured;
mod moving;
mod pointers;
mod said;
mod work;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nightshift_domain::agent_sessions::project_folder;
use nightshift_domain::path_text::name_of;
use nightshift_domain::ports::agent_sessions::{AgentSessions, Found, Places, Session, Tie, Words};
use serde_json::{json, Value};

use super::contract::value;
use super::projects::{self, Summary};
use crate::host::accounts;
use crate::project::{paths, projects as listed};
use crate::system::fs::OnDisk as _;
use crate::system::{agent_sessions as system, clock, process, trash};
use measured::{Measured, Memory};
pub use moving::{take_out, Asked};
use pointers::{Pointer, Pointers};
pub use said::{open, said, OpenError, Which};
use work::AtWork;

/// One look at a time: another that asks meanwhile finds everything measured.
static LOOK: Mutex<()> = Mutex::new(());

/// One session and the room that is its own.
#[derive(Debug)]
pub struct Taken {
    pub agent: String,
    pub id: String,
    pub bytes: u64,
    /// When it was last used, epoch milliseconds.
    pub used: Option<i64>,
}

/// The room all sessions took at the last look.
#[derive(Debug)]
pub struct Room {
    at: i64,
    pub bytes: u64,
    pub sessions: Vec<Taken>,
}

static ROOM: Mutex<Option<Arc<Room>>> = Mutex::new(None);

fn last_room() -> MutexGuard<'static, Option<Arc<Room>>> {
    ROOM.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Room {
    fn of(agents: &[Value], sessions: &[Value], at: i64) -> Self {
        let taken = |one: &Value| {
            Some(Taken {
                agent: one["agent"].as_str()?.to_owned(),
                id: one["id"].as_str()?.to_owned(),
                bytes: one["bytes"].as_u64()?,
                used: one["usedAt"].as_i64(),
            })
        };
        Self {
            at,
            bytes: agents.iter().filter_map(|one| one["bytes"].as_u64()).sum(),
            sessions: sessions.iter().filter_map(taken).collect(),
        }
    }
}

/// The room all sessions take, by a look that is no older than `age` milliseconds.
///
/// # Errors
/// As [`all`].
pub fn room(age: i64) -> Result<Arc<Room>, String> {
    let is_fresh = |room: &&Arc<Room>| (0..age).contains(&(clock::epoch_millis() - room.at));
    if let Some(room) = last_room().as_ref().filter(is_fresh) {
        return Ok(Arc::clone(room));
    }
    all()?;
    last_room()
        .clone()
        .ok_or_else(|| "no look at the sessions was kept".to_owned())
}

/// Why a session cannot be shown in its folder.
#[derive(Debug)]
pub enum ShowError {
    /// The agent keeps no such session now.
    NotFound,
    /// The agent's folders could not be read, or no file manager started.
    Failed(String),
}

fn places(agent: &str) -> Places {
    Places {
        home: paths::home().unwrap_or_default(),
        settings: accounts::settings_folders(agent),
        applications: listed::applications_folder(),
    }
}

/// Whether the system has a Trash for what an agent keeps in `places`. Each session is asked about
/// again when it goes.
fn has_trash(places: &Places) -> bool {
    let own = std::slice::from_ref(&places.home);
    let folders = if places.settings.is_empty() {
        own
    } else {
        &places.settings
    };
    folders
        .iter()
        .filter(|folder| folder.is_there())
        .all(|folder| trash::takes(folder))
}

/// Why `session` cannot be taken out now, in the contract's words; `None` when it can.
fn stays(session: &Session, work: &AtWork, pointers: &Pointers) -> Option<&'static str> {
    let why = match session.tie {
        Some(Tie::Shared) => "shared",
        _ if session.paths.is_empty() => "shared",
        _ if work.runs(&session.id) == Some(true) => "running",
        _ if work.may_run(&session.id) => "unsure",
        _ if pointers.is_of_open_shift(&session.id) => "shift",
        Some(Tie::Continued) => "continued",
        Some(Tie::Untold) => "untold",
        None => return None,
    };
    Some(value("SESSION_STAYS", why))
}

/// How what an agent keeps stands, in the contract's words.
fn standing(found: &Found, kept_before: bool, unread: usize) -> &'static str {
    let count = found.sessions.len();
    let has_changed = if count == 0 {
        found.unknown > 0 || found.places == 0 && kept_before
    } else {
        unread == count
    };
    value(
        "SESSION_AGENT_STATES",
        if has_changed {
            "changed"
        } else if !found.missed.is_empty() {
            "inPart"
        } else if count == 0 {
            "none"
        } else {
            "read"
        },
    )
}

/// The project a session worked in, as the contract shapes it.
struct Projects {
    listed: Vec<Summary>,
    /// What was found of each folder.
    seen: BTreeMap<String, Value>,
}

impl Projects {
    fn listed() -> Result<Self, String> {
        Ok(Self {
            listed: projects::list()?.1,
            seen: BTreeMap::new(),
        })
    }

    fn of(&mut self, folder: &str) -> Value {
        if let Some(known) = self.seen.get(folder) {
            return known.clone();
        }
        let own = project_folder(folder);
        let holder = projects::holder(&self.listed, own);
        let path = holder.map_or(own, |project| project.path.as_str());
        let told = json!({
            "id": holder.map(|project| &project.id),
            "name": holder.map_or_else(|| name_of(own), |project| project.name.as_str()),
            "path": path,
            "gone": !Path::new(path).is_there(),
            "temporary": listed::under_temp(path),
        });
        self.seen.insert(folder.to_owned(), told.clone());
        told
    }
}

/// One session as the contract shapes it.
fn session_json(
    agent: &str,
    session: &Session,
    measured: Option<&Measured>,
    work: &AtWork,
    projects: &mut Projects,
    pointers: &Pointers,
) -> Value {
    let words = session
        .told
        .clone()
        .or(measured.map_or_else(Words::default, |of| of.words.clone()));
    let is_apart = !session.paths.is_empty();
    json!({
        "agent": agent,
        "id": session.id,
        "title": words.title,
        "folder": words.folder,
        "project": words.folder.as_deref().map(|folder| projects.of(folder)),
        "bytes": measured.filter(|_| is_apart).map(|of| of.bytes),
        "usedAt": words.used,
        "running": work.runs(&session.id).filter(|_| is_apart),
        "stays": stays(session, work, pointers),
        "pointers": pointers.to(&session.id).iter().map(Pointer::json).collect::<Vec<_>>(),
    })
}

/// What one look has in hand.
struct Look {
    memory: Memory,
    projects: Projects,
    pointers: Pointers,
    sessions: Vec<Value>,
}

impl Look {
    /// What `agent` keeps, with its sessions added to the others.
    fn take(&mut self, agent: &dyn AgentSessions) -> Value {
        let key = agent.agent();
        let places = places(key);
        let found = match agent.find(&places) {
            Ok(Some(found)) => found,
            Ok(None) => return agent_json(key, value("SESSION_AGENT_STATES", "notInstalled")),
            Err(why) => {
                eprintln!("ns: the sessions of {key} could not be read: {why}");
                return agent_json(key, value("SESSION_AGENT_STATES", "failed"));
            }
        };
        for why in &found.missed {
            eprintln!("ns: a part of what {key} keeps could not be read: {why}");
        }
        let kept_before = self.memory.has_any(key);
        let mut bytes = 0;
        let mut unread = 0;
        let work = AtWork::of(agent, &places, &found.sessions);
        for session in &found.sessions {
            let measured = self.memory.session(agent, session);
            bytes += measured.as_ref().map_or(0, |of| of.bytes);
            let says_nothing = |words: &Words| words.title.is_none() && words.folder.is_none();
            let own = measured.as_ref().is_none_or(|of| says_nothing(&of.words));
            unread += usize::from(session.record.is_some() && own && says_nothing(&session.told));
            self.sessions.push(session_json(
                key,
                session,
                measured.as_ref(),
                &work,
                &mut self.projects,
                &self.pointers,
            ));
        }
        let stores: Vec<Value> = found
            .stores
            .iter()
            .filter_map(|store| {
                let room = self.memory.store(agent, &store.files)?;
                bytes += room;
                let path = store.files.first()?.display().to_string();
                Some(json!({ "path": path, "bytes": room, "sessions": store.sessions }))
            })
            .collect();
        self.memory.keep_only(key, &found);
        let mut told = agent_json(key, standing(&found, kept_before, unread));
        told["bytes"] = json!(bytes);
        told["sessions"] = json!(found.sessions.len());
        told["stores"] = json!(stores);
        told["unknown"] = json!(found.unknown);
        told["trash"] = json!(has_trash(&places));
        told
    }
}

fn agent_json(key: &str, state: &str) -> Value {
    json!({ "agent": key, "state": state, "bytes": 0, "sessions": 0, "stores": [], "unknown": 0, "trash": true })
}

/// Every session of every agent, with what each agent's take together.
///
/// # Errors
/// The list of projects cannot be read.
pub fn all() -> Result<Value, String> {
    let _one = LOOK.lock().unwrap_or_else(PoisonError::into_inner);
    let projects = Projects::listed()?;
    let mut look = Look {
        memory: Memory::read(),
        pointers: Pointers::of(&projects.listed),
        projects,
        sessions: Vec::new(),
    };
    let agents: Vec<Value> = system::all()
        .iter()
        .map(|agent| look.take(agent.as_ref()))
        .collect();
    let measured = look.memory.measured();
    if let Err(why) = look.memory.keep() {
        eprintln!("ns: the sizes of the agents' sessions could not be kept: {why}");
    }
    let at = clock::epoch_millis();
    *last_room() = Some(Arc::new(Room::of(&agents, &look.sessions, at)));
    Ok(json!({
        "agents": agents,
        "sessions": look.sessions,
        "measured": measured,
        "at": at,
    }))
}

/// The session `id` among those `agent` keeps, with all that was found of them.
fn find(agent: &dyn AgentSessions, id: &str) -> Result<(Session, Found), ShowError> {
    let found = agent
        .find(&places(agent.agent()))
        .map_err(|e| ShowError::Failed(e.to_string()))?
        .ok_or(ShowError::NotFound)?;
    let session = found.sessions.iter().find(|session| session.id == id);
    Ok((session.cloned().ok_or(ShowError::NotFound)?, found))
}

/// Show the session `id` of `agent` in the system's file manager.
///
/// # Errors
/// There is no such session, or it cannot be shown.
pub fn show(agent: &str, id: &str) -> Result<(), ShowError> {
    let one = system::all()
        .iter()
        .find(|one| one.agent() == agent)
        .ok_or(ShowError::NotFound)?;
    let (session, found) = find(one.as_ref(), id)?;
    let path = session
        .record
        .or_else(|| session.paths.into_iter().next())
        .or_else(|| {
            found
                .stores
                .into_iter()
                .find_map(|s| s.files.into_iter().next())
        })
        .ok_or(ShowError::NotFound)?;
    process::show_in_folder(&path).map_err(|e| ShowError::Failed(e.to_string()))
}
