//! Chat sessions on any connected agent. Each session keeps its record and Markdown transcript in
//! the person's app folder, streams its events to the screen, asks the person about every
//! permission and question its agent raises, and resumes the host's own conversation after the
//! app restarts. An agent left idle gives its process back; the next message resumes it.

use nightshift_infra::app_store::{AppStore, Lazy};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::attachment::Outgoing;
use nightshift_domain::character::{self, Acting, Applied, Book, Scope};
use nightshift_domain::chat::{self as domain, Answer, Event, Purpose, State, QUESTION_TOOL};

use super::catalog::{session_tools, Bridge, Caller, Sink, Tool};
use super::connectors::{self, Agent, Hooks, Launch, Spawner};
use super::contract::{number, text, value, values};
use super::mcp::Door;
use super::projects::{self, State as ProjectState};

pub mod attachments;
pub mod line;

/// How much of the first message becomes the conversation's title.
const TITLE_CHARS: usize = 60;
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
    /// The run a run session is bound to: a project alone does not say which run.
    pub run_id: Option<String>,
    pub title: String,
    pub state: State,
    pub created_at: String,
    /// The character that applies, as the person's choices stood when it was last looked at.
    pub character: Applied,
}

impl Summary {
    /// As the contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id, "host": self.host, "connection": self.connection, "model": self.model,
            "effort": self.effort, "purpose": self.purpose.key(),
            "projectId": self.project_id, "runId": self.run_id, "title": self.title, "state": self.state.key(), "createdAt": self.created_at,
            "character": self.character.to_json(),
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            id: s("id")?,
            host: s("host")?,
            connection: s("connection"),
            model: s("model"),
            effort: s("effort"),
            purpose: Purpose::from_key(&s("purpose")?)?,
            project_id: s("projectId"),
            run_id: s("runId"),
            title: s("title")?,
            state: State::Ended,
            created_at: s("createdAt")?,
            character: Applied::default(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Stored {
    summary: Summary,
    host_session: Option<String>,
    cwd: String,
    /// The character chosen for this conversation alone.
    character: Option<String>,
}

impl Stored {
    fn to_json(&self) -> Value {
        json!({ "summary": self.summary.to_json(), "hostSessionId": self.host_session, "cwd": self.cwd, "character": self.character })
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
}

struct Live {
    stored: Stored,
    agent: Option<Arc<dyn Agent>>,
    token: String,
    pending: BTreeMap<String, Pending>,
    /// What the next agent is told about the conversation so far, when it cannot resume it.
    handoff: Option<String>,
    /// The host's turn the next launch forks the host's conversation through, once: set by a
    /// rewind on a host that forks.
    fork: Option<String>,
    idle_since: Option<Instant>,
    /// The agent is ending because it sat idle; the conversation stays ready.
    stopping_idle: bool,
    /// Where the conversation's events stand.
    thread: Thread,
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
}

impl Thread {
    /// Moves the thread on by one published event: a person's message begins a turn, deltas
    /// grow the partial reply and thinking, an end or an interruption closes the turn, and a
    /// room report lays over the one before.
    fn advance(&mut self, event: &Event) {
        match event {
            Event::Message {
                assistant: false, ..
            } => {
                self.turn += 1;
                self.in_turn = true;
                self.partial.clear();
            }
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
    /// Who waits to hear how a session's turn ends, by session: a scheduled prompt run.
    watchers: Mutex<BTreeMap<String, Sender<&'static str>>>,
    /// Held while a conversation's line is read and written, so two changes never cross.
    lines: Mutex<()>,
    /// What else offers tools to a conversation's agent, run by the server itself.
    tools: Mutex<Vec<Weak<dyn SessionTools>>>,
    /// Where the person's characters and their choices of them are read.
    characters: Mutex<Option<Weak<dyn CharacterSource>>>,
}

/// Where conversations read the person's characters and their choices beyond a conversation.
pub trait CharacterSource: Send + Sync {
    /// Every character and the person's and projects' choices, as they stand.
    ///
    /// # Errors
    /// They cannot be read.
    fn book(&self) -> Result<Book, String>;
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

fn now() -> String {
    nightshift_infra::clock::utc_millis()
}

fn token() -> Result<String, ChatError> {
    nightshift_infra::ids::secret(TOKEN_BYTES)
        .map(|b| nightshift_domain::base64::encode_url(&b))
        .map_err(ChatError::Store)
}

fn starting_title(purpose: Purpose, project: Option<&str>) -> String {
    project.map_or_else(
        || purpose.key().to_owned(),
        |p| format!("{} · {p}", purpose.key()),
    )
}

fn title_from(text: &str, project: Option<&str>) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = if line.chars().count() > TITLE_CHARS {
        format!(
            "{}…",
            line.chars().take(TITLE_CHARS - 1).collect::<String>()
        )
    } else {
        line
    };
    project.map_or_else(|| short.clone(), |p| format!("{p}: {short}"))
}

fn keys_match(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given
            .bytes()
            .zip(expected.bytes())
            .fold(0_u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// The folder a session works in, and its project's name: the project's for a project session,
/// the person's home for the assistant.
fn folder_for(project: Option<&str>) -> Option<(String, Option<String>)> {
    match project {
        None => nightshift_infra::paths::home().map(|h| (h.display().to_string(), None)),
        Some(id) => projects::by_id(id)
            .ok()
            .flatten()
            .filter(|p| p.state != ProjectState::Missing)
            .map(|p| (p.path, Some(p.name))),
    }
}

impl Chat {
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
        let idle = Arc::downgrade(&chat);
        std::thread::spawn(move || loop {
            std::thread::sleep(IDLE_LOOK);
            let Some(chat) = idle.upgrade() else { return };
            chat.stop_idle();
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

    /// Load the sessions kept from earlier runs of the app; none has a running agent yet.
    ///
    /// # Errors
    /// A session record cannot be read.
    pub fn load(&self) -> Result<(), ChatError> {
        let records = self.with_store(AppStore::sessions)?;
        let mut sessions = self.lock();
        for (id, text) in records {
            let v: Value = serde_json::from_str(&text)
                .map_err(|e| ChatError::Store(format!("the chat session {id} is not JSON: {e}")))?;
            let summary = v
                .get("summary")
                .and_then(Summary::from_json)
                .ok_or_else(|| {
                    ChatError::Store(format!("the chat session {id} lacks its summary"))
                })?;
            let stored = Stored {
                host_session: v
                    .get("hostSessionId")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                cwd: v
                    .get("cwd")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                character: v
                    .get("character")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                summary,
            };
            sessions.insert(
                stored.summary.id.clone(),
                Live {
                    stored,
                    agent: None,
                    token: token()?,
                    pending: BTreeMap::new(),
                    handoff: None,
                    fork: None,
                    idle_since: None,
                    stopping_idle: false,
                    thread: Thread::default(),
                },
            );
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
        self.refresh_characters()?;
        // A message that was going out when the app last stopped is settled before anything else.
        self.settle_lines()?;
        Ok(())
    }

    /// Read the person's characters from `source` from now on, for as long as it lives.
    pub fn resolve_characters(&self, source: Weak<dyn CharacterSource>) {
        *self
            .characters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(source);
    }

    /// The person's characters and choices; none before a source is given.
    ///
    /// # Errors
    /// The source has closed, or cannot read them.
    pub fn book(&self) -> Result<Book, ChatError> {
        let source = self
            .characters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(source) = source else {
            return Ok(Book::default());
        };
        source
            .upgrade()
            .ok_or_else(|| ChatError::Store("the characters are closing".to_owned()))?
            .book()
            .map_err(ChatError::Store)
    }

    /// Look again at which character applies to each conversation, after a choice or a
    /// character changed. Nothing is recorded in a conversation until its next message.
    ///
    /// # Errors
    /// The characters cannot be read.
    pub fn refresh_characters(&self) -> Result<(), ChatError> {
        let book = self.book()?;
        for l in self.lock().values_mut() {
            l.stored.summary.character = Applied::of(l.stored.character(&book));
        }
        Ok(())
    }

    /// Choose `character` for this conversation alone; `None` follows the project's or the
    /// person's choice again. The character is not told to the agent until the next message.
    ///
    /// # Errors
    /// No such session, a character that is gone or retired, or a record that cannot be kept.
    pub fn choose_character(
        &self,
        id: &str,
        character: Option<String>,
    ) -> Result<Summary, ChatError> {
        let book = self.book()?;
        if let Some(c) = &character {
            book.usable(c).map_err(ChatError::Invalid)?;
        }
        let stored = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            l.stored.character = character;
            l.stored.summary.character = Applied::of(l.stored.character(&book));
            l.stored.clone()
        };
        self.save(&stored)?;
        Ok(stored.summary)
    }

    /// Settle who acts in the conversation from the message about to go: when it is not the
    /// character the conversation last recorded, under the same name, the change is recorded
    /// with the host and model it happens on. Answers what the agent is told before the
    /// message: the character's brief when it changed, or when `afresh` the agent starts the
    /// conversation without its own memory of it; the release from the last character when it
    /// changed to none; nothing otherwise. The seat and the agent's rights are not touched.
    pub(super) fn act(&self, id: &str, afresh: bool) -> Result<Option<String>, ChatError> {
        let book = self.book()?;
        let (found, host, model) = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            let found = l.stored.character(&book);
            l.stored.summary.character = Applied::of(found);
            (
                found.map(|(c, _)| c.clone()),
                l.stored.summary.host.clone(),
                l.stored.summary.model.clone(),
            )
        };
        let now = Acting {
            character: found.as_ref().map(|c| c.id.clone()),
            name: found.as_ref().map(|c| c.name.clone()),
            host,
            model,
        };
        let last = self
            .with_store(|store| store.last_event_of(id, character::EVENT_KIND))?
            .map(|json| {
                serde_json::from_str::<Value>(&json)
                    .ok()
                    .and_then(|v| Acting::from_json(&v))
                    .ok_or_else(|| {
                        ChatError::Store(format!(
                            "a character event of the conversation {id} cannot be read: {json}"
                        ))
                    })
            })
            .transpose()?;
        // A conversation that never recorded one has acted as no character.
        let changed = last
            .as_ref()
            .map_or(now.character.is_some(), |was| !was.same_character(&now));
        if changed {
            self.record(id, &Event::Character(now));
            return Ok(Some(found.as_ref().map_or_else(
                || character::NO_CHARACTER.to_owned(),
                character::brief,
            )));
        }
        Ok(found.filter(|_| afresh).as_ref().map(character::brief))
    }

    /// `outgoing` as the agent is handed it: `brief` first, when there is one.
    pub(super) fn briefed(outgoing: &Outgoing, brief: Option<&str>) -> Outgoing {
        let mut handed = outgoing.clone();
        if let Some(b) = brief {
            handed.text = if outgoing.text.trim().is_empty() {
                b.to_owned()
            } else {
                format!("{b}\n\n{}", outgoing.text)
            };
        }
        handed
    }

    /// The agents a chat can run on.
    #[must_use]
    pub fn hosts() -> Vec<&'static str> {
        nightshift_infra::hosts::names()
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

    /// Every session, newest first.
    #[must_use]
    pub fn list(&self) -> Vec<Summary> {
        let mut all: Vec<Summary> = self
            .lock()
            .values()
            .map(|l| l.stored.summary.clone())
            .collect();
        all.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        all
    }

    /// Start a session; its agent starts with the first message.
    ///
    /// # Errors
    /// The host or purpose is not one, a project session names no listed project, or the record
    /// cannot be written.
    pub fn start(
        &self,
        seat: &Seat,
        purpose: Purpose,
        project: Option<String>,
    ) -> Result<Summary, ChatError> {
        self.start_on(seat, purpose, project, None)
    }

    /// The run a run session is for: the one named, when the project has it, else the project's
    /// only run that is still going. Several going and none named is refused, since a project
    /// alone does not say which run is meant.
    fn run_for(folder: &str, named: Option<String>) -> Result<String, ChatError> {
        let runs = super::runs::all(std::path::Path::new(folder)).map_err(|e| {
            ChatError::Invalid(format!("the project's runs could not be read: {e:?}"))
        })?;
        if let Some(id) = named {
            return runs
                .iter()
                .any(|r| r.id == id)
                .then_some(id.clone())
                .ok_or_else(|| ChatError::Invalid(format!("the project has no run {id}")));
        }
        let going: Vec<&str> = runs
            .iter()
            .filter(|r| {
                r.role == super::runs::Role::Shift
                    && r.archive.is_none()
                    && r.state != nightshift_domain::run_records::RunState::Ended
            })
            .map(|r| r.id.as_str())
            .collect();
        match going.as_slice() {
            [only] => Ok((*only).to_owned()),
            [] => Err(ChatError::Invalid(
                "a run session needs a run, and the project has none going: name it with runId"
                    .into(),
            )),
            several => Err(ChatError::Invalid(format!(
                "a run session needs its run named with runId: the project has {} going ({})",
                several.len(),
                several.join(", ")
            ))),
        }
    }

    /// [`Chat::start`], for a session bound to one run of its project.
    ///
    /// # Errors
    /// As [`Chat::start`], and a run session whose run cannot be told.
    pub fn start_on(
        &self,
        seat: &Seat,
        purpose: Purpose,
        project: Option<String>,
        run: Option<String>,
    ) -> Result<Summary, ChatError> {
        Self::check_seat(seat).map_err(ChatError::Invalid)?;
        let project = if purpose == Purpose::Assistant {
            None
        } else {
            project
        };
        if purpose != Purpose::Assistant && project.is_none() {
            return Err(ChatError::Invalid(format!(
                "a {} session needs a project",
                purpose.key()
            )));
        }
        let (cwd, name) = folder_for(project.as_deref()).ok_or_else(|| {
            ChatError::Invalid(format!(
                "no project {} in the person's project list",
                project.clone().unwrap_or_default()
            ))
        })?;
        let run_id = if purpose == Purpose::Run {
            Some(Self::run_for(&cwd, run)?)
        } else {
            None
        };
        let summary = Summary {
            run_id,
            id: nightshift_infra::ids::uuid().map_err(ChatError::Store)?,
            host: seat.host.clone(),
            connection: seat.connection.clone(),
            model: seat.model.clone(),
            effort: seat.effort.clone(),
            purpose,
            project_id: project,
            title: starting_title(purpose, name.as_deref()),
            state: State::Idle,
            created_at: now(),
            character: Applied::default(),
        };
        let mut stored = Stored {
            summary,
            host_session: None,
            cwd,
            character: None,
        };
        stored.summary.character = Applied::of(stored.character(&self.book()?));
        let summary = stored.summary.clone();
        self.save(&stored)?;
        self.append(
            &summary.id,
            &domain::transcript_header(
                &summary.title,
                &summary.host,
                summary.model.as_deref(),
                purpose.key(),
                summary.project_id.as_deref(),
                &summary.created_at,
            ),
        )?;
        self.lock().insert(
            summary.id.clone(),
            Live {
                stored,
                agent: None,
                token: token()?,
                pending: BTreeMap::new(),
                handoff: None,
                fork: None,
                idle_since: None,
                stopping_idle: false,
                thread: Thread::default(),
            },
        );
        Ok(summary)
    }

    /// Send the person's message, starting or resuming the session's agent when it is not running.
    ///
    /// # Errors
    /// No such session, an empty message, or the agent cannot start.
    pub fn send(&self, id: &str, text: &str) -> Result<(), ChatError> {
        self.send_with(id, text, &[])
    }

    /// [`Chat::send`], with the attachments the message carries. Each is checked and weighed
    /// against the agent first: a message with one that cannot go is refused whole, before
    /// anything of it reaches the conversation.
    ///
    /// # Errors
    /// As [`Chat::send`]; and an attachment that is gone or that the agent cannot take.
    pub fn send_with(&self, id: &str, text: &str, attachments: &[String]) -> Result<(), ChatError> {
        Self::has_content(text, attachments)?;
        let outgoing = self.outgoing(id, text, attachments)?;
        let (needs_handoff, project, bound) = {
            let s = self.lock();
            let live = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (
                live.agent.is_none() && live.stored.host_session.is_none(),
                live.stored.summary.project_id.clone(),
                live.stored
                    .summary
                    .run_id
                    .clone()
                    .map(|run| (live.stored.cwd.clone(), run)),
            )
        };
        let handoff = match (needs_handoff, bound) {
            (false, _) => None,
            // A session bound to a run starts over from that run's records. What was said in
            // the conversation stays on the person's screen and goes to no other agent.
            (true, Some((folder, run))) => Self::run_handoff(&folder, &run),
            (true, None) => domain::handoff(
                &self.read_transcript(id)?,
                super::settings::handoff_chars(&self.person_settings()?),
            ),
        };
        let name = folder_for(project.as_deref()).and_then(|(_, n)| n);
        let retitled = {
            let mut s = self.lock();
            let live = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            if needs_handoff {
                live.handoff = handoff;
            }
            if live.stored.summary.title
                == starting_title(live.stored.summary.purpose, name.as_deref())
            {
                live.stored.summary.title = title_from(text, name.as_deref());
                Some(live.stored.clone())
            } else {
                None
            }
        };
        if let Some(stored) = retitled {
            self.save(&stored)?;
        }
        let brief = self.act(id, needs_handoff)?;
        self.record_message(id, &outgoing);
        // The lock is let go before a launch, which takes it again.
        let running = self.lock().get(id).and_then(|l| l.agent.clone());
        let agent = match running {
            Some(a) => a,
            None => self.launch(id)?,
        };
        self.set_state(id, State::Working);
        agent.send(&Self::briefed(&outgoing, brief.as_deref()));
        Ok(())
    }

    /// The person's message enters the conversation: its words, then what it carries.
    fn record_message(&self, id: &str, outgoing: &Outgoing) {
        self.record(
            id,
            &Event::Message {
                assistant: false,
                text: outgoing.text.clone(),
            },
        );
        if !outgoing.attachments.is_empty() {
            let mut kept = outgoing.attachments.clone();
            // The conversation keeps how each piece went, never the image itself.
            for g in &mut kept {
                g.data = None;
            }
            self.record(id, &Event::Attached(kept));
        }
    }

    /// Carry the conversation on from one of the person's earlier messages, with `text` in its
    /// place, as a conversation of its own; the one rewound stays as it is. Only what was said
    /// is carried: nothing on disk is put back, no tool call runs again, and the agent of the
    /// conversation rewound is left alone. Where the host forks, its own conversation is forked
    /// through the turn before that message; otherwise the new one is told what had been said
    /// up to it. Answers the new session and which of the two it was.
    ///
    /// # Errors
    /// No such session or message, a session bound to a run, or a record that cannot be kept.
    pub fn rewind(
        &self,
        id: &str,
        seq: i64,
        text: &str,
    ) -> Result<(Summary, &'static str), ChatError> {
        if text.trim().is_empty() {
            return Err(ChatError::Invalid("a message needs some text".into()));
        }
        let (from, host_session) = {
            let s = self.lock();
            let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (l.stored.summary.clone(), l.stored.host_session.clone())
        };
        if from.purpose == Purpose::Run {
            // A second conversation on a run would be a second agent on the same shift.
            return Err(ChatError::Invalid(
                "a conversation with a run's agent is not rewound: the run has one agent, and its work is not undone by a conversation".into(),
            ));
        }
        let events = self.with_store(|store| store.events(id, 0))?;
        let parsed = |kept: &nightshift_infra::app_store::KeptEvent| {
            serde_json::from_str::<Value>(&kept.json).unwrap_or(Value::Null)
        };
        let is_person = |v: &Value| v["kind"] == "message" && v["role"] == "user";
        if !events.iter().any(|k| k.seq == seq && is_person(&parsed(k))) {
            return Err(ChatError::Invalid(format!(
                "message {seq} is not one of the person's messages in this conversation"
            )));
        }
        let earlier: Vec<_> = events.into_iter().filter(|k| k.seq < seq).collect();
        let before: Vec<Value> = earlier.iter().map(parsed).collect();
        let said_before = before.iter().filter(|v| is_person(v)).count();
        // The host's own fork is used only when the whole conversation so far ran on this host.
        let moved = before.iter().any(|v| {
            v["kind"] == "switch" && matches!(v["what"].as_str(), Some("host" | "connection"))
        });
        let through = before
            .iter()
            .rev()
            .find(|v| v["kind"] == "host-turn")
            .and_then(|v| v["id"].as_str())
            .map(str::to_owned);
        let fork = match (host_session, through) {
            (Some(session), Some(turn))
                if !moved && crate::host_registry::chat_forks(&from.host) =>
            {
                Some((session, turn))
            }
            _ => None,
        };
        let how = if fork.is_some() { "fork" } else { "history" };
        let seat = Seat {
            host: from.host.clone(),
            connection: from.connection.clone(),
            model: from.model.clone(),
            effort: from.effort.clone(),
        };
        let new = self.start_on(&seat, from.purpose, from.project_id.clone(), None)?;
        // The new conversation shows, and is told, what came before the message.
        let carried = domain::transcript_before(&self.read_transcript(id)?, said_before);
        self.with_store(|store| {
            earlier
                .iter()
                .try_for_each(|kept| store.append_event(&new.id, kept))?;
            if carried.is_empty() {
                Ok(())
            } else {
                store.append_transcript(&new.id, &carried)
            }
        })?;
        let stored = {
            let mut s = self.lock();
            let l = s
                .get_mut(&new.id)
                .ok_or_else(|| ChatError::Unknown(new.id.clone()))?;
            l.thread.seq = earlier.last().map_or(0, |k| k.seq);
            l.thread.turn = earlier.last().map_or(0, |k| k.turn);
            if let Some((session, turn)) = fork {
                l.stored.host_session = Some(session);
                l.fork = Some(turn);
            }
            l.stored.clone()
        };
        self.save(&stored)?;
        self.record(
            &new.id,
            &Event::Rewound {
                from: id.to_owned(),
                how,
            },
        );
        // The new conversation exists whether or not its agent starts; a failure to start is in
        // its thread, where the person sees it.
        if let Err(e) = self.send(&new.id, text) {
            eprintln!(
                "ns ui: the conversation {} rewound from {id} did not start: {e:?}",
                new.id
            );
        }
        Ok((self.session(&new.id)?, how))
    }

    /// What an agent taking over a run session is told: the short handoff made from the run's
    /// own files. `None` when the run can no longer be found, and the agent then starts with the
    /// session's instructions alone.
    fn run_handoff(folder: &str, run_id: &str) -> Option<String> {
        let project = std::path::Path::new(folder);
        let name = super::runs::action_name(project, run_id).ok()?;
        let site = nightshift_infra::site::Site::open(project, Some(name)).ok()?;
        Some(nightshift_infra::handoff::brief(&site))
    }

    fn launch(&self, id: &str) -> Result<Arc<dyn Agent>, ChatError> {
        let (summary, cwd, resume, token, handoff, fork) = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (
                l.stored.summary.clone(),
                l.stored.cwd.clone(),
                l.stored.host_session.clone(),
                l.token.clone(),
                l.handoff.clone(),
                // A fork is made once: the launches after it resume the fork itself.
                l.fork.take(),
            )
        };
        let name = folder_for(summary.project_id.as_deref()).and_then(|(_, n)| n);
        let server = text("MCP_SERVER_NAME");
        let instructions = [
            Some(domain::instructions(
                summary.purpose,
                name.as_deref(),
                server,
            )),
            handoff,
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n\n");
        let fail = |e: String| {
            self.record(id, &Event::Error(e.clone()));
            self.set_state(id, State::Ended);
            ChatError::Invalid(e)
        };
        let (model, effort) = crate::host_registry::chat_choice(
            &summary.host,
            summary.model.as_deref(),
            summary.effort.as_deref(),
        )
        .map_err(fail)?;
        let env = super::agents::environment_for(&summary.host, summary.connection.as_deref())
            .map_err(fail)?;
        // The agent reads what the person attaches from the conversation's own folder.
        let attachments = self.attachments_folder(id);
        std::fs::create_dir_all(&attachments).map_err(|e| {
            fail(format!(
                "the conversation's attachments folder {} could not be made: {e}",
                attachments.display()
            ))
        })?;
        let launch = Launch {
            command: nightshift_infra::hosts::field(&summary.host, "BIN").unwrap_or_default(),
            cwd: PathBuf::from(&cwd),
            model,
            effort,
            resume,
            fork,
            mcp_url: format!(
                "{}{}",
                self.origin,
                value("CHAT_PATHS", "mcp")
                    .replace("{}", &nightshift_domain::url_text::percent_encoded(id))
            ),
            token,
            server: server.to_owned(),
            permission_tool: text("PERMISSION_TOOL").to_owned(),
            catalog_tools: values("CATALOG_TOOLS")
                .into_iter()
                .map(str::to_owned)
                .collect(),
            wait_ms: number("PERSON_WAIT_MS"),
            instructions,
            env,
            read_dirs: vec![attachments],
        };
        // This launch becomes the current one before its agent can say anything.
        let launched = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            l.thread.launch += 1;
            l.thread.launch
        };
        let hooks = self.hooks(id, launched);
        let agent =
            connectors::launch(&summary.host, &self.spawner, launch, &hooks).map_err(fail)?;
        if let Some(l) = self.lock().get_mut(id) {
            l.agent = Some(Arc::clone(&agent));
        }
        Ok(agent)
    }

    fn hooks(&self, id: &str, launched: u64) -> Arc<Hooks> {
        let me = || self.me.clone();
        let (on_event, on_host, on_exit, on_ask) = (me(), me(), me(), me());
        let (ia, ib, ic, id_) = (id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned());
        Arc::new(Hooks {
            event: Box::new(move |e| {
                if let Some(chat) = on_event.upgrade() {
                    chat.record_from(&ia, Some(launched), &e);
                }
            }),
            host_session: Box::new(move |host| {
                let Some(chat) = on_host.upgrade() else {
                    return;
                };
                let stored = {
                    let mut s = chat.lock();
                    let Some(l) = s.get_mut(&ib) else { return };
                    if l.stored.host_session.as_deref() == Some(host.as_str()) {
                        return;
                    }
                    l.stored.host_session = Some(host);
                    l.stored.clone()
                };
                if let Err(e) = chat.save(&stored) {
                    eprintln!("ns ui: saving the chat session {ib} failed: {e:?}");
                }
            }),
            exit: Box::new(move |code, detail| {
                if let Some(chat) = on_exit.upgrade() {
                    chat.exited(&ic, launched, code, &detail);
                }
            }),
            ask: Box::new(move |tool, input| {
                on_ask.upgrade().map_or_else(
                    || Answer::Deny("The app is closing.".into()),
                    |chat| chat.ask(&id_, &tool, input),
                )
            }),
        })
    }

    fn exited(&self, id: &str, launched: u64, code: Option<i32>, detail: &str) {
        let (host, idle, cut_short) = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else { return };
            // An agent that was already replaced has nothing left to end.
            if l.thread.launch != launched {
                return;
            }
            // Whatever this agent still says after it exited belongs to no turn.
            l.thread.launch += 1;
            let cut_short = l
                .thread
                .in_turn
                .then(|| std::mem::take(&mut l.thread.partial));
            l.agent = None;
            for (_, p) in std::mem::take(&mut l.pending) {
                // The ask's waiter may already be gone; the agent that asked has stopped.
                drop(p.reply.send(Answer::Deny("The agent stopped.".into())));
            }
            let idle = l.stopping_idle;
            l.stopping_idle = false;
            (l.stored.summary.host.clone(), idle, cut_short)
        };
        if let Some(c) = code.filter(|c| *c != 0) {
            eprintln!("ns ui: the chat agent of {id} on {host} exited with {c}: {detail}");
            self.record(
                id,
                &Event::Error(format!("{host} stopped (exit {c}): {detail}")),
            );
        }
        // The reply as far as it got is kept, and the thread says where it broke off.
        if let Some(text) = cut_short {
            self.record(id, &Event::Interrupted { text });
        }
        self.set_state(id, if idle { State::Idle } else { State::Ended });
    }

    /// Put an ask to the person and wait for their answer.
    fn ask(&self, id: &str, tool: &str, input: Value) -> Answer {
        let Ok(request) = nightshift_infra::ids::uuid() else {
            return Answer::Deny("The question could not be asked.".into());
        };
        let (tx, rx) = mpsc::channel();
        {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else {
                return Answer::Deny("The session is gone.".into());
            };
            l.pending.insert(
                request.clone(),
                Pending {
                    reply: tx,
                    tool: tool.to_owned(),
                    input: input.clone(),
                },
            );
        }
        let event = match domain::questions_in(&input).filter(|_| tool == QUESTION_TOOL) {
            Some(questions) => Event::Question {
                request_id: request,
                questions,
            },
            None => Event::PermissionRequest {
                request_id: request,
                tool: tool.to_owned(),
                input,
            },
        };
        self.record(id, &event);
        rx.recv()
            .unwrap_or_else(|_| Answer::Deny("The run was stopped.".into()))
    }

    /// The person's answer to a permission or a question.
    ///
    /// # Errors
    /// No such session, or nothing by that id is waiting.
    pub fn answer(
        &self,
        id: &str,
        request: &str,
        allow: bool,
        answers: Option<Value>,
        message: Option<String>,
    ) -> Result<(), ChatError> {
        let waiting = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            l.pending.remove(request).ok_or_else(|| {
                ChatError::Invalid(format!(
                    "no question or permission {request} is waiting in session {id}"
                ))
            })?
        };
        let answer = if !allow {
            Answer::Deny(message.unwrap_or_else(|| "The person declined.".into()))
        } else if let Some(a) = answers {
            let mut input = waiting.input.as_object().cloned().unwrap_or_default();
            input.insert("answers".into(), a);
            Answer::Allow(Some(Value::Object(input)))
        } else {
            Answer::Allow(None)
        };
        // The agent may have stopped waiting; its exit already answered for it.
        drop(waiting.reply.send(answer));
        Ok(())
    }

    /// Whether `token` is the session's own.
    #[must_use]
    pub fn token_matches(&self, id: &str, token: &str) -> bool {
        self.lock()
            .get(id)
            .is_some_and(|l| keys_match(token, &l.token))
    }

    /// The session.
    ///
    /// # Errors
    /// No such session.
    pub fn session(&self, id: &str) -> Result<Summary, ChatError> {
        self.lock()
            .get(id)
            .map(|l| l.stored.summary.clone())
            .ok_or_else(|| ChatError::Unknown(id.to_owned()))
    }

    /// The session with its turns so far and whatever its agent waits on.
    ///
    /// # Errors
    /// No such session, or its transcript cannot be read.
    pub fn detail(&self, id: &str) -> Result<Value, ChatError> {
        let (summary, pending, thread) = {
            let s = self.lock();
            let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            let pending: Vec<Value> = l.pending.iter().map(|(rid, p)| {
                let questions = domain::questions_in(&p.input).filter(|_| p.tool == QUESTION_TOOL).map(|qs| json!(qs.iter().map(|q| json!({ "question": q.question, "options": q.options })).collect::<Vec<_>>()));
                json!({ "requestId": rid, "tool": p.tool, "input": p.input, "questions": questions })
            }).collect();
            (l.stored.summary.clone(), pending, l.thread.clone())
        };
        let entries: Vec<Value> = domain::parse_transcript(&self.read_transcript(id)?)
            .iter()
            .map(domain::Entry::to_json)
            .collect();
        // The events kept so far, then where the turn in hand stands: the page carries on from
        // `lastSeq`, and `partial` is the reply whose pieces it may have missed.
        let events: Vec<Value> = self
            .with_store(|store| store.events(id, 0))?
            .into_iter()
            .filter(|kept| kept.seq <= thread.seq)
            .map(|kept| {
                json!({
                    "seq": kept.seq,
                    "turn": kept.turn,
                    "at": kept.at,
                    "event": serde_json::from_str::<Value>(&kept.json).unwrap_or(Value::Null),
                })
            })
            .collect();
        Ok(json!({
            "session": summary.to_json(),
            "entries": entries,
            "pending": pending,
            "events": events,
            "lastSeq": thread.seq,
            "turn": thread.turn,
            "partial": thread.partial,
            "thinking": thread.thinking,
            "queue": self.line_view(id, &self.with_store(|store| store.line(id))?),
        }))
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
                &domain::host_change_line(&current.host, &seat.host, &now()),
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
            }
            l.stored.summary.host = seat.host;
            l.stored.summary.connection = seat.connection;
            l.stored.summary.model = seat.model;
            l.stored.summary.effort = seat.effort;
            l.stored.summary.state = State::Idle;
            l.stored.clone()
        };
        self.save(&stored)?;
        self.publish(&stored.summary, &Event::State(State::Idle), None, &now());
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

    /// The session's Markdown transcript.
    ///
    /// # Errors
    /// No such session, or the transcript cannot be read.
    pub fn transcript(&self, id: &str) -> Result<String, ChatError> {
        self.session(id)?;
        self.read_transcript(id)
    }

    /// End one session's agent, as closing the app would; its transcript stays.
    ///
    /// # Errors
    /// No such session.
    pub fn stop_session(&self, id: &str) -> Result<(), ChatError> {
        let agent = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            for (_, p) in std::mem::take(&mut l.pending) {
                drop(p.reply.send(Answer::Deny("The run was stopped.".into())));
            }
            l.agent.take()
        };
        if let Some(a) = agent {
            a.stop();
        }
        Ok(())
    }

    /// Ask the session's host to cut the conversation down to a summary now. A host that takes
    /// the request as a message gets it as one, in the line while a turn runs; a host with a
    /// request of its own gets that.
    ///
    /// # Errors
    /// No such session, or its host has no way to compact on request, or cannot just now.
    pub fn compact(&self, id: &str) -> Result<(), ChatError> {
        let (host, agent) = {
            let s = self.lock();
            let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (l.stored.summary.host.clone(), l.agent.clone())
        };
        match crate::host_registry::chat_compact(&host) {
            None => Err(ChatError::Invalid(format!(
                "{host} has no way to compact a conversation on request"
            ))),
            Some(crate::host_registry::Compact::Message(text)) => self.say(id, &text).map(drop),
            Some(crate::host_registry::Compact::Request) => {
                if agent.is_some_and(|a| a.compact()) {
                    Ok(())
                } else {
                    Err(ChatError::Invalid(format!(
                        "{host} is not running this conversation now; send a message, then compact"
                    )))
                }
            }
        }
    }

    /// End every agent.
    pub fn stop_all(&self) {
        let ids: Vec<String> = self.lock().keys().cloned().collect();
        for id in ids {
            if let Err(e) = self.stop_session(&id) {
                eprintln!("ns ui: stopping the chat {id} failed: {e:?}");
            }
        }
    }

    /// The person's app settings as they stand, each missing one at its default.
    ///
    /// # Errors
    /// The settings cannot be read, or are not JSON.
    pub(crate) fn person_settings(&self) -> Result<Value, ChatError> {
        let stored =
            self.with_store(|store| store.preference(nightshift_infra::app_store::SETTINGS))?;
        let parsed = stored
            .map(|text| {
                serde_json::from_str::<Value>(&text)
                    .map_err(|e| ChatError::Store(format!("the app's settings are not JSON: {e}")))
            })
            .transpose()?;
        Ok(super::settings::from_stored(parsed.as_ref()).0)
    }

    fn stop_idle(&self) {
        // The person's idle stop, read each time so a change applies at once; none set keeps every
        // agent running. Settings that cannot be read stop nothing.
        let after = match self.person_settings() {
            Ok(settings) => super::settings::idle_stop(&settings),
            Err(e) => {
                eprintln!("ns ui: the idle stop was not read, so no idle agent was stopped: {e:?}");
                None
            }
        };
        let Some(after) = after else { return };
        let due: Vec<(String, Arc<dyn Agent>)> = {
            let mut s = self.lock();
            s.iter_mut()
                .filter(|(_, l)| {
                    l.pending.is_empty()
                        && l.stored.summary.state == State::Idle
                        && l.idle_since.is_some_and(|t| t.elapsed() >= after)
                })
                .filter_map(|(id, l)| {
                    let a = l.agent.clone()?;
                    l.stopping_idle = true;
                    l.idle_since = None;
                    Some((id.clone(), a))
                })
                .collect()
        };
        for (_, agent) in due {
            agent.stop();
        }
    }

    fn event_json(event: &Event) -> Value {
        event.to_json(|s| value("SESSION_STATES", s.key()).to_owned())
    }

    /// Publish an event to the screens. `place` is its number in the conversation and its turn;
    /// a state has none, since it is where the session stands and not part of what was said.
    fn publish(&self, summary: &Summary, event: &Event, place: Option<(i64, i64)>, at: &str) {
        self.sink.publish(&json!({
            "type": value("EVENT_TYPES", "chat"),
            "sessionId": summary.id,
            "session": summary.to_json(),
            "event": Self::event_json(event),
            "seq": place.map(|(seq, _)| seq),
            "turn": place.map(|(_, turn)| turn),
            "at": at,
        }));
    }

    /// Tell whoever waits on the session how its turn ended, by outcome key.
    fn settle(&self, id: &str, outcome: &'static str) {
        let watcher = self
            .watchers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(id);
        if let Some(w) = watcher {
            if w.send(outcome).is_err() {
                eprintln!(
                    "ns ui: the scheduled run of {id} stopped listening before its turn ended"
                );
            }
        }
    }

    /// Hear once how the session's next turn ends: `done`, `failed` or `stopped`.
    #[must_use]
    pub fn watch(&self, id: &str) -> mpsc::Receiver<&'static str> {
        let (tx, rx) = mpsc::channel();
        self.watchers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.to_owned(), tx);
        rx
    }

    fn record(&self, id: &str, event: &Event) {
        self.record_from(id, None, event);
    }

    /// Take one event into the conversation: number it, publish it, and keep it unless it only
    /// passes by. `launched` names the agent launch it came from; one from a launch that is no
    /// longer the current one is dropped.
    fn record_from(&self, id: &str, launched: Option<u64>, event: &Event) {
        if let Some(from) = launched {
            let current = self.lock().get(id).map(|l| l.thread.launch);
            if current != Some(from) {
                eprintln!("ns ui: an event from an agent of {id} that already ended was dropped");
                return;
            }
        }
        // Thinking that arrived in pieces is whole once anything else follows it.
        if !matches!(event, Event::ThinkingDelta(_) | Event::State(_)) {
            let whole = self
                .lock()
                .get_mut(id)
                .map_or_default(|l| std::mem::take(&mut l.thread.thinking));
            if !whole.is_empty() && !matches!(event, Event::Thinking(_)) {
                self.take(id, &Event::Thinking(whole));
            }
        }
        self.take(id, event);
    }

    fn take(&self, id: &str, event: &Event) {
        if matches!(event, Event::TurnEnd { .. }) {
            self.keep_unsettled_context(id);
        }
        match event {
            Event::State(State::Ended) => self.settle(id, "stopped"),
            Event::TurnEnd { is_error, .. } => {
                self.settle(id, if *is_error { "failed" } else { "done" });
            }
            _ => {}
        }
        if let Event::State(s) = event {
            self.take_state(id, *s);
            return;
        }
        let at = now();
        let (summary, seq, turn) = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else { return };
            l.thread.advance(event);
            (l.stored.summary.clone(), l.thread.seq, l.thread.turn)
        };
        self.publish(&summary, event, Some((seq, turn)), &at);
        if event.passes_by() {
            return;
        }
        self.keep_event(id, event, &summary, seq, turn, &at);
        // The turn is over: what waits in the line goes next.
        if matches!(event, Event::TurnEnd { .. }) {
            self.send_waiting(id);
        }
    }

