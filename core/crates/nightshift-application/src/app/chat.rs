//! Chat sessions on any connected agent. Each session keeps its record and Markdown transcript in
//! the person's app folder, streams its events to the screen, asks the person about every
//! permission and question its agent raises, and resumes the host's own conversation after the
//! app restarts. An agent left idle gives its process back; the next message resumes it.

mod asking;
pub mod attachments;
mod carrying_on;
mod characters;
mod chosen;
mod doors;
mod events;
mod left;
pub mod line;
mod opening;
mod process;
mod reading;
mod removing;
mod rewind;
mod scheduled;
mod sending;
mod stopping;
mod told;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use crate::system::app_store::{AppStore, Lazy};
pub(in crate::app) use carrying_on::Carried;
pub use doors::{OpenDoor, SessionDoor};
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::attachment::Outgoing;
use nightshift_domain::character::{self, Applied, Book, Scope};
use nightshift_domain::chat::{self as domain, Answer, Event, Purpose, State, QUESTION_TOOL};
use nightshift_domain::chosen_skills::{self, Chosen};
use nightshift_domain::delegation::AskBefore;
use nightshift_domain::scheduled::Access;
use nightshift_domain::skill::SkillRef;
pub use scheduled::{scheduled_message, ChatPrompts};
use serde_json::{json, Value};

use super::catalog::{Bridge, Sink};
use super::connectors::{Agent, Hooks, Launch, Spawner};
use super::contract::{number, text, value, values};
use super::projects::{self, State as ProjectState};

/// The size of a session's MCP token.
const TOKEN_BYTES: usize = 32;
/// How often idle agents are looked at.
const IDLE_LOOK: Duration = Duration::from_secs(1);

/// Why a chat request did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatError {
    /// No such session.
    Unknown(String),
    /// The request cannot be done as asked, in words a person reads.
    Invalid(String),
    /// Its agent is answering; the person stops it or waits.
    Answering,
    /// A record cannot be read or written.
    Store(String),
    /// The change was made from an older view of the line; the line as it stands is carried.
    Stale(Value),
    /// A message carries attachments that are gone or that its agent cannot take, each as it
    /// stands; nothing of the message was sent.
    Refused(Vec<Value>),
    /// An upload is larger than the limit the person set; it was not kept. The attachment as it
    /// would have been is carried, with the limit.
    TooLarge(Value),
}

/// One part of a change to a conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Part {
    /// It stays as it is, unless the conversation moves to another host.
    #[default]
    Keep,
    /// Back to the host's own default.
    HostDefault,
    Set(String),
}

/// What a change to a conversation names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    /// Another host; `None` when the conversation stays on its host.
    pub host: Option<String>,
    pub connection: Part,
    pub model: Part,
    pub effort: Part,
}

/// A session as the screens list it and its record keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub id: String,
    pub host: String,
    /// The provider connection; `None` is the host's default one, as a record written before
    /// connections were named reads.
    pub connection: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub purpose: Purpose,
    pub project_id: Option<String>,
    /// The shift a shift session is bound to: a project alone does not say which shift.
    pub shift_id: Option<String>,
    pub title: String,
    pub state: State,
    pub created_at: String,
    /// The character that applies, as the person's choices stood when it was last looked at.
    pub character: Applied,
    /// Which of its agent's changes to Nightshift's records the person is asked about first.
    pub ask_before: AskBefore,
    /// The skills the person chose for it, in the order they were chosen.
    pub skills: Vec<SkillRef>,
}

