//! Chat sessions on any connected agent. Each session keeps its record and Markdown transcript in
//! the person's app folder, streams its events to the screen, asks the person about every
//! permission and question its agent raises, and resumes the host's own conversation after the
//! app restarts. An agent left idle gives its process back; the next message resumes it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::chat::{self as domain, Answer, Event, Purpose, State, QUESTION_TOOL};

use super::catalog::{session_tools, Bridge, Sink, Tool};
use super::connectors::{self, Agent, Hooks, Launch, Spawner};
use super::contract::{number, text, value, values};
use super::mcp::Door;
use super::projects::{self, State as ProjectState};

/// How much of the first message becomes the conversation's title.
const TITLE_CHARS: usize = 60;
/// The size of a session's MCP token.
const TOKEN_BYTES: usize = 32;
/// How long an agent may sit idle before its process ends.
const IDLE_STOP: Duration = Duration::from_mins(10);
/// How often idle agents are looked at.
const IDLE_LOOK: Duration = Duration::from_secs(1);
const SESSIONS_FOLDER: &str = "sessions";
const TRANSCRIPTS_FOLDER: &str = "transcripts";

/// Why a chat request did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatError {
    /// No such session.
    Unknown(String),
    /// The request cannot be done as asked, in words a person reads.
    Invalid(String),
    /// A record cannot be read or written.
    Store(String),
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
    pub title: String,
    pub state: State,
    pub created_at: String,
}

impl Summary {
    /// As the contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id, "host": self.host, "connection": self.connection, "model": self.model,
            "effort": self.effort, "purpose": self.purpose.key(),
            "projectId": self.project_id, "title": self.title, "state": self.state.key(), "createdAt": self.created_at,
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
            title: s("title")?,
            state: State::Ended,
            created_at: s("createdAt")?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Stored {
    summary: Summary,
    host_session: Option<String>,
    cwd: String,
}

impl Stored {
    fn to_json(&self) -> Value {
        json!({ "summary": self.summary.to_json(), "hostSessionId": self.host_session, "cwd": self.cwd })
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
    idle_since: Option<Instant>,
    /// The agent is ending because it sat idle; the conversation stays ready.
    stopping_idle: bool,
}

/// Every chat session of the app.
pub struct Chat {
    me: Weak<Chat>,
    sessions: Mutex<BTreeMap<String, Live>>,
    sink: Arc<dyn Sink>,
    bridge: Arc<Bridge>,
    spawner: Spawner,
    folder: PathBuf,
    /// `http://127.0.0.1:<port>`, where a session's MCP endpoint is.
    origin: String,
    /// Who waits to hear how a session's turn ends, by session: a scheduled prompt run.
    watchers: Mutex<BTreeMap<String, Sender<&'static str>>>,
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
            folder: app_folder,
            origin,
            watchers: Mutex::new(BTreeMap::new()),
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

    fn sessions_dir(&self) -> PathBuf {
        self.folder.join(SESSIONS_FOLDER)
    }

    fn transcript_file(&self, id: &str) -> PathBuf {
        self.folder
            .join(TRANSCRIPTS_FOLDER)
            .join(format!("{id}.md"))
    }

    fn save(&self, stored: &Stored) -> Result<(), ChatError> {
        let dir = self.sessions_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| ChatError::Store(format!("creating {} failed: {e}", dir.display())))?;
        let path = dir.join(format!("{}.json", stored.summary.id));
        let text = serde_json::to_string_pretty(&stored.to_json())
            .map_err(|e| ChatError::Store(e.to_string()))?;
        nightshift_infra::write::replace(&path, &format!("{text}\n"))
            .map_err(|e| ChatError::Store(format!("saving {} failed: {e}", path.display())))
    }