    /// A turn that ends keeps the last report of the room it took, when one arrived while it ran
    /// and was not kept yet.
    fn keep_unsettled_context(&self, id: &str) {
        let pending = self.lock().get_mut(id).and_then(|l| {
            std::mem::take(&mut l.thread.context_unsettled).then(|| l.thread.context.clone())
        });
        if let Some(report) = pending {
            self.take(
                id,
                &Event::Context {
                    report,
                    settled: true,
                },
            );
        }
    }

    /// Takes the state an agent reports. An agent says it is idle after its turn ends; by then
    /// the next message of the line may already have begun the next turn, which that late word
    /// must not end.
    fn take_state(&self, id: &str, state: State) {
        let began_again =
            state == State::Idle && self.lock().get(id).is_some_and(|l| l.thread.in_turn);
        if !began_again {
            self.set_state(id, state);
        }
    }

    /// Keeps an event that does not pass by: in the store, numbered, and as transcript lines.
    fn keep_event(
        &self,
        id: &str,
        event: &Event,
        summary: &Summary,
        seq: i64,
        turn: i64,
        at: &str,
    ) {
        let kept = nightshift_infra::app_store::KeptEvent {
            seq,
            turn,
            at: at.to_owned(),
            json: Self::event_json(event).to_string(),
        };
        if let Err(e) = self.with_store(|store| store.append_event(id, &kept)) {
            eprintln!("ns ui: keeping a chat event of {id} failed: {e:?}");
        }
        let lines = domain::transcript_lines(event, at, &summary.host);
        if !lines.is_empty() {
            if let Err(e) = self.append(id, &lines) {
                eprintln!("ns ui: recording a chat event of {id} failed: {e:?}");
            }
        }
    }