impl Summary {
    /// As the contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id, "host": self.host, "connection": self.connection, "model": self.model,
            "effort": self.effort, "purpose": self.purpose.key(),
            "projectId": self.project_id, "shiftId": self.shift_id, "title": self.title, "state": self.state.key(), "createdAt": self.created_at,
            "character": self.character.to_json(), "askBefore": self.ask_before.key(),
            "skills": chosen_skills::to_json(&self.skills),
        })
    }

    /// The kept record `v`; one written before conversations had a mode of their own takes `asks`.
    fn from_json(v: &Value, asks: AskBefore) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            id: s("id")?,
            host: s("host")?,
            connection: s("connection"),
            model: s("model"),
            effort: s("effort"),
            purpose: Purpose::from_record(&s("purpose")?)?,
            project_id: s("projectId"),
            // A session kept by an earlier app names its shift `runId`.
            shift_id: s("shiftId").or_else(|| s("runId")),
            title: s("title")?,
            state: State::Ended,
            created_at: s("createdAt")?,
            character: Applied::default(),
            ask_before: s("askBefore")
                .and_then(|key| AskBefore::from_key(&key))
                .unwrap_or(asks),
            skills: chosen_skills::from_json(&v["skills"]),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Stored {
    summary: Summary,
    host_session: Option<String>,
    /// The host's turn the next launch forks `host_session` through, set by a rewind on a host that
    /// forks. Until the host has made that fork, the session is still the rewound conversation's.
    fork: Option<String>,
    cwd: String,
    /// The character chosen for this conversation alone.
    character: Option<String>,
}

impl Stored {
    /// The kept record `text`; `asks` is as [`Summary::from_json`] takes it.
    fn read(text: &str, asks: AskBefore) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("it is not JSON: {e}"))?;
        let summary = v
            .get("summary")
            .and_then(|summary| Summary::from_json(summary, asks))
            .ok_or("its summary lacks something this version needs")?;
        let kept = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
        Ok(Self {
            host_session: kept("hostSessionId"),
            fork: kept("forkThrough"),
            cwd: kept("cwd").unwrap_or_default(),
            character: kept("character"),
            summary,
        })
    }

    /// As its record keeps it: where the session stands is its agent's to say, and not kept.
    fn to_json(&self) -> Value {
        let mut summary = self.summary.to_json();
        if let Some(fields) = summary.as_object_mut() {
            fields.remove("state");
        }
        json!({ "summary": summary, "hostSessionId": self.host_session, "forkThrough": self.fork, "cwd": self.cwd, "character": self.character })
    }

    /// The character that applies to the conversation with `book`, and where it was chosen.
    fn character<'b>(&self, book: &'b Book) -> Option<(&'b character::Character, Scope)> {
        book.effective(
            self.character.as_deref().map(|c| (Scope::Session, c)),
            self.summary.project_id.as_deref(),
        )
    }
}

struct Pending {
    reply: Sender<Answer>,
    tool: String,
    input: Value,
    reason: Option<nightshift_domain::chat::AskReason>,
}

struct Live {
    stored: Stored,
    agent: Option<Arc<dyn Agent>>,
    token: String,
    pending: BTreeMap<String, Pending>,
    /// What the next agent is told about the conversation so far, when it cannot resume it.
    handoff: Option<String>,
    /// The message a resuming agent was given, and what a new one would be told with it, until
    /// the host shows that it still has the conversation.
    resending: Option<(Outgoing, Option<String>)>,
    /// Answers the person gave to changes its agent no longer waits for, still to be told to it.
    untold: Vec<String>,
    idle_since: Option<Instant>,
    /// The agent is ending because it sat idle; the conversation stays ready.
    stopping_idle: bool,
    /// Set for a conversation no one is there to answer, a scheduled prompt's: the access its
    /// agent works with, and a question it asks is refused at once instead of waiting.
    unattended: Option<nightshift_domain::scheduled::Access>,
    /// The app that held its turn when this one last looked, as the roll of agents names an app;
    /// none while this one may run it.
    elsewhere: Option<String>,
    /// The person wrote here while another app held its turn, and that has not gone yet.
    wrote_meanwhile: bool,
    /// Where the conversation's events stand.
    thread: Thread,
}

