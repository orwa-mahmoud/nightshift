//! What an agent was given besides the person's messages, in a conversation and in a shift, and every
//! memory the agents of this computer saved: each with its file, which the person reads, changes and
//! deletes from the app. Only a file one of these lists named is ever read, written or deleted.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nightshift_domain::chosen_skills::Chosen;
use nightshift_domain::session_spend;
use nightshift_domain::session_words::{self, SESSION_FIELD};
use nightshift_domain::skill::{header_field, SKILL_FILE};
use nightshift_domain::told::{index_without, within, Heard, Kind, Lock, Owner, Skill, Standing};
use serde_json::{json, Value};

use super::chat::{Chat, ChatError};
use super::contract::value;
use super::history;
use super::records::{self, RecordError};
use super::shifts;
use crate::host::accounts::{self, Settings};
use crate::host::conversation_size;
use crate::host::told::{self as files, Instructions};
use crate::host::{host_adapter, hosts, observed, ownership};
use crate::project::site::Site;
use crate::rules::skills::Found;
use crate::shift::lease;
use crate::shift::shift_records;
use crate::system::fs::{self, OnDisk as _};
use crate::system::write;

mod review;
pub use review::{Of, Scope};

/// Why a request about what an agent was given was not answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToldError {
    /// No such conversation or shift, or a file none of the lists named.
    NotFound,
    /// The change is not one, or the file is not the person's to change; the words say why.
    Invalid(String),
    /// The file changed since the person opened it.
    Changed,
    /// Something cannot be read or written; the message names it.
    Unreadable(String),
}

impl From<ChatError> for ToldError {
    fn from(e: ChatError) -> Self {
        match e {
            ChatError::Unknown(_) => Self::NotFound,
            ChatError::Invalid(why) => Self::Invalid(why),
            other => Self::Unreadable(format!("{other:?}")),
        }
    }
}

impl From<RecordError> for ToldError {
    fn from(e: RecordError) -> Self {
        match e {
            RecordError::NotFound => Self::NotFound,
            RecordError::Unreadable(why) => Self::Unreadable(why),
        }
    }
}

/// One thing an agent was given, or could have been.
struct Entry {
    kind: Kind,
    /// Which of Nightshift's own it is, as the contract's `TOLD_PARTS` names it.
    part: Option<&'static str>,
    owner: Owner,
    name: String,
    description: String,
    path: Option<PathBuf>,
    /// Its words, for one that is in no file.
    text: Option<String>,
    standing: Standing,
    tokens: usize,
    changed: bool,
    lock: Option<Lock>,
}

impl Entry {
    fn to_json(&self) -> Value {
        json!({
            "kind": self.kind.key(), "part": self.part, "owner": self.owner.key(), "name": self.name,
            "description": self.description,
            "path": self.path.as_ref().map(|p| p.display().to_string()),
            "text": self.text, "standing": self.standing.key(), "tokens": self.tokens,
            "changed": self.changed, "lock": self.lock.map(Lock::key),
        })
    }
}

/// A conversation whose agent's list is made: its host, the settings it works with, the folder it
/// works in and its own record.
struct Talk<'t> {
    host: &'t str,
    at: Settings,
    folder: PathBuf,
    record: Option<PathBuf>,
}

/// What the agent of one conversation or shift was given.
struct Listing {
    /// The agent; `None` for a shift no agent has worked.
    host: Option<String>,
    folder: PathBuf,
    is_reported: bool,
    entries: Vec<Entry>,
}

impl Listing {
    /// The contract's `ToldResponse`.
    fn to_json(&self) -> Value {
        json!({
            "host": self.host, "reported": self.is_reported,
            "known": self.host.as_deref().is_none_or(files::is_known),
            "entries": self.entries.iter().map(Entry::to_json).collect::<Vec<_>>(),
        })
    }
}

/// A file a list named: what it is, and why it is not changed from the app.
#[derive(Debug, Clone)]
struct Known {
    host: String,
    kind: Kind,
    lock: Option<Lock>,
}

/// What each agent was given, and the files the person may change.
pub struct Told {
    chat: Arc<Chat>,
    /// Every file the lists named so far.
    listed: Mutex<BTreeMap<PathBuf, Known>>,
}

fn length(text: &str) -> usize {
    text.chars().count()
}