    fn set_state(&self, id: &str, state: State) {
        if state == State::Ended {
            self.settle(id, "stopped");
        }
        let changed = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else { return };
            l.idle_since = (state == State::Idle && l.agent.is_some()).then(Instant::now);
            if l.stored.summary.state == state {
                return;
            }
            l.stored.summary.state = state;
            l.stored.clone()
        };
        self.publish(&changed.summary, &Event::State(state), None, &now());
        if let Err(e) = self.save(&changed) {
            eprintln!("ns ui: saving the chat session {id} failed: {e:?}");
        }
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

    /// The agent's reply in the conversation's latest turn: its last whole message, or what the
    /// turn ended with when it gave none.
    ///
    /// # Errors
    /// No such session, or the store cannot be read.
    pub fn last_reply(&self, id: &str) -> Result<String, ChatError> {
        let turn = self
            .lock()
            .get(id)
            .ok_or_else(|| ChatError::Unknown(id.to_owned()))?
            .thread
            .turn;
        let events = self.with_store(|store| store.events(id, 0))?;
        let of_turn: Vec<Value> = events
            .iter()
            .filter(|e| e.turn == turn)
            .filter_map(|e| serde_json::from_str(&e.json).ok())
            .collect();
        let message = of_turn
            .iter()
            .rev()
            .find(|e: &&Value| e["kind"] == "message" && e["role"] == "assistant")
            .or_else(|| of_turn.iter().rev().find(|e| e["kind"] == "turn-end"))
            .and_then(|e| e["text"].as_str())
            .unwrap_or_default();
        Ok(message.to_owned())
    }