    fn append(&self, id: &str, markdown: &str) -> Result<(), ChatError> {
        let path = self.transcript_file(id);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| ChatError::Store(format!("creating {} failed: {e}", dir.display())))?;
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| ChatError::Store(format!("opening {} failed: {e}", path.display())))?;
        std::io::Write::write_all(&mut f, markdown.as_bytes())
            .map_err(|e| ChatError::Store(format!("writing {} failed: {e}", path.display())))
    }

    fn read_transcript(&self, id: &str) -> Result<String, ChatError> {
        let path = self.transcript_file(id);
        match std::fs::read_to_string(&path) {
            Ok(t) => Ok(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(ChatError::Store(format!(
                "reading {} failed: {e}",
                path.display()
            ))),
        }
    }

    /// Load the sessions kept from earlier runs of the app; none has a running agent yet.
    ///
    /// # Errors
    /// A session record cannot be read.
    pub fn load(&self) -> Result<(), ChatError> {
        let dir = self.sessions_dir();
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => {
                return Err(ChatError::Store(format!(
                    "reading chat sessions from {} failed: {e}",
                    dir.display()
                )))
            }
        };
        let mut sessions = self.lock();
        for entry in entries {
            let path = entry.map_err(|e| ChatError::Store(e.to_string()))?.path();
            let is_record = path.extension().is_some_and(|e| e == "json")
                && path.file_stem().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.len() == 36 && n.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
                });
            if !is_record {
                continue;
            }
            let text = std::fs::read_to_string(&path).map_err(|e| {
                ChatError::Store(format!(
                    "reading the chat session {} failed: {e}",
                    path.display()
                ))
            })?;
            let v: Value = serde_json::from_str(&text).map_err(|e| {
                ChatError::Store(format!(
                    "the chat session {} is not JSON: {e}",
                    path.display()
                ))
            })?;
            let summary = v
                .get("summary")
                .and_then(Summary::from_json)
                .ok_or_else(|| {
                    ChatError::Store(format!(
                        "the chat session {} lacks its summary",
                        path.display()
                    ))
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
                    idle_since: None,
                    stopping_idle: false,
                },
            );
        }
        Ok(())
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
        let summary = Summary {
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
        };
        let stored = Stored {
            summary: summary.clone(),
            host_session: None,
            cwd,
        };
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
                idle_since: None,
                stopping_idle: false,
            },
        );
        Ok(summary)
    }

    /// Send the person's message, starting or resuming the session's agent when it is not running.
    ///
    /// # Errors
    /// No such session, an empty message, or the agent cannot start.
    pub fn send(&self, id: &str, text: &str) -> Result<(), ChatError> {
        if text.trim().is_empty() {
            return Err(ChatError::Invalid("a message needs some text".into()));
        }
        let (needs_handoff, project) = {
            let s = self.lock();
            let live = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (
                live.agent.is_none() && live.stored.host_session.is_none(),
                live.stored.summary.project_id.clone(),
            )
        };
        let handoff = if needs_handoff {
            domain::handoff(&self.read_transcript(id)?)
        } else {
            None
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
        self.record(
            id,
            &Event::Message {
                assistant: false,
                text: text.to_owned(),
            },
        );
        // The lock is let go before a launch, which takes it again.
        let running = self.lock().get(id).and_then(|l| l.agent.clone());
        let agent = match running {
            Some(a) => a,
            None => self.launch(id)?,
        };
        self.set_state(id, State::Working);
        agent.send(text);
        Ok(())
    }

    fn launch(&self, id: &str) -> Result<Arc<dyn Agent>, ChatError> {
        let (summary, cwd, resume, token, handoff) = {
            let s = self.lock();
            let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (
                l.stored.summary.clone(),
                l.stored.cwd.clone(),
                l.stored.host_session.clone(),
                l.token.clone(),
                l.handoff.clone(),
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
        let launch = Launch {
            command: nightshift_infra::hosts::field(&summary.host, "BIN").unwrap_or_default(),
            cwd: PathBuf::from(&cwd),
            model,
            effort,
            resume,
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
        };
        let hooks = self.hooks(id);
        let agent =
            connectors::launch(&summary.host, &self.spawner, launch, &hooks).map_err(fail)?;
        if let Some(l) = self.lock().get_mut(id) {
            l.agent = Some(Arc::clone(&agent));
        }
        Ok(agent)
    }

    fn hooks(&self, id: &str) -> Arc<Hooks> {
        let me = || self.me.clone();
        let (on_event, on_host, on_exit, on_ask) = (me(), me(), me(), me());
        let (ia, ib, ic, id_) = (id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned());
        Arc::new(Hooks {
            event: Box::new(move |e| {
                if let Some(chat) = on_event.upgrade() {
                    chat.record(&ia, &e);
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
                    chat.exited(&ic, code, &detail);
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

    fn exited(&self, id: &str, code: Option<i32>, detail: &str) {
        let (host, idle) = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else { return };
            l.agent = None;
            for (_, p) in std::mem::take(&mut l.pending) {
                // The ask's waiter may already be gone; the agent that asked has stopped.
                drop(p.reply.send(Answer::Deny("The agent stopped.".into())));
            }
            let idle = l.stopping_idle;
            l.stopping_idle = false;
            (l.stored.summary.host.clone(), idle)
        };
        if let Some(c) = code.filter(|c| *c != 0) {
            eprintln!("ns ui: the chat agent of {id} on {host} exited with {c}: {detail}");
            self.record(
                id,
                &Event::Error(format!("{host} stopped (exit {c}): {detail}")),
            );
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
        let (summary, pending) = {
            let s = self.lock();
            let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            let pending: Vec<Value> = l.pending.iter().map(|(rid, p)| {
                let questions = domain::questions_in(&p.input).filter(|_| p.tool == QUESTION_TOOL).map(|qs| json!(qs.iter().map(|q| json!({ "question": q.question, "options": q.options })).collect::<Vec<_>>()));
                json!({ "requestId": rid, "tool": p.tool, "input": p.input, "questions": questions })
            }).collect();
            (l.stored.summary.clone(), pending)
        };
        let entries: Vec<Value> = domain::parse_transcript(&self.read_transcript(id)?)
            .iter()
            .map(domain::Entry::to_json)
            .collect();
        Ok(json!({ "session": summary.to_json(), "entries": entries, "pending": pending }))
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
        self.publish(&stored.summary, &Event::State(State::Idle));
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

    /// End every agent.
    pub fn stop_all(&self) {
        let ids: Vec<String> = self.lock().keys().cloned().collect();
        for id in ids {
            if let Err(e) = self.stop_session(&id) {
                eprintln!("ns ui: stopping the chat {id} failed: {e:?}");
            }
        }
    }

    fn stop_idle(&self) {
        let due: Vec<(String, Arc<dyn Agent>)> = {
            let mut s = self.lock();
            s.iter_mut()
                .filter(|(_, l)| {
                    l.pending.is_empty()
                        && l.stored.summary.state == State::Idle
                        && l.idle_since.is_some_and(|t| t.elapsed() >= IDLE_STOP)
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

    fn publish(&self, summary: &Summary, event: &Event) {
        self.sink.publish(&json!({
            "type": value("EVENT_TYPES", "chat"),
            "sessionId": summary.id,
            "session": summary.to_json(),
            "event": event.to_json(|s| value("SESSION_STATES", s.key()).to_owned()),
            "at": now(),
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
        match event {
            Event::State(State::Ended) => self.settle(id, "stopped"),
            Event::TurnEnd { is_error, .. } => {
                self.settle(id, if *is_error { "failed" } else { "done" });
            }
            _ => {}
        }
        if let Event::State(s) = event {
            self.set_state(id, *s);
            return;
        }
        let Some(summary) = self.lock().get(id).map(|l| l.stored.summary.clone()) else {
            return;
        };
        self.publish(&summary, event);
        let lines = domain::transcript_lines(event, &now(), &summary.host);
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
        self.publish(&changed.summary, &Event::State(state));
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
        let title = self
            .chat
            .session(&self.id)
            .map(|s| s.title)
            .map_err(|e| format!("{e:?}"))?;
        // The session's id keeps its replay keys apart from every other agent's.
        let key = call
            .get("idempotencyKey")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        call["idempotencyKey"] = json!(format!("{}:{key}", self.id));
        self.chat.bridge.call(&call, Some((&self.id, &title)))
    }

    fn ask(&self, tool: &str, input: &Value) -> Option<Value> {
        Some(self.chat.ask(&self.id, tool, input.clone()).to_json())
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