/// The text of the file at `path`, bytes that are none replaced.
fn text_of(path: &Path) -> std::io::Result<String> {
    fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// What a file is called where nothing in it says: its name, without the ending of a text file.
fn name_of(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Why something of `owner` is not changed from the app.
fn lock_of(owner: Owner) -> Option<Lock> {
    match owner {
        Owner::Person | Owner::Project => None,
        Owner::Company => Some(Lock::Company),
        Owner::Plugin => Some(Lock::Plugin),
        Owner::Synced => Some(Lock::Synced),
        Owner::Agent => Some(Lock::Agent),
        Owner::Nightshift => Some(Lock::Nightshift),
    }
}

/// Whether the file at `path` was written after `at`, a moment as a host's record writes it.
fn written_since(path: &Path, at: Option<&str>) -> bool {
    let given = at.and_then(nightshift_domain::calendar::utc_epoch);
    matches!((fs::written_at(path), given), (Some(written), Some(given)) if written > given)
}

/// Whether a conversation's record says which files its agent was given.
fn names_files(heard: &Heard) -> bool {
    heard.files.is_some() || heard.joined.is_some()
}

/// Whether the record says which memories the agent was given.
fn tells_of_memories(heard: &Heard) -> bool {
    names_files(heard) || !heard.memories.is_empty()
}

impl Talk<'_> {
    fn tokens(&self, text: &str) -> usize {
        files::tokens(self.host, length(text))
    }

    /// What the conversation's own record says; `None` when it has none that says anything.
    fn heard(&self) -> Result<Option<Heard>, ToldError> {
        let Some((adapter, record)) = host_adapter::for_host(self.host).zip(self.record.as_ref())
        else {
            return Ok(None);
        };
        adapter
            .heard(record)
            .map(Some)
            .map_err(|e| ToldError::Unreadable(format!("reading {} failed: {e}", record.display())))
    }

    /// The instruction files: the ones the record names, then the ones on disk it does not.
    fn instructions(&self, heard: &Heard) -> Vec<Entry> {
        let on_disk = files::instructions(self.host, &self.at, &self.folder);
        let given = heard.files.as_deref().unwrap_or_default();
        let mut out: Vec<Entry> = given
            .iter()
            .filter(|file| self.memory_folder_of(Path::new(&file.path)).is_none())
            .map(|file| {
                let path = PathBuf::from(&file.path);
                let owner = on_disk
                    .iter()
                    .find(|known| known.path == path)
                    .map_or_else(|| self.owner_of(&path), |known| known.owner);
                self.given(Kind::Instructions, owner, path, &file.text, heard)
            })
            .collect();
        out.extend(
            on_disk
                .into_iter()
                .filter(|file| !given.iter().any(|g| Path::new(&g.path) == file.path))
                .map(|file| self.on_disk(file, heard)),
        );
        out
    }

    fn owner_of(&self, path: &Path) -> Owner {
        if path.starts_with(self.at.folder(self.host)) {
            Owner::Person
        } else {
            Owner::Project
        }
    }

    /// An entry for a file the record gives with the text `given`.
    fn given(&self, kind: Kind, owner: Owner, path: PathBuf, given: &str, heard: &Heard) -> Entry {
        let now = text_of(&path).unwrap_or_default();
        // A host may leave a file's comments and header out, so a text that differs says nothing until
        // the file was written again.
        let changed = now.trim() != given.trim() && written_since(&path, heard.at.as_deref());
        let is_cut = kind == Kind::Memory && within(given, &now) == Some(Standing::Start);
        Entry {
            kind,
            part: None,
            owner,
            name: file_name(&path),
            description: String::new(),
            text: None,
            standing: if is_cut && !changed {
                Standing::Start
            } else {
                Standing::Whole
            },
            tokens: self.tokens(given),
            changed,
            lock: lock_of(owner),
            path: Some(path),
        }
    }

    /// An entry for an instruction file on disk that the record does not name.
    fn on_disk(&self, file: Instructions, heard: &Heard) -> Entry {
        let standing = match &heard.joined {
            Some(joined) => within(joined, &file.text),
            None => None,
        };
        let standing = standing.unwrap_or(match (file.is_for_files, names_files(heard)) {
            (true, _) => Standing::Later,
            (false, true) => Standing::Unread,
            (false, false) => Standing::Expected,
        });
        Entry {
            kind: Kind::Instructions,
            part: None,
            owner: file.owner,
            name: file_name(&file.path),
            description: header_field(&file.text, "description").unwrap_or_default(),
            text: None,
            standing,
            tokens: self.tokens(&file.text),
            changed: false,
            lock: lock_of(file.owner),
            path: Some(file.path),
        }
    }

    /// The folder of memories `path` is in, when it is one's.
    fn memory_folder_of(&self, path: &Path) -> Option<PathBuf> {
        files::memories(self.host, &self.at)
            .into_iter()
            .map(|m| m.folder)
            .find(|folder| path.starts_with(folder))
    }

    /// Whether `memories` are of this conversation's project, or for every one.
    fn are_this_projects(&self, memories: &files::Memories, heard: &Heard) -> bool {
        let is_beside_record =
            || memories.folder.parent() == self.record.as_deref().and_then(Path::parent);
        let is_given = || {
            heard
                .files
                .iter()
                .flatten()
                .any(|file| Path::new(&file.path).starts_with(&memories.folder))
        };
        // Without a record that says, the memories of the conversation's own folder are the likely ones.
        let is_of_folder = || {
            !tells_of_memories(heard)
                && host_adapter::for_host(self.host)
                    .and_then(|a| a.project_of_memories(&memories.folder))
                    .is_some_and(|of| {
                        fs::resolved_or_same(Path::new(&of)) == fs::resolved_or_same(&self.folder)
                    })
        };
        memories.project.is_none() || is_beside_record() || is_given() || is_of_folder()
    }

    /// The memories of this conversation's project, and those for every project.
    fn memories(&self, heard: &Heard) -> Vec<Entry> {
        files::memories(self.host, &self.at)
            .iter()
            .filter(|memories| self.are_this_projects(memories, heard))
            .flat_map(|memories| self.memories_in(&memories.folder, heard))
            .collect()
    }

    /// The memories in `folder`, each with how much of it was given.
    fn memories_in(&self, folder: &Path, heard: &Heard) -> Vec<Entry> {
        let given = |path: &Path| {
            heard
                .files
                .iter()
                .flatten()
                .find(|file| Path::new(&file.path) == path)
        };
        let index = files::memory_index(self.host, folder);
        let index_text = index
            .as_deref()
            .and_then(|at| match given(at) {
                Some(file) => Some(file.text.clone()),
                None if tells_of_memories(heard) => None,
                None => text_of(at).ok(),
            })
            .unwrap_or_default();
        memory_files(folder)
            .into_iter()
            .map(|(path, text)| {
                let Some(file) = given(&path) else {
                    let is_index = index.as_ref() == Some(&path);
                    return self.memory(path, &text, heard, (is_index, &index_text));
                };
                let mut entry = self.given(Kind::Memory, Owner::Person, path, &file.text, heard);
                entry.lock = files::memory_lock(self.host);
                entry
            })
            .collect()
    }

    /// The memory at `path`, which the record does not give as a file; `index_text` is what was given
    /// of the list of memories, and `is_index` says that this file is that list.
    fn memory(
        &self,
        path: PathBuf,
        text: &str,
        heard: &Heard,
        (is_index, index_text): (bool, &str),
    ) -> Entry {
        let file = file_name(&path);
        let is_named =
            || index_text.contains(&file) || heard.memories.iter().any(|told| told.contains(&file));
        let standing = if heard.called_for(&path.display().to_string()) {
            Standing::Whole
        } else if is_index && !tells_of_memories(heard) {
            Standing::Expected
        } else if let Some(standing) = heard.memories.iter().find_map(|told| within(told, text)) {
            standing
        } else if is_named() {
            Standing::Named
        } else {
            Standing::Unread
        };
        let (name, description) = memory_words(&path, text);
        let tokens = if standing == Standing::Named {
            let line = index_text.lines().find(|line| line.contains(&file));
            self.tokens(line.unwrap_or(&description))
        } else {
            self.tokens(text)
        };
        Entry {
            kind: Kind::Memory,
            part: None,
            owner: Owner::Person,
            name,
            description,
            text: None,
            standing,
            tokens,
            changed: false,
            lock: files::memory_lock(self.host),
            path: Some(path),
        }
    }

    /// The skills: the ones the record names, then the project's and the person's own on disk that
    /// it does not.
    fn skills(&self, heard: &Heard) -> Vec<Entry> {
        let packages = files::skill_packages(self.host, &self.at, &self.folder);
        let mut out: Vec<Entry> = Vec::new();
        for skill in &heard.skills {
            out.push(self.told_skill(skill, &packages, heard));
        }
        for (owner, found) in &packages {
            let file = files::skill_file(found);
            let Ok(package) = &found.package else {
                continue;
            };
            let is_told = out.iter().any(|e| e.path.as_ref() == Some(&file));
            // One only a person may call is never offered to the agent.
            let is_persons_to_call = package
                .other
                .iter()
                .any(|field| field.trim() == "disable-model-invocation: true");
            // Their folders keep the skills that are turned off, or another account's, too.
            let is_uncertain =
                matches!(owner, Owner::Plugin | Owner::Synced) && !heard.skills.is_empty();
            if is_told || is_persons_to_call || is_uncertain {
                continue;
            }
            let standing = if heard.called_for(&file.display().to_string()) {
                Standing::Whole
            } else if heard.skills.is_empty() {
                Standing::Expected
            } else {
                Standing::Unread
            };
            out.push(Entry {
                kind: Kind::Skill,
                part: None,
                owner: *owner,
                name: package.key.clone(),
                description: package.description.clone(),
                text: None,
                standing,
                tokens: self.tokens(&package.description),
                changed: false,
                lock: lock_of(*owner),
                path: Some(file),
            });
        }
        out
    }

    /// An entry for a skill the record names.
    fn told_skill(&self, skill: &Skill, packages: &[(Owner, Found)], heard: &Heard) -> Entry {
        let named = skill.path.as_deref().map(PathBuf::from);
        let package = match &named {
            Some(file) => packages
                .iter()
                .find(|(_, found)| files::skill_file(found) == *file),
            None => files::package(packages, &skill.name, &skill.description),
        };
        let path = named.or_else(|| package.map(|(_, found)| files::skill_file(found)));
        let is_plugins = files::plugin_and_skill(&skill.name).0.is_some();
        let owner = match (package, &path) {
            (Some((Owner::Synced, _)), _) => Owner::Synced,
            _ if is_plugins => Owner::Plugin,
            (Some((owner, _)), _) => *owner,
            (None, Some(file)) if files::is_in_plugins(file) => Owner::Plugin,
            (None, _) => Owner::Agent,
        };
        let is_read = heard.read_skills.contains(&skill.name)
            || path
                .as_ref()
                .is_some_and(|file| heard.called_for(&file.display().to_string()));
        let said = format!("{}: {}", skill.name, skill.description);
        let read = path
            .as_deref()
            .filter(|_| is_read)
            .and_then(|file| text_of(file).ok());
        Entry {
            kind: Kind::Skill,
            part: None,
            owner,
            name: skill.name.clone(),
            description: skill.description.clone(),
            text: None,
            standing: if is_read {
                Standing::Whole
            } else {
                Standing::Named
            },
            tokens: self.tokens(&said) + read.map_or(0, |text| self.tokens(&text)),
            changed: false,
            lock: lock_of(owner),
            path,
        }
    }

    /// An entry for what Nightshift itself adds.
    fn nightshifts(&self, part: &str, words: Words, standing: Standing) -> Option<Entry> {
        let (text, path) = match words {
            Words::Said(text) => (text, None),
            Words::File(path) => (text_of(&path).ok()?, Some(path)),
        };
        (!text.trim().is_empty()).then(|| Entry {
            kind: Kind::Nightshift,
            part: Some(value("TOLD_PARTS", part)),
            owner: Owner::Nightshift,
            name: String::new(),
            description: String::new(),
            standing,
            tokens: self.tokens(&text),
            changed: false,
            lock: Some(Lock::Nightshift),
            text: path.is_none().then_some(text),
            path,
        })
    }

    /// An entry for a skill the person chose for the conversation, whose text went with a message.
    fn chosen(&self, chosen: &Chosen) -> Entry {
        let path = PathBuf::from(&chosen.folder).join(SKILL_FILE);
        Entry {
            kind: Kind::Skill,
            part: None,
            owner: Owner::Person,
            name: chosen.skill.key.clone(),
            description: text_of(&path)
                .ok()
                .and_then(|text| header_field(&text, "description"))
                .unwrap_or_default(),
            text: None,
            standing: Standing::Whole,
            tokens: self.tokens(&chosen.instructions),
            changed: false,
            // The skill libraries have a page of their own, where a library's skill is customized.
            lock: Some(Lock::Nightshift),
            path: Some(path),
        }
    }

    /// Everything the agent was given, `added` being what Nightshift added.
    fn entries(&self, heard: &Heard, added: Vec<Entry>) -> Vec<Entry> {
        let mut all = self.instructions(heard);
        all.extend(self.memories(heard));
        for skill in self.skills(heard) {
            if !added
                .iter()
                .any(|a| a.path.is_some() && a.path == skill.path)
            {
                all.push(skill);
            }
        }
        all.extend(added);
        all.extend(self.nightshifts(
            "notices",
            Words::Said(heard.hooks.join("\n\n")),
            Standing::Whole,
        ));
        all
    }
}

/// Where the words of what Nightshift adds are.
enum Words {
    Said(String),
    File(PathBuf),
}

/// The files of memories in `folder`, each with its text.
fn memory_files(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let walked = fs::walk(folder, |path, about| {
        if about.is_file() && path.extension().is_some_and(|e| e == "md") {
            found.push(path.to_path_buf());
        }
    });
    if let Err(e) = walked {
        eprintln!("ns ui: listing the memories failed: {e}");
    }
    found
        .into_iter()
        .filter_map(|path| match text_of(&path) {
            Ok(text) => Some((path, text)),
            Err(e) => {
                eprintln!("ns ui: reading {} failed: {e}", path.display());
                None
            }
        })
        .collect()
}

/// What a memory is called and is about, as its header says.
fn memory_words(path: &Path, text: &str) -> (String, String) {
    let says = |key| header_field(text, key).filter(|said| !said.is_empty());
    (
        says("name").unwrap_or_else(|| name_of(path)),
        says("description").unwrap_or_default(),
    )
}

impl Told {
    /// What is given in the conversations of `chat`, and in the project's shifts.
    #[must_use]
    pub fn new(chat: &Arc<Chat>) -> Self {
        Self {
            chat: Arc::clone(chat),
            listed: Mutex::new(BTreeMap::new()),
        }
    }

    fn known(&self) -> MutexGuard<'_, BTreeMap<PathBuf, Known>> {
        self.listed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn remember(&self, path: &Path, host: &str, kind: Kind, lock: Option<Lock>) {
        self.known().insert(
            path.to_path_buf(),
            Known {
                host: host.to_owned(),
                kind,
                lock,
            },
        );
    }

    fn remember_all(&self, host: &str, entries: &[Entry]) {
        for entry in entries {
            if let Some(path) = &entry.path {
                self.remember(path, host, entry.kind, entry.lock);
            }
        }
    }

    /// What the agent of `talk` was given, `added` being what Nightshift added.
    fn answer(&self, talk: &Talk, heard: Option<&Heard>, added: Vec<Entry>) -> Listing {
        let nothing = Heard::default();
        let known = heard.unwrap_or(&nothing);
        let entries = talk.entries(known, added);
        self.remember_all(talk.host, &entries);
        let is_expected = entries
            .iter()
            .any(|e| e.standing == Standing::Expected && e.kind != Kind::Nightshift);
        Listing {
            host: Some(talk.host.to_owned()),
            folder: talk.folder.clone(),
            is_reported: heard.is_some() && !is_expected,
            entries,
        }
    }

    /// What the agent of the conversation `id` was given.
    ///
    /// # Errors
    /// No such conversation, or its records cannot be read.
    pub fn of_session(&self, id: &str) -> Result<Value, ToldError> {
        self.listing_of_session(id).map(|l| l.to_json())
    }

    fn listing_of_session(&self, id: &str) -> Result<Listing, ToldError> {
        let told = self.chat.told(id)?;
        let account = told
            .connection
            .as_deref()
            .and_then(|connection| accounts::of(&told.host, connection));
        let at = settings(account.as_deref())?;
        let record = told
            .host_session
            .as_deref()
            .and_then(|session| host_adapter::for_host(&told.host)?.record_of(&at, session));
        let talk = Talk {
            host: &told.host,
            at,
            folder: told.folder,
            record,
        };
        // Before the first message nothing has been given yet.
        let standing = if told.host_session.is_some() {
            Standing::Whole
        } else {
            Standing::Expected
        };
        let mut added: Vec<Entry> = told.skills.iter().map(|c| talk.chosen(c)).collect();
        added.extend(talk.nightshifts("purpose", Words::Said(told.purpose), standing));
        if let Some(character) = told.character {
            added.extend(talk.nightshifts("character", Words::Said(character), standing));
        }
        Ok(self.answer(&talk, talk.heard()?.as_ref(), added))
    }

    /// What the agent that works the shift `shift_id` of `project` was given: the conversation its
    /// records name.
    ///
    /// # Errors
    /// No such shift, or its records cannot be read.
    pub fn of_shift(&self, project: &Path, shift_id: &str) -> Result<Value, ToldError> {
        self.listing_of_shift(project, shift_id)
            .map(|l| l.to_json())
    }

    fn listing_of_shift(&self, project: &Path, shift_id: &str) -> Result<Listing, ToldError> {
        let (shift, _) = shifts::one(project, shift_id)?;
        let nobody = Listing {
            host: None,
            folder: project.to_path_buf(),
            is_reported: false,
            entries: Vec::new(),
        };
        let site = Site::open(project, None)
            .map(|site| site.for_shift(&shift.live_name))
            .map_err(|e| ToldError::Unreadable(format!("the layout table: {e:?}")))?;
        let Some(held) = self.held_of_shift(&site, &shift)? else {
            return Ok(nobody);
        };
        let host = held.host;
        let session = held.session;
        let account = accounts::of_shift(&site, &host).or_else(|| {
            held.connection
                .as_deref()
                .and_then(|id| accounts::of(&host, id))
        });
        let at = settings(account.as_deref())?;
        let record = observed::transcript_of(&session)
            .filter(|record| record.holds_file())
            .or_else(|| host_adapter::for_host(&host)?.record_of(&at, &session));
        let talk = Talk {
            host: &host,
            at,
            folder: project.to_path_buf(),
            record,
        };
        let item = shift.open_item_id().and_then(|id| {
            let item = shift.items.iter().find(|item| item.id == id)?;
            item.path.clone()
        });
        let added = [("contract", shift.punch_list.clone()), ("item", item)]
            .into_iter()
            .filter_map(|(part, path)| {
                talk.nightshifts(part, Words::File(project.join(path?)), Standing::Expected)
            })
            .collect();
        Ok(self.answer(&talk, talk.heard()?.as_ref(), added))
    }

    /// The conversation that last worked `shift`: the live session while one is held, else the
    /// last one its worker records, its session lines, its lease, the conversation Start kept, or
    /// a conversation of this app still name.
    fn held_of_shift(&self, site: &Site, shift: &shifts::Shift) -> Result<Option<Held>, ToldError> {
        if ownership::session_present(site) {
            if let Some(host) = shift_records::recorded_host(site) {
                return Ok(Some(Held {
                    host,
                    session: shift_records::session_line(site, 1),
                    connection: None,
                }));
            }
        }
        if let Some(held) = last_conversation_in_records(shift)? {
            return Ok(Some(held));
        }
        if let Some(held) = lease::load(site).and_then(|held| {
            (!held.session.is_empty() && !held.host.is_empty()).then_some(Held {
                host: held.host,
                session: held.session,
                connection: None,
            })
        }) {
            return Ok(Some(held));
        }
        if let Some(session) = kept_at_start(shift)? {
            let host = last_host_in_records(shift)?
                .or_else(|| {
                    last_worker_of(shift)
                        .ok()
                        .flatten()
                        .map(|(_, held)| held.host)
                })
                .or_else(|| shift_records::recorded_host(site));
            if let Some(host) = host {
                return Ok(Some(Held {
                    host,
                    session,
                    connection: None,
                }));
            }
        }
        if let Some(held) = self.held_in_chat(shift) {
            return Ok(Some(held));
        }
        Ok(last_host_in_records(shift)?
            .or_else(|| shift_records::recorded_host(site))
            .map(|host| Held {
                host,
                session: String::new(),
                connection: None,
            }))
    }

    /// A conversation of this app bound to the shift, newest first.
    fn held_in_chat(&self, shift: &shifts::Shift) -> Option<Held> {
        let summary = self.chat.list().into_iter().find(|session| {
            session.shift_id.as_deref() == Some(shift.id.as_str())
                || session.shift_id.as_deref() == Some(shift.live_name.as_str())
        })?;
        let told = self.chat.told(&summary.id).ok()?;
        Some(Held {
            host: told.host,
            session: told.host_session.unwrap_or_default(),
            connection: told.connection,
        })
    }

    /// Every memory the agents of this computer saved, for each host and each account of it.
    #[must_use]
    pub fn memories(&self) -> Value {
        let mut problems = Vec::new();
        let mut all: Vec<Value> = Vec::new();
        let mut seen: Vec<PathBuf> = Vec::new();
        for host in hosts::names() {
            for memories in accounts::settings_of_all(host)
                .iter()
                .flat_map(|at| files::memories(host, at))
            {
                let folder = fs::resolved_or_same(&memories.folder);
                if seen.contains(&folder) {
                    continue;
                }
                seen.push(folder);
                match fs::read_dir(&memories.folder) {
                    Ok(_) => all.extend(self.saved(host, memories)),
                    Err(e) => problems.push(format!("{}: {e}", memories.folder.display())),
                }
            }
        }
        json!({ "memories": all, "problems": problems })
    }

    /// Each of `memories` that agents of `host` saved, as the contract lists them.
    fn saved(&self, host: &str, memories: files::Memories) -> Vec<Value> {
        let lock = files::memory_lock(host);
        let project = memories.project.map(|name| {
            host_adapter::for_host(host)
                .and_then(|a| a.project_of_memories(&memories.folder))
                .unwrap_or(name)
        });
        let index = files::memory_index(host, &memories.folder);
        memory_files(&memories.folder)
            .into_iter()
            .map(|(path, text)| {
                self.remember(&path, host, Kind::Memory, lock);
                let (name, description) = memory_words(&path, &text);
                json!({
                    "host": host, "path": path.display().to_string(), "name": name,
                    "description": description, "project": project,
                    "tokens": files::tokens(host, length(&text)),
                    "writtenAt": fs::written_at(&path).map(nightshift_domain::calendar::utc_text),
                    "index": index.as_ref() == Some(&path),
                    "lock": lock.map(Lock::key),
                })
            })
            .collect()
    }

    /// The file at `path` with what the lists say of it.
    fn listed(&self, path: &str) -> Result<(PathBuf, Known), ToldError> {
        let path = PathBuf::from(path);
        let known = self.known().get(&path).cloned();
        known.map(|known| (path, known)).ok_or(ToldError::NotFound)
    }

    /// [`Told::listed`], for a file the person may change.
    fn changeable(&self, path: &str) -> Result<(PathBuf, Known), ToldError> {
        let (path, known) = self.listed(path)?;
        match known.lock {
            None => Ok((path, known)),
            Some(lock) => Err(ToldError::Invalid(format!(
                "{} is not changed from the app: {}",
                path.display(),
                lock.key()
            ))),
        }
    }

    /// The listed file at `path`, as the contract's `ToldFile`.
    ///
    /// # Errors
    /// No list named it, it is gone, or it cannot be read.
    pub fn file(&self, path: &str) -> Result<Value, ToldError> {
        let (path, known) = self.listed(path)?;
        let text = read(&path)?;
        let removes = removed_with(&path, known.kind);
        let mut count = 0;
        if removes.is_link() {
            count = 1;
        } else {
            fs::walk(&removes, |_, about| count += usize::from(!about.is_dir()))
                .map_err(|e| ToldError::Unreadable(e.to_string()))?;
        }
        Ok(json!({
            "path": path.display().to_string(), "text": text,
            "linkTo": path.is_link().then(|| fs::resolved_or_same(&path).display().to_string()),
            "removes": removes.display().to_string(), "files": count,
            "index": index_of(&path, &known)?.map(|(index, _)| index.display().to_string()),
            "lock": known.lock.map(Lock::key),
        }))
    }

    /// Write `text` as the listed file at `path`, which held `was` when the person opened it. A link's
    /// file is written, and the link stays.
    ///
    /// # Errors
    /// No list named it, it is not the person's to change, it changed since, or it cannot be written.
    pub fn save(&self, path: &str, text: &str, was: &str) -> Result<Value, ToldError> {
        let (file, _) = self.changeable(path)?;
        if read(&file)? != was {
            return Err(ToldError::Changed);
        }
        let target = fs::resolved(&file).map_err(|e| unreadable(&file, &e))?;
        write::replace(&target, text).map_err(|e| {
            ToldError::Unreadable(format!("writing {} failed: {e}", target.display()))
        })?;
        self.file(path)
    }

    /// Delete the listed file at `path`: a skill with its whole folder, a memory with the line of its
    /// index that leads to it, and of a link the link alone.
    ///
    /// # Errors
    /// No list named it, it is not the person's to change, or it cannot be deleted.
    pub fn delete(&self, path: &str) -> Result<(), ToldError> {
        let (file, known) = self.changeable(path)?;
        if !file.is_named() {
            return Err(ToldError::NotFound);
        }
        let index = index_of(&file, &known)?;
        let removes = removed_with(&file, known.kind);
        let failed =
            |e| ToldError::Unreadable(format!("deleting {} failed: {e}", removes.display()));
        if removes.is_link() || !removes.holds_folder() {
            fs::remove_file(&removes).map_err(failed)?;
        } else {
            fs::remove_dir_all(&removes).map_err(failed)?;
        }
        self.known().remove(&file);
        if let Some((index, left)) = index {
            write::replace(&index, &left).map_err(|e| {
                ToldError::Unreadable(format!("writing {} failed: {e}", index.display()))
            })?;
        }
        Ok(())
    }
}

/// The host, the conversation and the connection a shift's records still name.
struct Held {
    host: String,
    session: String,
    connection: Option<String>,
}

/// Session lines kept with the shift and with each of its agents.
fn session_lines_of(shift: &shifts::Shift) -> Result<Vec<String>, ToldError> {
    let table = records::layout()?;
    let mut dirs = vec![shift.dir.clone()];
    dirs.extend(
        records::agents_of(&shift.dir)?
            .into_iter()
            .map(|(_, _, dir)| dir),
    );
    let mut lines = Vec::new();
    for dir in dirs {
        lines.extend(history::kept_sessions(&table, &dir)?);
    }
    Ok(lines)
}

/// The last `field=` of a worker-result record.
fn worker_field<'a>(text: &'a str, field: &str) -> &'a str {
    let prefix = format!("{field}=");
    text.lines()
        .rev()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or("")
}