impl Live {
    /// The conversation as it is kept, before any agent works in it.
    fn new(stored: Stored, token: String) -> Self {
        // A reviewer only reads, so whatever it asks for is refused.
        let unattended = (stored.summary.purpose == Purpose::Audit).then_some(Access::Reviewer);
        Self {
            stored,
            token,
            agent: None,
            pending: BTreeMap::new(),
            handoff: None,
            resending: None,
            untold: Vec::new(),
            idle_since: None,
            stopping_idle: false,
            elsewhere: None,
            wrote_meanwhile: false,
            thread: Thread::default(),
            unattended,
        }
    }
}

/// Where a conversation's events stand: every event it publishes is numbered, so a page that
/// lost its connection knows what it missed, and belongs to a turn.
#[derive(Debug, Clone, Default)]
struct Thread {
    /// The number of the last event published.
    seq: i64,
    /// The turn in hand; one starts with each message the person sends.
    turn: i64,
    /// Whether the agent is in the middle of that turn.
    in_turn: bool,
    /// The reply and the thinking of the turn in hand, as far as they have arrived.
    partial: String,
    thinking: String,
    /// Which launch of the agent is the current one. An event or an exit from an earlier launch
    /// is dropped, so nothing late can finish a later turn.
    launch: u64,
    /// What the host last said about the room the conversation takes, each report laid over the
    /// one before, and whether the turn's last word on it is still to be kept.
    context: domain::ContextReport,
    context_unsettled: bool,
    /// The turn in hand was refused until the person does something outside the app: signs the
    /// agent in, or tells it to trust the folder.
    held_back: bool,
}

impl Thread {
    /// Begins the next turn.
    fn begin(&mut self) {
        self.turn += 1;
        self.in_turn = true;
        self.partial.clear();
    }

    /// Moves the thread on by one published event: a person's message begins a turn, deltas
    /// grow the partial reply and thinking, an end or an interruption closes the turn, and a
    /// room report lays over the one before.
    fn advance(&mut self, event: &Event) {
        match event {
            Event::Message {
                assistant: false, ..
            } => self.begin(),
            Event::SignInNeeded | Event::TrustNeeded { .. } => self.held_back = true,
            Event::TextDelta(text) => self.partial.push_str(text),
            Event::ThinkingDelta(text) => self.thinking.push_str(text),
            Event::Message {
                assistant: true, ..
            } => self.partial.clear(),
            Event::TurnEnd { .. } | Event::Interrupted { .. } => {
                self.in_turn = false;
                self.partial.clear();
            }
            Event::Context { report, settled } => {
                self.context = std::mem::take(&mut self.context).with(report);
                self.context_unsettled = !settled;
            }
            _ => {}
        }
        self.seq += 1;
    }
}

/// Every chat session of the app.
pub struct Chat {
    me: Weak<Chat>,
    sessions: Mutex<BTreeMap<String, Live>>,
    sink: Arc<dyn Sink>,
    bridge: Arc<Bridge>,
    spawner: Spawner,
    folder: PathBuf,
    /// The app's own store, opened at its first use.
    store: Lazy,
    /// `http://127.0.0.1:<port>`, where a session's MCP endpoint is.
    origin: String,
    /// Who waits to hear how a conversation's turn ends, by conversation, and from which turn on: a
    /// scheduled prompt.
    watchers: Mutex<BTreeMap<String, (i64, Sender<&'static str>)>>,
    /// Held while a conversation's line is read and written, so two changes never cross.
    lines: Mutex<()>,
    /// What else offers tools to a conversation's agent, run by the server itself.
    tools: Mutex<Vec<Weak<dyn SessionTools>>>,
    /// Where the person's characters and their choices of them are read.
    characters: Mutex<Option<Weak<dyn CharacterSource>>>,
}

/// Where conversations read the person's characters, their choices beyond a conversation, and their
/// skills.
pub trait CharacterSource: Send + Sync {
    /// Every character and the person's and projects' choices, as they stand.
    ///
    /// # Errors
    /// They cannot be read.
    fn book(&self) -> Result<Book, String>;