    /// The tokens the conversation has used, as far as its host has reported: every request
    /// counted when it reports that, else the room it takes now. `None` before any report.
    #[must_use]
    pub fn used_tokens(&self, id: &str) -> Option<u64> {
        let s = self.lock();
        let report = &s.get(id)?.thread.context;
        report
            .parts
            .iter()
            .find(|(name, _)| *name == "session-total")
            .map(|(_, tokens)| *tokens)
            .or(report.used)
    }

    /// How many conversations run an agent now, by host.
    #[must_use]
    pub fn running(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for l in self.lock().values().filter(|l| l.agent.is_some()) {
            *out.entry(l.stored.summary.host.clone()).or_insert(0) += 1;
        }
        out
    }

    /// The bridge to the screen's catalog.
    #[must_use]
    pub fn bridge(&self) -> &Arc<Bridge> {
        &self.bridge
    }
}

/// A session's own way onto the screen: its project bound, its calls named by it, and its agent's
/// permission asked of the person.
pub struct SessionDoor {
    chat: Arc<Chat>,
    id: String,
}

impl Door for SessionDoor {
    fn has_screen(&self) -> bool {
        self.chat.bridge.has_screen()
    }

    fn tools(&self) -> Vec<Tool> {
        let project = self.chat.session(&self.id).ok().and_then(|s| s.project_id);
        session_tools(&self.chat.bridge.descriptors(), project.as_deref())
    }