/// The host a session line ran on last: one host, or the last of several.
fn host_of_line(line: &str, spend: &session_spend::Spend) -> Option<String> {
    if let Some((host, _)) = spend.agent() {
        return Some(host);
    }
    let ran = session_words::ran_on(line);
    let last = ran.rsplit('+').next().unwrap_or("");
    let named = last.split_once(" (").map_or(last, |(host, _)| host);
    let host = named.split_once('/').map_or(named, |(host, _)| host);
    (!host.is_empty()).then(|| host.to_owned())
}

/// The later of the last worker that named a conversation and the last session line that did.
fn last_conversation_in_records(shift: &shifts::Shift) -> Result<Option<Held>, ToldError> {
    let worker = last_worker_of(shift)?.filter(|(_, held)| !held.session.is_empty());
    let named = last_named_in_records(shift)?;
    Ok(match (worker, named) {
        (Some((when, _)), Some((named_when, named))) if named_when > when => Some(named),
        (Some((_, held)), _) | (None, Some((_, held))) => Some(held),
        (None, None) => None,
    })
}

/// The latest worker-result of the shift and of each of its agents, by when it ended or began.
fn last_worker_of(shift: &shifts::Shift) -> Result<Option<(u64, Held)>, ToldError> {
    let table = records::layout()?;
    let mut dirs = vec![shift.dir.clone()];
    dirs.extend(
        records::agents_of(&shift.dir)?
            .into_iter()
            .map(|(_, _, dir)| dir),
    );
    let mut best: Option<(u64, Held)> = None;
    for dir in dirs {
        let Some(text) = records::text(&records::in_folder(&table, &dir, "worker-result")?)? else {
            continue;
        };
        let host = worker_field(&text, "host");
        if host.is_empty() {
            continue;
        }
        let at = ["ended", "started"]
            .into_iter()
            .find_map(|field| crate::system::clock::recorded_at(worker_field(&text, field)))
            .and_then(|at| u64::try_from(at).ok())
            .unwrap_or(0);
        let connection = worker_field(&text, "connection");
        if best.as_ref().is_none_or(|(when, _)| at >= *when) {
            best = Some((
                at,
                Held {
                    host: host.to_owned(),
                    session: worker_field(&text, "session").to_owned(),
                    connection: (!connection.is_empty()).then(|| connection.to_owned()),
                },
            ));
        }
    }
    Ok(best)
}

