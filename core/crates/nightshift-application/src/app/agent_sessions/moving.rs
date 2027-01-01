//! Taking sessions out of what their agents keep, to the system's Trash. Everything is looked at again
//! at that moment, so a session that has started to run meanwhile stays.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use nightshift_domain::ports::agent_sessions::{AgentSessions, Found, Places, Session, Words};
use serde_json::{json, Value};

use super::measured::Memory;
use super::pointers::Pointers;
use super::work::AtWork;
use super::{last_room, places, stays, LOOK};
use crate::app::contract::value;
use crate::app::projects;
use crate::system::{agent_sessions as system, fs, open_files, trash};

/// How many sessions go after one look at which of them run.
const AT_ONCE: usize = 20;

/// Which sessions a person wants gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// Each session's agent and id.
    sessions: Vec<(String, String)>,
    /// The person was told that the system has no Trash, and agreed that they are gone for good.
    for_good: bool,
}

impl Asked {
    /// What the body of a request asks for.
    ///
    /// # Errors
    /// It names no session, or one without its agent or its id.
    pub fn parse(body: &Value) -> Result<Self, String> {
        let sessions = body["sessions"]
            .as_array()
            .filter(|all| !all.is_empty())
            .ok_or("the request needs a list named sessions")?;
        let text = |one: &Value, field: &str| {
            let found = one[field].as_str().filter(|text| !text.is_empty());
            found
                .map(str::to_owned)
                .ok_or_else(|| format!("each session needs a text field {field}"))
        };
        Ok(Self {
            sessions: sessions
                .iter()
                .map(|one| Ok((text(one, "agent")?, text(one, "id")?)))
                .collect::<Result<_, String>>()?,
            for_good: body["forGood"] == true,
        })
    }
}

/// What came of each session.
#[derive(Default)]
struct Told {
    moved: Vec<Value>,
    kept: Vec<Value>,
}

impl Told {
    fn keep(&mut self, agent: &str, id: &str, title: Option<&str>, why: &'static str) {
        self.kept
            .push(json!({ "agent": agent, "id": id, "title": title, "why": why }));
    }
}

/// A session that is to go, with what is said of it afterwards.
struct Going<'a> {
    session: &'a Session,
    title: Option<String>,
    bytes: u64,
}

/// What is there of `session`, its record last: until that is gone, the session is still on the list.
fn there(session: &Session) -> Vec<PathBuf> {
    let is_record = |path: &&PathBuf| session.record.as_ref() == Some(*path);
    let (record, others): (Vec<&PathBuf>, Vec<&PathBuf>) =
        session.paths.iter().partition(is_record);
    others
        .into_iter()
        .chain(record)
        .filter(|path| fs::symlink_metadata(path).is_ok())
        .cloned()
        .collect()
}

fn delete(set: &[PathBuf]) -> io::Result<()> {
    for path in set {
        open_files::patiently(|| {
            if fs::symlink_metadata(path)?.is_dir() {
                fs::remove_dir_all(path)
            } else {
                fs::remove_file(path)
            }
        })
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    }
    Ok(())
}

/// Takes each of `sets` away: to the Trash where there is one, else for good when the person agreed.
/// `None` for one that has no Trash without that.
fn take(sets: &[Vec<PathBuf>], for_good: bool) -> Vec<Option<io::Result<()>>> {
    let has_trash = |set: &Vec<PathBuf>| set.iter().all(|path: &PathBuf| trash::takes(path));
    let to_trash: Vec<bool> = sets.iter().map(has_trash).collect();
    let chosen: Vec<Vec<PathBuf>> = sets
        .iter()
        .zip(&to_trash)
        .filter(|(_, goes)| **goes)
        .map(|(set, _)| set.clone())
        .collect();
    let mut put = if chosen.is_empty() {
        Vec::new()
    } else {
        trash::put(&chosen)
    }
    .into_iter();
    sets.iter()
        .zip(to_trash)
        .map(|(set, goes)| {
            if goes {
                put.next()
            } else {
                for_good.then(|| delete(set))
            }
        })
        .collect()
}

/// One agent with what it keeps now.
struct Kept<'a> {
    agent: &'a dyn AgentSessions,
    places: Places,
    found: Found,
}