    /// What an agent is told when it starts to act as `c`, with the skills it is offered.
    ///
    /// # Errors
    /// Its skills cannot be read.
    fn brief(&self, c: &character::Character) -> Result<String, String>;

    /// The skills of `refs` with their instructions, in their order; one that is gone is left out.
    ///
    /// # Errors
    /// The skills cannot be read.
    fn chosen(&self, refs: &[SkillRef]) -> Result<Vec<Chosen>, String>;

    /// That no source offers the first of `refs` that none does; `None` when each is offered.
    ///
    /// # Errors
    /// The skills cannot be read.
    fn not_offered(&self, refs: &[SkillRef]) -> Result<Option<String>, String>;
}

/// Something beside the screen that offers tools to some conversations' agents, such as a
/// planning council to its participants.
pub trait SessionTools: Send + Sync {
    /// The MCP tool descriptors it offers the conversation `session`; none for one it has no
    /// part in.
    fn tools(&self, session: &str) -> Vec<Value>;
    /// Run `name` for `session`; `None` when it is not one of its tools for that conversation.
    fn call(
        &self,
        session: &str,
        name: &str,
        args: &serde_json::Map<String, Value>,
    ) -> Option<Result<Value, String>>;
}

fn token() -> Result<String, ChatError> {
    crate::record::ids::secret(TOKEN_BYTES)
        .map(|b| nightshift_domain::base64::encode_url(&b))
        .map_err(ChatError::Store)
}

fn keys_match(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given
            .bytes()
            .zip(expected.bytes())
            .fold(0_u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// The assistant's folder, within the app's.
const ASSISTANT_FOLDER: &str = "assistant";
/// The folder every reviewer of what agents are told works in, within the app's. It holds none of the
/// texts: they go with the message.
const REVIEWER_FOLDER: &str = "reviewer";

/// The folder a session works in, and its project's name: the project's for a project session,
/// the person's home for the assistant.
fn folder_for(project: Option<&str>) -> Option<(String, Option<String>)> {
    match project {
        None => crate::project::paths::home().map(|h| (h.display().to_string(), None)),
        Some(id) => projects::by_id(id)
            .ok()
            .flatten()
            .filter(|p| p.state != ProjectState::Missing)
            .map(|p| (p.path, Some(p.name))),
    }
}

impl Chat {
    /// The folder `name` of the app's own, made when it is not there. The assistant and a reviewer each
    /// work in one, so no agent asks the person to trust a folder of theirs for it.
    fn own_folder(&self, name: &str) -> Result<String, ChatError> {
        let folder = self.folder.join(name);
        crate::system::fs::create_dir_all(&folder).map_err(|e| {
            ChatError::Store(format!(
                "the app's folder {} could not be made: {e}",
                folder.display()
            ))
        })?;
        Ok(folder.display().to_string())
    }

    /// The app's chats, kept in `app_folder`, their agents started by `spawner`.
    #[must_use]
    pub fn new(
        sink: Arc<dyn Sink>,
        bridge: Arc<Bridge>,
        spawner: Spawner,
        app_folder: PathBuf,
        origin: String,
    ) -> Arc<Self> {
        let chat = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            sessions: Mutex::new(BTreeMap::new()),
            sink,
            bridge,
            spawner,
            store: Lazy::new(app_folder.clone()),
            folder: app_folder,
            origin,
            watchers: Mutex::new(BTreeMap::new()),
            lines: Mutex::new(()),
            tools: Mutex::new(Vec::new()),
            characters: Mutex::new(None),
        });
        let answered: Arc<dyn super::catalog::Conversations> = chat.clone();
        chat.bridge.answers_to(Arc::downgrade(&answered));
        let idle = Arc::downgrade(&chat);
        std::thread::spawn(move || loop {
            crate::system::clock::sleep(IDLE_LOOK);
            let Some(chat) = idle.upgrade() else { return };
            chat.stop_idle();
            chat.look_at_left_open();
        });
        chat
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Live>> {
        self.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Do `work` with the app's store, opening it the first time.
    fn with_store<T>(
        &self,
        work: impl FnOnce(&AppStore) -> Result<T, String>,
    ) -> Result<T, ChatError> {
        self.store.with(work).map_err(ChatError::Store)
    }

    fn save(&self, stored: &Stored) -> Result<(), ChatError> {
        let text = serde_json::to_string_pretty(&stored.to_json())
            .map_err(|e| ChatError::Store(e.to_string()))?;
        self.with_store(|store| store.put_session(&stored.summary.id, &text))
    }

    fn append(&self, id: &str, markdown: &str) -> Result<(), ChatError> {
        self.with_store(|store| store.append_transcript(id, markdown))
    }

    fn read_transcript(&self, id: &str) -> Result<String, ChatError> {
        self.with_store(|store| store.transcript(id))
    }

    /// Name each session's project by the id it goes by now: a session begun in another folder of a
    /// project is one of that project. Which character applies is looked at again with it.
    ///
    /// # Errors
    /// The characters cannot be read.
    pub fn follow_projects(&self) -> Result<(), ChatError> {
        let ids = projects::Ids::read();
        for l in self.lock().values_mut() {
            let named = l.stored.summary.project_id.as_deref();
            if let Some(now) = named.and_then(|id| ids.replaced(id)) {
                l.stored.summary.project_id = Some(now);
            }
        }
        self.refresh_characters()
    }

    /// Load the sessions kept from earlier runs of the app; none has a running agent yet. One this
    /// version cannot read, such as a newer one's, is left out and does not keep the app from opening.
    ///
    /// # Errors
    /// The store or the person's settings cannot be read.
    pub fn load(&self) -> Result<(), ChatError> {
        let records = self.with_store(|store| store.sessions())?;
        let asks = super::settings::ask_before(&self.person_settings()?);
        let mut sessions = self.lock();
        for (id, text) in records {
            let stored = match Stored::read(&text, asks) {
                Ok(stored) => stored,
                Err(why) => {
                    eprintln!("ns ui: the conversation {id} is left out, and its record stays as it is: {why}");
                    continue;
                }
            };
            sessions.insert(stored.summary.id.clone(), Live::new(stored, token()?));
        }
        let ids: Vec<String> = sessions.keys().cloned().collect();
        drop(sessions);
        // Each conversation carries on from the last event it kept.
        for id in ids {
            let (seq, turn) = self.with_store(|store| store.last_event(&id))?;
            if let Some(l) = self.lock().get_mut(&id) {
                l.thread.seq = seq;
                l.thread.turn = turn;
            }
        }
        self.follow_projects()?;
        // A message that was going out when the app last stopped is settled before anything else.
        self.settle_lines()?;
        self.look_at_left_open();
        Ok(())
    }

    /// The agents a chat can run on.
    #[must_use]
    pub fn hosts() -> Vec<&'static str> {
        crate::host::hosts::names()
            .into_iter()
            .filter(|host| crate::host_registry::chat(host).is_some())
            .collect()
    }

    /// Why a conversation cannot run on `seat`, in words a person reads: an agent that holds no
    /// conversation, a connection the agent does not have, or an effort it cannot apply.
    ///
    /// # Errors
    /// The reason.
    pub fn check_seat(seat: &Seat) -> Result<(), String> {
        if let Some(why) = crate::host_registry::chat_unavailable(&seat.host) {
            return Err(why);
        }
        crate::host_registry::chat_choice(
            &seat.host,
            seat.model.as_deref(),
            seat.effort.as_deref(),
        )?;
        if seat.connection.is_some() {
            super::agents::environment_for(&seat.host, seat.connection.as_deref())?;
        }
        Ok(())
    }

    /// Mark the conversation as one no one is there to answer, its agent working with `access`:
    /// its next launch takes that access, and a question it asks is refused at once.
    ///
    /// # Errors
    /// No such session.
    pub fn work_unattended(
        &self,
        id: &str,
        access: nightshift_domain::scheduled::Access,
    ) -> Result<(), ChatError> {
        let mut s = self.lock();
        let l = s
            .get_mut(id)
            .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
        l.unattended = Some(access);
        Ok(())
    }

    /// Whether `token` is the session's own.
    #[must_use]
    pub fn token_matches(&self, id: &str, token: &str) -> bool {
        self.lock()
            .get(id)
            .is_some_and(|l| keys_match(token, &l.token))
    }

    /// Move the conversation to another host, connection, model or effort. The running agent
    /// stops; another host is handed the transcript instead of resuming, and the transcript notes
    /// the move. A move to another host starts on that host's default connection, its own default
    /// model and no effort unless the change names them.
    ///
    /// # Errors
    /// No such session, a seat the conversation cannot run on, or a record that cannot be written.
    pub fn change(&self, id: &str, to: Change) -> Result<Summary, ChatError> {
        let current = self.session(id)?;
        let host = to.host.unwrap_or_else(|| current.host.clone());
        let moved = host != current.host;
        let kept = |named: Part, now: &Option<String>| match named {
            Part::Set(value) => Some(value),
            Part::HostDefault => None,
            Part::Keep if moved => None,
            Part::Keep => now.clone(),
        };
        let seat = Seat {
            host,
            connection: kept(to.connection, &current.connection),
            model: kept(to.model, &current.model),
            effort: kept(to.effort, &current.effort),
        };
        let same = !moved
            && seat.connection == current.connection
            && seat.model == current.model
            && seat.effort == current.effort;
        if same {
            return Ok(current);
        }
        Self::check_seat(&seat).map_err(ChatError::Invalid)?;
        self.stop_session(id)?;
        if moved {
            self.append(
                id,
                &domain::host_change_line(
                    &current.host,
                    &seat.host,
                    &crate::system::clock::utc_millis(),
                ),
            )?;
        }
        let another_provider = moved || seat.connection != current.connection;
        let stored = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            if another_provider {
                // The host's own conversation belongs to the connection it was held on.
                l.stored.host_session = None;
                l.stored.fork = None;
            }
            l.stored.summary.host = seat.host;
            l.stored.summary.connection = seat.connection;
            l.stored.summary.model = seat.model;
            l.stored.summary.effort = seat.effort;
            l.stored.summary.state = State::Idle;
            l.stored.clone()
        };
        self.save(&stored)?;
        self.publish(
            &stored.summary,
            &Event::State(State::Idle),
            None,
            &crate::system::clock::utc_millis(),
        );
        // The thread says what moved, each part on its own line.
        let was = |v: &Option<String>| v.clone().unwrap_or_default();
        let parts = [
            ("host", current.host.clone(), stored.summary.host.clone()),
            (
                "connection",
                was(&current.connection),
                was(&stored.summary.connection),
            ),
            ("model", was(&current.model), was(&stored.summary.model)),
            ("effort", was(&current.effort), was(&stored.summary.effort)),
        ];
        for (what, from, to) in parts {
            if from != to {
                self.record(id, &Event::Switch { what, from, to });
            }
        }
        Ok(stored.summary)
    }

    /// The person's app settings as they stand, each missing one at its default.
    ///
    /// # Errors
    /// The settings cannot be read, or are not JSON.
    pub(crate) fn person_settings(&self) -> Result<Value, ChatError> {
        let stored =
            self.with_store(|store| store.preference(crate::system::app_store::SETTINGS))?;
        let parsed = stored
            .map(|text| {
                serde_json::from_str::<Value>(&text)
                    .map_err(|e| ChatError::Store(format!("the app's settings are not JSON: {e}")))
            })
            .transpose()?;
        Ok(super::settings::from_stored(parsed.as_ref()).0)
    }

    /// The door a session's MCP endpoint reaches the screen through.
    #[must_use]
    pub fn door(self: &Arc<Self>, id: &str) -> SessionDoor {
        SessionDoor {
            chat: Arc::clone(self),
            id: id.to_owned(),
        }
    }

    /// Offer `offered`'s tools to the conversations it names, for as long as it lives.
    pub fn offer_tools(&self, offered: Weak<dyn SessionTools>) {
        self.tools
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(offered);
    }

    fn offered(&self) -> Vec<Arc<dyn SessionTools>> {
        self.tools
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// The bridge to the screen's catalog.
    #[must_use]
    pub fn bridge(&self) -> &Arc<Bridge> {
        &self.bridge
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::{json, Value};

    use nightshift_domain::agent_identity::Seat;
    use nightshift_domain::delegation::AskBefore;

    use super::{Chat, Event, Purpose, Summary};
    use crate::app::catalog::{Bridge, Sink};
    use crate::app::connectors::Spawner;
    use crate::host::cli;

    struct Quiet;

    impl Sink for Quiet {
        fn publish(&self, _: &Value) {}
        fn listeners(&self) -> usize {
            0
        }
    }

    #[test]
    fn a_session_kept_by_an_earlier_app_is_still_bound_to_its_shift() {
        let kept = json!({
            "id": "s1", "host": "claude", "purpose": "run", "projectId": "p1", "runId": "night",
            "title": "Night", "createdAt": "2026-12-01T20:00:00Z",
        });
        let read = Summary::from_json(&kept, AskBefore::Writes).expect("it reads");
        assert_eq!(read.purpose, Purpose::Shift);
        assert_eq!(read.shift_id.as_deref(), Some("night"));
        let written =
            Summary::from_json(&read.to_json(), AskBefore::Writes).expect("it reads again");
        assert_eq!(written.shift_id, read.shift_id);
    }

    #[test]
    fn a_cursor_exit_for_an_untrusted_folder_is_kept_in_the_transcript() {
        let folder =
            std::env::temp_dir().join(format!("ns-chat-trust-{}", crate::record::ids::random_id()));
        std::fs::create_dir_all(&folder).expect("the app folder");
        let sink: Arc<dyn Sink> = Arc::new(Quiet);
        let bridge = Arc::new(Bridge::new(Arc::clone(&sink)));
        let spawner: Spawner = Arc::new(|_, _, _, _| Err("this test starts no agent".into()));
        let chat = Chat::new(
            sink,
            bridge,
            spawner,
            folder.clone(),
            "http://127.0.0.1:1".into(),
        );
        let session = chat
            .start(
                &Seat::legacy("cursor", None, None),
                Purpose::Assistant,
                None,
            )
            .expect("the session starts");
        chat.record(
            &session.id,
            &Event::Message {
                assistant: false,
                text: "hello".into(),
            },
        );
        let (launched, cwd) = {
            let live = chat.lock();
            let live = live.get(&session.id).expect("the session is live");
            (live.thread.launch, live.stored.cwd.clone())
        };
        chat.exited(&session.id, launched, Some(1), "Workspace Trust Required");
        let transcript = chat.transcript(&session.id).expect("the transcript");
        assert!(
            transcript.contains("needs the folder trusted"),
            "{transcript}"
        );
        assert!(
            transcript.contains(&format!("cd \"{cwd}\"; {}", cli::typed("cursor"))),
            "{transcript}"
        );
        assert!(!transcript.contains("the turn failed"), "{transcript}");
        // The open store keeps its file on Windows.
        drop(chat);
        std::fs::remove_dir_all(&folder).expect("the app folder is removed");
    }
}