    fn call(&self, mut call: Value) -> Result<Value, String> {
        let session = self.chat.session(&self.id).map_err(|e| format!("{e:?}"))?;
        let caller = Caller {
            session_id: session.id,
            title: session.title,
            host: session.host,
            model: session.model,
            project_id: session.project_id,
            representative: session.character.character,
        };
        // The session's id keeps its replay keys apart from every other agent's.
        let key = call
            .get("idempotencyKey")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        call["idempotencyKey"] = json!(format!("{}:{key}", self.id));
        self.chat.bridge.call(&call, Some(&caller))
    }

    fn ask(&self, tool: &str, input: &Value) -> Option<Value> {
        Some(self.chat.ask(&self.id, tool, input.clone()).to_json())
    }

    fn own_tools(&self) -> Vec<Value> {
        self.chat
            .offered()
            .iter()
            .flat_map(|t| t.tools(&self.id))
            .collect()
    }

    fn own_call(
        &self,
        name: &str,
        args: &serde_json::Map<String, Value>,
    ) -> Option<Result<Value, String>> {
        self.chat
            .offered()
            .iter()
            .find_map(|t| t.call(&self.id, name, args))
    }
}

/// The catalog's door for an agent outside the browser.
pub struct OpenDoor(pub Arc<Bridge>);