impl Kept<'_> {
    /// Takes out the sessions `ids`, a few at a time.
    fn take_out(
        &self,
        ids: &[String],
        for_good: bool,
        (memory, pointers): (&mut Memory, &Pointers),
        told: &mut Told,
    ) {
        let key = self.agent.agent();
        for ids in ids.chunks(AT_ONCE) {
            let chosen: Vec<Session> = self
                .found
                .sessions
                .iter()
                .filter(|session| ids.contains(&session.id))
                .cloned()
                .collect();
            for id in ids {
                if chosen.iter().all(|session| session.id != *id) {
                    told.keep(key, id, None, value("SESSION_KEPT", "gone"));
                }
            }
            let work = AtWork::of(self.agent, &self.places, &chosen);
            let mut going = Vec::new();
            let mut sets = Vec::new();
            for session in &chosen {
                let why = stays(session, &work, pointers);
                let measured = memory.session(self.agent, session);
                let (bytes, words) =
                    measured.map_or_else(|| (0, Words::default()), |of| (of.bytes, of.words));
                let title = session.told.clone().or(words).title;
                let set = there(session);
                let why = why.or_else(|| set.is_empty().then(|| value("SESSION_KEPT", "gone")));
                if let Some(why) = why {
                    told.keep(key, &session.id, title.as_deref(), why);
                    continue;
                }
                sets.push(set);
                going.push(Going {
                    session,
                    title,
                    bytes,
                });
            }
            for ((one, set), came) in going.iter().zip(&sets).zip(take(&sets, for_good)) {
                self.tell(one, set, came, told);
            }
        }
    }

    /// Says what came of `one`, whose files were `set`. After an error the disk tells how far it went.
    fn tell(&self, one: &Going, set: &[PathBuf], came: Option<io::Result<()>>, told: &mut Told) {
        let (key, id) = (self.agent.agent(), &one.session.id);
        let is_left = |path: &Path| fs::symlink_metadata(path).is_ok();
        let why = match came {
            None => "noTrash",
            Some(Ok(())) => {
                let (title, bytes) = (&one.title, one.bytes);
                told.moved
                    .push(json!({ "agent": key, "id": id, "title": title, "bytes": bytes }));
                return;
            }
            Some(Err(why)) => {
                eprintln!("ns: the session {id} of {key} could not be taken out: {why}");
                if set.iter().all(|path| is_left(path)) {
                    "failed"
                } else {
                    "inPart"
                }
            }
        };
        told.keep(key, id, one.title.as_deref(), value("SESSION_KEPT", why));
    }
}

/// Takes the sessions that `asked` names out of what their agents keep, each whole, and says of every
/// one that it went or why it stayed.
///
/// # Errors
/// The list of projects cannot be read, which says what belongs to a shift.
pub fn take_out(asked: &Asked) -> Result<Value, String> {
    let _one = LOOK.lock().unwrap_or_else(PoisonError::into_inner);
    let pointers = Pointers::of(&projects::list()?.1);
    let mut memory = Memory::read();
    let mut told = Told::default();
    let mut by_agent: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (agent, id) in &asked.sessions {
        let ids = by_agent.entry(agent).or_default();
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    for (key, ids) in by_agent {
        let agent = system::all().iter().find(|one| one.agent() == key);
        let places = places(key);
        let found = agent.map(|agent| (agent, agent.find(&places)));
        let why = match found {
            Some((agent, Ok(Some(found)))) => {
                let kept = Kept {
                    agent: agent.as_ref(),
                    places,
                    found,
                };
                kept.take_out(&ids, asked.for_good, (&mut memory, &pointers), &mut told);
                continue;
            }
            Some((_, Err(why))) => {
                eprintln!("ns: the sessions of {key} could not be read: {why}");
                "failed"
            }
            Some((_, Ok(None))) | None => "gone",
        };
        for id in &ids {
            told.keep(key, id, None, value("SESSION_KEPT", why));
        }
    }
    // What is told of their room is looked at again.
    *last_room() = None;
    Ok(json!({ "moved": told.moved, "kept": told.kept }))
}