/// The latest session line that still names the conversation that worked it.
fn last_named_in_records(shift: &shifts::Shift) -> Result<Option<(u64, Held)>, ToldError> {
    let mut best: Option<(u64, Held)> = None;
    for line in session_lines_of(shift)? {
        let Some(spend) = session_spend::parse(&line) else {
            continue;
        };
        let Some(host) = host_of_line(&line, &spend) else {
            continue;
        };
        let session = session_words::decode(session_words::extra(&line, SESSION_FIELD));
        if session.is_empty() {
            continue;
        }
        let at = spend.ended_at.or(spend.started_at).unwrap_or(0);
        if best.as_ref().is_none_or(|(when, _)| at >= *when) {
            best = Some((
                at,
                Held {
                    host,
                    session,
                    connection: spend.connection,
                },
            ));
        }
    }
    Ok(best)
}

/// The host the latest session line ran on, including one that changed model.
fn last_host_in_records(shift: &shifts::Shift) -> Result<Option<String>, ToldError> {
    let mut best: Option<(u64, String)> = None;
    for line in session_lines_of(shift)? {
        let Some(spend) = session_spend::parse(&line) else {
            continue;
        };
        let Some(host) = host_of_line(&line, &spend) else {
            continue;
        };
        let at = spend.ended_at.or(spend.started_at).unwrap_or(0);
        if best.as_ref().is_none_or(|(when, _)| at >= *when) {
            best = Some((at, host));
        }
    }
    Ok(best.map(|(_, host)| host))
}