impl Door for OpenDoor {
    fn has_screen(&self) -> bool {
        self.0.has_screen()
    }

    fn tools(&self) -> Vec<Tool> {
        session_tools(&self.0.descriptors(), None)
    }

    fn call(&self, call: Value) -> Result<Value, String> {
        self.0.call(&call, None)
    }

    fn ask(&self, _: &str, _: &Value) -> Option<Value> {
        None
    }
}

/// What a scheduled prompt asks: the prompt, the skill to follow, and the context the person gave.
#[must_use]
pub fn scheduled_message(s: &nightshift_domain::scheduled::Schedule) -> String {
    [
        s.prompt.clone().unwrap_or_default(),
        s.skill
            .as_ref()
            .map_or_else(String::new, |k| format!("Follow the {k} skill.")),
        s.context
            .as_ref()
            .map_or_else(String::new, |c| format!("Context:\n{c}")),
    ]
    .into_iter()
    .filter(|p| !p.is_empty())
    .collect::<Vec<_>>()
    .join("\n\n")
}

/// Scheduled prompts as chat sessions on the schedule's agent, in its project's folder, so their
/// transcripts and questions show in the app like any other.
pub struct ChatPrompts(pub Arc<Chat>);

impl super::schedules::Launcher for ChatPrompts {
    fn start_prompt(
        &self,
        s: &nightshift_domain::scheduled::Schedule,
    ) -> Result<super::schedules::PromptRun, String> {
        let seat = super::schedules::check(&super::schedules::Wanted::of(s))?;
        let project = s
            .project_path
            .as_deref()
            .map(nightshift_domain::project::id);
        let purpose = if project.is_some() {
            Purpose::Run
        } else {
            Purpose::Assistant
        };
        let session = self.0.start(&seat, purpose, project).map_err(|e| match e {
            ChatError::Invalid(why) => why,
            other => format!("{other:?}"),
        })?;
        let finished = self.0.watch(&session.id);
        self.0
            .send(&session.id, &scheduled_message(s))
            .map_err(|e| format!("{e:?}"))?;
        let (chat, id) = (Arc::clone(&self.0), session.id.clone());
        Ok(super::schedules::PromptRun {
            session_id: session.id,
            finished,
            stop: Arc::new(move || {
                if let Err(e) = chat.stop_session(&id) {
                    eprintln!("ns ui: stopping the scheduled chat {id} failed: {e:?}");
                }
                chat.settle(&id, "stopped");
            }),
        })
    }
}
