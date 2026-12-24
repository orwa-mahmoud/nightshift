//! Chat sessions on any connected agent. Each session keeps its record and Markdown transcript in
//! the person's app folder, streams its events to the screen, asks the person about every
//! permission and question its agent raises, and resumes the host's own conversation after the
//! app restarts. An agent left idle gives its process back; the next message resumes it.

use nightshift_domain::owner_request::Since;
use nightshift_infra::app_store::{AppStore, Lazy};
use nightshift_infra::owner_request;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::attachment::Outgoing;
use nightshift_domain::character::{self, Acting, Applied, Book, Scope};
use nightshift_domain::chat::{self as domain, Answer, Event, Purpose, State, QUESTION_TOOL};
use nightshift_domain::delegation::AskBefore;

use super::catalog::{Bridge, Sink};
use super::connectors::{self, Agent, Hooks, Launch, Spawner};
use super::contract::{number, text, value, values};
use super::projects::{self, State as ProjectState};

mod asking;
pub mod attachments;
mod characters;
mod doors;
mod events;
mod left;
pub mod line;
mod process;
mod removing;
mod rewind;
mod scheduled;
mod stopping;

pub use doors::{OpenDoor, SessionDoor};
pub use scheduled::{scheduled_message, ChatPrompts};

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
        json!({ "summary": summary, "hostSessionId": self.host_session, "cwd": self.cwd, "character": self.character })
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
    /// The message a resuming agent was given, and what a new one would be told with it, until
    /// the host shows that it still has the conversation.
    resending: Option<(Outgoing, Option<String>)>,
    /// The host's turn the next launch forks the host's conversation through, once: set by a
    /// rewind on a host that forks.
    fork: Option<String>,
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
    /// Who waits to hear how a session's turn ends, by session: a scheduled prompt.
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

    /// What an agent is told when it starts to act as `c`, with the skills it is offered.
    ///
    /// # Errors
    /// Its skills cannot be read.
    fn brief(&self, c: &character::Character) -> Result<String, String>;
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
    let line = nightshift_domain::line_ends::one_line(text);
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