/// The conversation Start kept for the morning page, in the shift's usage folder.
fn kept_at_start(shift: &shifts::Shift) -> Result<Option<String>, ToldError> {
    let table = records::layout()?;
    Ok(conversation_size::kept_session(&records::in_folder(
        &table, &shift.dir, "usage",
    )?))
}

fn settings(account: Option<&Path>) -> Result<Settings, ToldError> {
    Settings::of(account)
        .ok_or_else(|| ToldError::Unreadable("the person's home folder is not known".to_owned()))
}

fn unreadable(path: &Path, e: &std::io::Error) -> ToldError {
    if e.kind() == std::io::ErrorKind::NotFound {
        ToldError::NotFound
    } else {
        ToldError::Unreadable(format!("reading {} failed: {e}", path.display()))
    }
}

fn read(path: &Path) -> Result<String, ToldError> {
    text_of(path).map_err(|e| unreadable(path, &e))
}

/// What deleting the entry whose file is `path` removes: a skill's whole folder, else the file.
fn removed_with(path: &Path, kind: Kind) -> PathBuf {
    path.parent()
        .filter(|_| kind == Kind::Skill)
        .unwrap_or(path)
        .to_path_buf()
}

/// The memory index that leads to the file at `path`, and what it holds without the line that does.
fn index_of(path: &Path, known: &Known) -> Result<Option<(PathBuf, String)>, ToldError> {
    let index = path
        .parent()
        .filter(|_| known.kind == Kind::Memory)
        .and_then(|folder| files::memory_index(&known.host, folder))
        .filter(|index| index != path && index.holds_file());
    let Some(index) = index else {
        return Ok(None);
    };
    let left = index_without(&read(&index)?, &file_name(path));
    Ok(left.map(|left| (index, left)))
}