/// The assistant's folder, within the app's.
const ASSISTANT_FOLDER: &str = "assistant";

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
    /// The folder the assistant works in: the app's own, empty, so no agent asks the person to
    /// trust a folder of theirs for a question about their projects.
    fn own_folder(&self) -> Result<String, ChatError> {
        let folder = self.folder.join(ASSISTANT_FOLDER);
        std::fs::create_dir_all(&folder).map_err(|e| {
            ChatError::Store(format!(
                "the assistant's folder {} could not be made: {e}",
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
            std::thread::sleep(IDLE_LOOK);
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
        let records = self.with_store(AppStore::sessions)?;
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
            sessions.insert(
                stored.summary.id.clone(),
                Live {
                    stored,
                    agent: None,
                    token: token()?,
                    pending: BTreeMap::new(),
                    handoff: None,
                    resending: None,
                    untold: Vec::new(),
                    fork: None,
                    idle_since: None,
                    stopping_idle: false,
                    elsewhere: None,
                    wrote_meanwhile: false,
                    thread: Thread::default(),
                    unattended: None,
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
        self.follow_projects()?;
        // A message that was going out when the app last stopped is settled before anything else.
        self.settle_lines()?;
        self.look_at_left_open();
        Ok(())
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
            return match &found {
                None => Ok(Some(character::NO_CHARACTER.to_owned())),
                Some(c) => self.brief_of(c).map(Some),
            };
        }
        found
            .filter(|_| afresh)
            .as_ref()
            .map(|c| self.brief_of(c))
            .transpose()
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

    /// The shift a shift session is for: the one named, when the project has it, else the project's
    /// only shift that is still going. Several going and none named is refused, since a project
    /// alone does not say which shift is meant.
    fn shift_for(folder: &str, named: Option<String>) -> Result<String, ChatError> {
        let shifts = super::shifts::all(std::path::Path::new(folder)).map_err(|e| {
            ChatError::Invalid(format!("the project's shifts could not be read: {e:?}"))
        })?;
        if let Some(id) = named {
            if shifts.iter().any(|r| r.id == id) {
                return Ok(id);
            }
            return Err(ChatError::Invalid(super::shifts::no_shift(&shifts, &id)));
        }
        let going: Vec<&str> = shifts
            .iter()
            .filter(|r| {
                r.role == super::shifts::Role::Shift
                    && r.archive.is_none()
                    && r.standing() != nightshift_domain::shift_records::ShiftState::Ended
            })
            .map(|r| r.id.as_str())
            .collect();
        match going.as_slice() {
            [only] => Ok((*only).to_owned()),
            [] => Err(ChatError::Invalid(
                "a session about a shift needs one, and the project has none going: name it with shiftId"
                    .into(),
            )),
            several => Err(ChatError::Invalid(format!(
                "a session about a shift needs it named with shiftId: the project has {} going ({})",
                several.len(),
                several.join(", ")
            ))),
        }
    }

    /// [`Chat::start`], for a session bound to one shift of its project.
    ///
    /// # Errors
    /// As [`Chat::start`], and a shift session whose shift cannot be told.
    pub fn start_on(
        &self,
        seat: &Seat,
        purpose: Purpose,
        project: Option<String>,
        shift: Option<String>,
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
        self.open(seat, purpose, project, shift)
    }

    /// Start a scheduled prompt's conversation, in its project's folder when it has one. It belongs
    /// to no shift: a plan's schedule starts one, a prompt's does not.
    ///
    /// # Errors
    /// The host offers no chat, the project is not in the person's list, or the session cannot be
    /// kept.
    pub(super) fn start_scheduled(
        &self,
        seat: &Seat,
        project: Option<String>,
    ) -> Result<Summary, ChatError> {
        Self::check_seat(seat).map_err(ChatError::Invalid)?;
        self.open(seat, Purpose::Assistant, project, None)
    }

    /// Keeps a new conversation of `purpose` in `project`'s folder, or the app's own with none.
    fn open(
        &self,
        seat: &Seat,
        purpose: Purpose,
        project: Option<String>,
        shift: Option<String>,
    ) -> Result<Summary, ChatError> {
        let project = project.map(|id| projects::Ids::read().replaced(&id).unwrap_or(id));
        let (cwd, name) = match project.as_deref() {
            None => (self.own_folder()?, None),
            Some(id) => folder_for(Some(id))
                .ok_or_else(|| ChatError::Invalid(super::find::no_project(id)))?,
        };
        let shift_id = if purpose == Purpose::Shift {
            Some(Self::shift_for(&cwd, shift)?)
        } else {
            None
        };
        let summary = Summary {
            shift_id,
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
            ask_before: super::settings::ask_before(&self.person_settings()?),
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
                resending: None,
                untold: Vec::new(),
                fork: None,
                idle_since: None,
                stopping_idle: false,
                elsewhere: None,
                wrote_meanwhile: false,
                thread: Thread::default(),
                unattended: None,
            },
        );
        Ok(summary)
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
        self.retitle(id, text)?;
        self.hand_over(id, &outgoing, true)
    }

    /// Name a conversation by the person's first message, unless it has a name already.
    fn retitle(&self, id: &str, text: &str) -> Result<(), ChatError> {
        let summary = self.session(id)?;
        let name = folder_for(summary.project_id.as_deref()).and_then(|(_, n)| n);
        if summary.title != starting_title(summary.purpose, name.as_deref()) {
            return Ok(());
        }
        self.entitle(id, text)
    }

    /// Call a conversation by `text`, under its project's name.
    ///
    /// # Errors
    /// No such conversation, or it cannot be kept.
    pub(super) fn entitle(&self, id: &str, text: &str) -> Result<(), ChatError> {
        let summary = self.session(id)?;
        let name = folder_for(summary.project_id.as_deref()).and_then(|(_, n)| n);
        let retitled = {
            let mut s = self.lock();
            let live = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            live.stored.summary.title = title_from(text, name.as_deref());
            live.stored.clone()
        };
        self.save(&retitled)
    }

    /// Hand `outgoing` to the conversation's agent as its next turn, starting or resuming it when
    /// it is not running. `by_person` marks a message of the person's, which enters the
    /// conversation; the app's own word to the agent does not.
    fn hand_over(&self, id: &str, outgoing: &Outgoing, by_person: bool) -> Result<(), ChatError> {
        self.take_turn(id)?;
        let handed = self.begin_turn(id, outgoing, by_person);
        if handed.is_err() {
            self.let_turn_go(id);
        }
        handed
    }

    /// [`Chat::hand_over`], once this app holds the conversation's turn.
    fn begin_turn(&self, id: &str, outgoing: &Outgoing, by_person: bool) -> Result<(), ChatError> {
        let (running, has_conversation, bound) = {
            let s = self.lock();
            let live = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (
                live.agent.is_some(),
                live.stored.host_session.is_some(),
                live.stored
                    .summary
                    .shift_id
                    .clone()
                    .map(|shift| (live.stored.cwd.clone(), shift)),
            )
        };
        let needs_handoff = !running && !has_conversation;
        let handoff = match (running, bound) {
            (true, _) => None,
            // A session bound to a shift starts over from that shift's records. What was said in
            // the conversation stays on the person's screen and goes to no other agent.
            (false, Some((folder, shift))) => Self::shift_handoff(&folder, &shift),
            (false, None) => domain::handoff(
                &self.read_transcript(id)?,
                super::settings::handoff_chars(&self.person_settings()?),
            ),
        };
        let untold = {
            let mut s = self.lock();
            let live = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            if needs_handoff {
                live.handoff = handoff;
            } else if !running {
                live.resending = Some((outgoing.clone(), handoff));
            }
            std::mem::take(&mut live.untold)
        };
        // An agent that starts over is told the rest of the conversation, the stopped turn included.
        let stopped = if running || needs_handoff {
            None
        } else {
            self.stopped_turn(id)?
        };
        let brief = [self.act(id, needs_handoff)?, stopped]
            .into_iter()
            .flatten()
            .chain(untold)
            .reduce(|first, next| format!("{first}\n\n{next}"));
        if by_person {
            self.record_message(id, outgoing);
        } else if let Some(live) = self.lock().get_mut(id) {
            live.thread.begin();
        }
        // The lock is let go before a launch, which takes it again.
        let running = self.lock().get(id).and_then(|l| l.agent.clone());
        let agent = match running {
            Some(a) => a,
            None => self.launch(id)?,
        };
        self.set_state(id, State::Working);
        agent.send(&Self::briefed(outgoing, brief.as_deref()));
        Ok(())
    }

    /// Keep what the person wrote as the proof of a change of an armed shift it may ask for.
    fn keep_request(&self, id: &str, text: &str) {
        let folder = self
            .lock()
            .get(id)
            .filter(|l| l.unattended.is_none() && l.stored.summary.project_id.is_some())
            .map(|l| PathBuf::from(&l.stored.cwd));
        let site = folder
            .and_then(|f| nightshift_infra::workspace::workspace_root(&f).ok())
            .and_then(|w| nightshift_infra::site::Site::open(&w, None).ok())
            .filter(|site| site.path("owner-requests").is_some());
        if let Some(site) = site {
            let wrote = |since: Since| self.agent_wrote(id, since);
            let last = self.with_store(|store| store.last_event(id));
            let reached = last.map_or(0, |(seq, _)| seq.unsigned_abs());
            let talk = owner_request::chat(id);
            if let Err(e) = owner_request::keep(&site, &talk, text, false, reached, wrote) {
                eprintln!("ns ui: the message of the conversation {id} was not kept, so it proves no change of a shift's rules or deadline: {e}");
            }
        }
    }

    /// All the agent wrote in the conversation from `since` on, what it is writing now included; `None` when that cannot be read.
    fn agent_wrote(&self, id: &str, since: Since) -> Option<String> {
        let now = self.lock().get(id)?.thread.partial.clone();
        let reached = i64::try_from(since.record).ok()?;
        let events = self.with_store(|store| store.events(id, reached)).ok()?;
        let mut wrote: Vec<String> = events
            .iter()
            .filter(|e| nightshift_infra::clock::parse_moment(&e.at).is_ok_and(|at| at >= since.at))
            .filter_map(|e| serde_json::from_str::<Value>(&e.json).ok())
            .filter(|e| e["kind"] == "message" && e["role"] == "assistant")
            .filter_map(|e| e["text"].as_str().map(str::to_owned))
            .collect();
        wrote.push(now);
        Some(wrote.join("\n"))
    }

    /// The person's message enters the conversation: its words, then what it carries.
    fn record_message(&self, id: &str, outgoing: &Outgoing) {
        self.keep_request(id, &outgoing.text);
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
                let questions = domain::questions_in(&p.input).filter(|_| p.tool == QUESTION_TOOL).map(|qs| json!(qs.iter().map(|q| json!({ "question": q.question, "options": q.options, "other": q.other })).collect::<Vec<_>>()));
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

    /// What an agent is told of the conversation's latest turn when it was stopped before its reply
    /// was whole: hosts keep no unfinished reply, and some not even the message it answered.
    /// `None` for a turn that ended, and for a reply the host handed over, and so kept, itself.
    fn stopped_turn(&self, id: &str) -> Result<Option<String>, ChatError> {
        let turn = self
            .lock()
            .get(id)
            .ok_or_else(|| ChatError::Unknown(id.to_owned()))?
            .thread
            .turn;
        let events: Vec<Value> = self
            .with_store(|store| store.events(id, 0))?
            .iter()
            .filter(|e| e.turn == turn)
            .filter_map(|e| serde_json::from_str(&e.json).ok())
            .collect();
        let text = |e: &Value| e["text"].as_str().unwrap_or_default().to_owned();
        let said = |role: &str| {
            events
                .iter()
                .find(|e| e["kind"] == "message" && e["role"] == role)
                .map(text)
        };
        let Some(cut) = events.iter().find(|e| e["kind"] == "interrupted").map(text) else {
            return Ok(None);
        };
        if cut.trim().is_empty() && said("assistant").is_some() {
            return Ok(None);
        }
        Ok(said("user").map(|asked| domain::stopped_turn(&asked, &cut)))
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use nightshift_domain::delegation::AskBefore;

    use super::{Purpose, Summary};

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
}
