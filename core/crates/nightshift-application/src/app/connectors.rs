//! Each agent's way of running a conversation: Claude Code's stream-json, Codex's app-server, and
//! the Agent Client Protocol of Cursor and Antigravity. A connector starts the person's own CLI,
//! turns what it prints into the session's events, asks the person what it asks, and stops it.
//! It reaches the process only through [`Pipes`], so a test plays a recorded agent the same way.
//! Each host registers its connector in [`shipped`]; the session asks the host registry for it.

use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Value};

use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::{Answer, Event, State};
pub use nightshift_infra::agent_process::{Control, Pipes};
use nightshift_infra::chat_wire::acp::{self, Host};
use nightshift_infra::chat_wire::{claude, codex};

/// How long a stopping agent gets after its input closes, and again after it is asked to stop.
const STOP_GRACE: Duration = Duration::from_secs(3);
/// How much of an agent's error output is kept to say why it stopped.
const STDERR_TAIL: usize = 4_000;
/// How long Antigravity's opening exchange may take before it counts as not started.
const ACP_HANDSHAKE: Duration = Duration::from_secs(30);
/// The JSON-RPC error code for a method the app does not handle.
const METHOD_NOT_FOUND: i64 = -32601;

/// What a session's agent starts with.
#[derive(Debug, Clone)]
pub struct Launch {
    /// The host's CLI, as its descriptor names it.
    pub command: String,
    pub cwd: PathBuf,
    pub model: Option<String>,
    /// The effort, for a host whose conversations take one on its own.
    pub effort: Option<String>,
    /// The host's own conversation to resume.
    pub resume: Option<String>,
    /// With `resume`, on a host that forks: the host's turn to fork that conversation through,
    /// into a conversation of its own. The resumed one stays as it is.
    pub fork: Option<String>,
    pub mcp_url: String,
    pub token: String,
    /// The session's own MCP server's name and its permission tool.
    pub server: String,
    pub permission_tool: String,
    /// The app's own catalog tools, which Cursor names when it asks to use one.
    pub catalog_tools: Vec<String>,
    /// How long a person may take to answer, in milliseconds.
    pub wait_ms: u64,
    pub instructions: String,
    /// The environment of the session's connection: its settings and its key, and nothing of
    /// another connection.
    pub env: Vec<(String, String)>,
    /// Folders beside the working one the agent reads without asking: the one the conversation's
    /// attachments are kept in.
    pub read_dirs: Vec<PathBuf>,
}

/// What a connector tells the session.
pub struct Hooks {
    pub event: Box<dyn Fn(Event) + Send + Sync>,
    pub host_session: Box<dyn Fn(String) + Send + Sync>,
    /// The agent exited: its code, `None` for a signal, and the end of what it printed on error.
    pub exit: Box<dyn Fn(Option<i32>, String) + Send + Sync>,
    /// Ask the person; blocks until they answer.
    pub ask: Box<dyn Fn(String, Value) -> Answer + Send + Sync>,
}

/// A running agent.
pub trait Agent: Send + Sync {
    fn send(&self, message: &Outgoing);
    /// Whether a message can go into the turn that is running now. An agent that cannot take one
    /// gets it when the turn ends.
    fn redirects(&self) -> bool {
        false
    }
    /// Put a message into the running turn. Only for an agent whose [`Agent::redirects`] says so.
    fn redirect(&self, message: &Outgoing) {
        self.send(message);
    }
    /// Ask the host, by its own request, to cut the conversation down to a summary now. False
    /// when this agent has no such request, or no conversation to make it on yet.
    fn compact(&self) -> bool {
        false
    }
    /// End it, as closing the app would; returns once it has exited.
    fn stop(&self);
}

/// Starts an agent's process.
pub type Spawner =
    Arc<dyn Fn(&str, &[String], &Path, &[(String, String)]) -> Result<Pipes, String> + Send + Sync>;

/// The variables that mark a process as a shift's worker holding its lease.
const WORKER_MARKS: [&str; 3] = [
    "NIGHTSHIFT_LEASE_NONCE",
    "NIGHTSHIFT_LEASE_GENERATION",
    "NIGHTSHIFT_REVIVAL",
];

/// The person's own CLIs, from the computer's path. An agent starts without the bindings of the
/// conversation the app itself was started from, so it works in the folder its session names.
#[must_use]
pub fn system_spawner() -> Spawner {
    Arc::new(|command, args, cwd, env| {
        // Nor does it start as a shift's worker: the marks of a worker's lease stay behind, so a
        // chat that watches a run never takes that run's lease, whichever agent it moves to.
        let unset: Vec<String> = nightshift_infra::hosts::conversation_bindings()
            .into_iter()
            .chain(WORKER_MARKS.map(str::to_owned))
            .filter(|name| !env.iter().any(|(k, _)| k == name))
            .collect();
        nightshift_infra::agent_process::spawn(command, args, cwd, env, &unset)
    })
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An agent process: its input, its exit, and the end of its error output.
struct Proc {
    input: Mutex<Option<Box<dyn Write + Send>>>,
    control: Box<dyn Control>,
    exited: (Mutex<bool>, Condvar),
    stderr: Arc<Mutex<String>>,
    /// The app asked it to stop, so the way it ends is no failure of the agent.
    stopping: std::sync::atomic::AtomicBool,
}

impl Proc {
    fn new(pipes: Pipes) -> (Arc<Self>, Box<dyn Read + Send>) {
        let Pipes {
            stdin,
            stdout,
            stderr,
            control,
        } = pipes;
        let tail = Arc::new(Mutex::new(String::new()));
        let kept = Arc::clone(&tail);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            let mut chunk = String::new();
            while reader.read_line(&mut chunk).is_ok_and(|n| n > 0) {
                let mut t = lock(&kept);
                t.push_str(&chunk);
                let over = t.chars().count().saturating_sub(STDERR_TAIL);
                if over > 0 {
                    *t = t.chars().skip(over).collect();
                }
                chunk.clear();
            }
        });
        (
            Arc::new(Self {
                input: Mutex::new(Some(stdin)),
                control,
                exited: (Mutex::new(false), Condvar::new()),
                stderr: tail,
                stopping: std::sync::atomic::AtomicBool::new(false),
            }),
            stdout,
        )
    }

    fn has_exited(&self) -> bool {
        *lock(&self.exited.0)
    }

    /// Write one line; a closed input belongs to an agent that stopped, which its exit reports.
    fn write(&self, message: &Value) {
        if self.has_exited() {
            return;
        }
        if let Some(w) = lock(&self.input).as_mut() {
            if let Err(e) = w
                .write_all(format!("{message}\n").as_bytes())
                .and_then(|()| w.flush())
            {
                if e.kind() != std::io::ErrorKind::BrokenPipe {
                    eprintln!("ns ui: writing to the agent failed: {e}");
                }
            }
        }
    }

    fn write_text(&self, text: &str) {
        if let Some(w) = lock(&self.input).as_mut() {
            if let Err(e) = w.write_all(text.as_bytes()).and_then(|()| w.flush()) {
                if e.kind() != std::io::ErrorKind::BrokenPipe {
                    eprintln!("ns ui: writing to the agent failed: {e}");
                }
            }
        }
    }

    fn wait_exit(&self, within: Duration) -> bool {
        let (m, cv) = &self.exited;
        let guard = lock(m);
        let (g, _) = cv
            .wait_timeout_while(guard, within, |done| !*done)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *g
    }

    /// Close its input, then ask it to stop, then end it, each after a grace.
    fn stop(&self) {
        if self.has_exited() {
            return;
        }
        self.stopping
            .store(true, std::sync::atomic::Ordering::SeqCst);
        lock(&self.input).take();
        if self.wait_exit(STOP_GRACE) {
            return;
        }
        self.control.terminate();
        if !self.wait_exit(STOP_GRACE) {
            self.control.kill();
            self.wait_exit(STOP_GRACE);
        }
    }

    /// Read every line of the output with `on_line`, then report the exit.
    fn run(
        self: &Arc<Self>,
        stdout: Box<dyn Read + Send>,
        hooks: &Arc<Hooks>,
        on_line: impl Fn(&str) + Send + 'static,
        on_exit: impl FnOnce() + Send + 'static,
    ) {
        let me = Arc::clone(self);
        let hooks = Arc::clone(hooks);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(l) => on_line(&l),
                    Err(e) => {
                        (hooks.event)(Event::Error(format!(
                            "reading the agent's output failed: {e}"
                        )));
                        break;
                    }
                }
            }
            // An agent the app stopped ended as asked, whatever code that leaves.
            let code = me
                .control
                .wait()
                .filter(|_| !me.stopping.load(std::sync::atomic::Ordering::SeqCst));
            on_exit();
            *lock(&me.exited.0) = true;
            me.exited.1.notify_all();
            let detail = lock(&me.stderr).trim().to_owned();
            (hooks.exit)(code, detail);
        });
    }
}

/// Start `host`'s agent for a session, through the connector the host registered.
///
/// # Errors
/// The host holds no conversation with the app, or its CLI cannot start.
pub fn launch(
    host: &str,
    spawner: &Spawner,
    l: Launch,
    hooks: &Arc<Hooks>,
) -> Result<Arc<dyn Agent>, String> {
    let Some(connector) = crate::host_registry::chat(host) else {
        return Err(crate::host_registry::chat_unavailable(host)
            .unwrap_or_else(|| format!("chat on {host} is not available")));
    };
    connector(spawner, l, hooks)
}

/// The connectors of the hosts the plugin ships, by host name.
#[must_use]
pub fn shipped() -> Vec<(&'static str, crate::host_registry::ChatLauncher)> {
    vec![
        (
            "claude",
            Arc::new(|spawner, l, hooks| Claude::launch(spawner, &l, hooks)),
        ),
        (
            "codex",
            Arc::new(|spawner, l, hooks| Codex::launch(spawner, l, hooks)),
        ),
        (
            "cursor",
            Arc::new(|spawner, l, hooks| AcpAgent::launch(Host::Cursor, spawner, l, hooks)),
        ),
        (
            "antigravity",
            Arc::new(|spawner, l, hooks| AcpAgent::launch(Host::Antigravity, spawner, l, hooks)),
        ),
    ]
}

fn with_env(l: &Launch, extra: &[(String, String)]) -> Vec<(String, String)> {
    l.env.iter().chain(extra).cloned().collect()
}

struct Claude {
    proc: Arc<Proc>,
}

impl Claude {
    fn launch(spawner: &Spawner, l: &Launch, hooks: &Arc<Hooks>) -> Result<Arc<dyn Agent>, String> {
        let args = claude::arguments(&claude::Launch {
            server: &l.server,
            mcp_url: &l.mcp_url,
            token: &l.token,
            permission_tool: &l.permission_tool,
            wait_ms: l.wait_ms,
            instructions: &l.instructions,
            model: l.model.as_deref(),
            effort: l.effort.as_deref(),
            resume: l.resume.as_deref(),
            add_dirs: &l
                .read_dirs
                .iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>(),
        });
        let env = with_env(
            l,
            &[(claude::TOOL_IDLE_ENV.to_owned(), l.wait_ms.to_string())],
        );
        let (proc, stdout) = Proc::new(spawner(&l.command, &args, &l.cwd, &env)?);
        let h = Arc::clone(hooks);
        proc.run(
            stdout,
            hooks,
            move |line| {
                let (id, events) = claude::parse_line(line);
                if let Some(id) = id {
                    (h.host_session)(id);
                }
                for e in events {
                    (h.event)(e);
                }
            },
            || {},
        );
        Ok(Arc::new(Self { proc }))
    }
}

impl Agent for Claude {
    fn send(&self, message: &Outgoing) {
        self.proc.write_text(&claude::user_message(message));
    }

    /// Claude Code reads its input as a stream: a message written while a turn runs joins it.
    fn redirects(&self) -> bool {
        true
    }

    fn stop(&self) {
        self.proc.stop();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    Initialize,
    Thread,
    Turn,
    Interrupt,
    Compact,
}

#[derive(Default)]
struct CodexState {
    next: u64,
    thread: Option<String>,
    /// The turn that is running, once Codex has named it.
    turn: Option<String>,
    turn_open: bool,
    queue: VecDeque<Outgoing>,
    pending: BTreeMap<u64, Option<Asked>>,
}

struct Codex {
    proc: Arc<Proc>,
    state: Arc<Mutex<CodexState>>,
    /// The effort each turn carries.
    effort: Option<String>,
}

impl Codex {
    fn launch(spawner: &Spawner, l: Launch, hooks: &Arc<Hooks>) -> Result<Arc<dyn Agent>, String> {
        let env = with_env(&l, &[(codex::TOKEN_ENV.to_owned(), l.token.clone())]);
        let (proc, stdout) = Proc::new(spawner(&l.command, &codex::arguments(), &l.cwd, &env)?);
        let state = Arc::new(Mutex::new(CodexState {
            next: 1,
            ..CodexState::default()
        }));
        let me = Arc::new(Self {
            proc: Arc::clone(&proc),
            state: Arc::clone(&state),
            effort: l.effort.clone(),
        });
        // The first request is on its way before anything Codex says is read.
        let id = me.next_id(Asked::Initialize);
        me.proc.write(&codex::initialize(id));
        let (driver, h) = (Arc::clone(&me), Arc::clone(hooks));
        proc.run(
            stdout,
            hooks,
            move |line| driver.on_line(line, &l, &h),
            || {},
        );
        Ok(me)
    }

    fn next_id(&self, kind: Asked) -> u64 {
        let mut s = lock(&self.state);
        let id = s.next;
        s.next += 1;
        s.pending.insert(id, Some(kind));
        id
    }

    fn flush(&self) {
        let (id, thread, message) = {
            let mut s = lock(&self.state);
            if s.turn_open || s.thread.is_none() {
                return;
            }
            let Some(message) = s.queue.pop_front() else {
                return;
            };
            s.turn_open = true;
            let id = s.next;
            s.next += 1;
            s.pending.insert(id, Some(Asked::Turn));
            (id, s.thread.clone().unwrap_or_default(), message)
        };
        self.proc
            .write(&codex::turn(id, &thread, &message, self.effort.as_deref()));
    }

    fn on_line(self: &Arc<Self>, line: &str, l: &Launch, hooks: &Arc<Hooks>) {
        let parsed = codex::parse_line(line, &l.server);
        if let Some(id) = parsed.host_session_id {
            (hooks.host_session)(id);
        }
        if let Some(turn) = parsed.turn_id {
            lock(&self.state).turn = Some(turn.clone());
            // The conversation keeps the host's name for the turn, so a rewind can fork through it.
            (hooks.event)(Event::HostTurn(turn));
        }
        for e in parsed.events {
            let ended = matches!(e, Event::TurnEnd { .. });
            if ended {
                // The turn is over before anyone hears it: a message sent on hearing it starts
                // the next turn, and is not held behind this one.
                let mut s = lock(&self.state);
                s.turn_open = false;
                s.turn = None;
            }
            (hooks.event)(e);
            if ended {
                self.flush();
            }
        }
        if let Some((id, outcome)) = parsed.response {
            self.on_response(id, outcome, l, hooks);
        }
        if let Some(ask) = parsed.ask {
            if ask.own_catalog_call {
                self.proc.write(&ask.reply_for(&Answer::Allow(None)));
            } else {
                let (proc, h) = (Arc::clone(&self.proc), Arc::clone(hooks));
                std::thread::spawn(move || {
                    let answer = (h.ask)(ask.tool.clone(), ask.input.clone());
                    proc.write(&ask.reply_for(&answer));
                });
            }
        }
        if let Some(id) = parsed.unsupported {
            self.proc.write(&json!({ "id": id, "error": { "code": METHOD_NOT_FOUND, "message": "nightshift does not handle this Codex request" } }));
            (hooks.event)(Event::Error(
                "Codex asked for something this app does not handle yet".into(),
            ));
        }
    }

    fn on_response(
        &self,
        id: u64,
        outcome: Result<Option<String>, String>,
        l: &Launch,
        hooks: &Arc<Hooks>,
    ) {
        let Some(kind) = lock(&self.state).pending.remove(&id).flatten() else {
            return;
        };
        match (kind, outcome) {
            (Asked::Turn, Err(e)) => {
                (hooks.event)(Event::Error(e));
                lock(&self.state).turn_open = false;
                self.flush();
            }
            // The message that asked for the interrupt is first in line: it goes when the turn ends.
            (Asked::Interrupt, Err(e)) => (hooks.event)(Event::Error(format!(
                "Codex could not interrupt the turn ({e}); the message goes when the turn ends"
            ))),
            (Asked::Compact, Err(e)) => (hooks.event)(Event::Error(format!(
                "Codex could not compact the conversation ({e})"
            ))),
            (_, Err(e)) => (hooks.event)(Event::Error(e)),
            (Asked::Initialize, Ok(_)) => {
                self.proc.write(&codex::initialized());
                let tid = self.next_id(Asked::Thread);
                let cwd = l.cwd.to_string_lossy();
                self.proc.write(&codex::thread(
                    tid,
                    &codex::Thread {
                        cwd: &cwd,
                        model: l.model.as_deref(),
                        resume: l.resume.as_deref(),
                        fork_through: l.fork.as_deref(),
                        mcp_url: &l.mcp_url,
                        server: &l.server,
                        instructions: &l.instructions,
                    },
                ));
            }
            (Asked::Thread, Ok(Some(thread))) => {
                lock(&self.state).thread = Some(thread.clone());
                (hooks.host_session)(thread);
                self.flush();
            }
            (Asked::Thread, Ok(None)) => (hooks.event)(Event::Error(
                "Codex started a conversation without an id".into(),
            )),
            (Asked::Turn | Asked::Interrupt | Asked::Compact, Ok(_)) => {}
        }
    }
}

impl Agent for Codex {
    fn send(&self, message: &Outgoing) {
        lock(&self.state).queue.push_back(message.clone());
        self.flush();
    }

    /// A running turn can be interrupted once Codex has named it.
    fn redirects(&self) -> bool {
        let s = lock(&self.state);
        s.turn_open && s.turn.is_some() && s.thread.is_some()
    }

    /// Ask Codex to interrupt the running turn; the message is first in line for the next one,
    /// whether the interrupt works or not.
    fn redirect(&self, message: &Outgoing) {
        let asked = {
            let mut s = lock(&self.state);
            s.queue.push_front(message.clone());
            match (s.turn_open, s.thread.clone(), s.turn.clone()) {
                (true, Some(thread), Some(turn)) => {
                    let id = s.next;
                    s.next += 1;
                    s.pending.insert(id, Some(Asked::Interrupt));
                    Some(codex::interrupt(id, &thread, &turn))
                }
                _ => None,
            }
        };
        match asked {
            Some(request) => self.proc.write(&request),
            None => self.flush(),
        }
    }

    /// Codex compacts a conversation on its own request, once the conversation has an id.
    fn compact(&self) -> bool {
        let asked = {
            let mut s = lock(&self.state);
            s.thread.clone().map(|thread| {
                let id = s.next;
                s.next += 1;
                s.pending.insert(id, Some(Asked::Compact));
                codex::compact(id, &thread)
            })
        };
        match asked {
            Some(request) => {
                self.proc.write(&request);
                true
            }
            None => false,
        }
    }

    fn stop(&self) {
        self.proc.stop();
    }
}

#[derive(Default)]
struct AcpState {
    next: u64,
    session: Option<String>,
    open: bool,
    busy: bool,
    introduced: bool,
    turn_text: String,
    queue: VecDeque<Outgoing>,
    pending: BTreeMap<u64, Sender<Result<Value, String>>>,
}

struct AcpAgent {
    /// This agent, for the turns a send starts on their own threads.
    me: std::sync::Weak<AcpAgent>,
    host: Host,
    proc: Arc<Proc>,
    state: Arc<Mutex<AcpState>>,
    /// The agent said, opening the conversation, that its prompts take image blocks.
    takes_images: std::sync::atomic::AtomicBool,
    launch: Launch,
    hooks: Arc<Hooks>,
}

impl AcpAgent {
    fn launch(
        host: Host,
        spawner: &Spawner,
        l: Launch,
        hooks: &Arc<Hooks>,
    ) -> Result<Arc<dyn Agent>, String> {
        let key = l
            .env
            .iter()
            .any(|(k, v)| k == acp::GEMINI_KEY_ENV && !v.is_empty());
        let (proc, stdout) = Proc::new(spawner(
            &l.command,
            &acp::arguments(host, key),
            &l.cwd,
            &l.env,
        )?);
        let me = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            host,
            proc: Arc::clone(&proc),
            state: Arc::new(Mutex::new(AcpState {
                next: 1,
                ..AcpState::default()
            })),
            takes_images: std::sync::atomic::AtomicBool::new(false),
            launch: l,
            hooks: Arc::clone(hooks),
        });
        let (reader, closer) = (Arc::clone(&me), Arc::clone(&me));
        proc.run(
            stdout,
            hooks,
            move |line| reader.on_line(line),
            move || {
                // Whatever waits on a reply hears that the agent stopped.
                lock(&closer.state).pending.clear();
            },
        );
        let opener = Arc::clone(&me);
        std::thread::spawn(move || opener.handshake());
        Ok(me)
    }

    /// The saved Gemini key never reaches the screen in what the agent says back.
    fn redact(&self, text: &str) -> String {
        self.launch
            .env
            .iter()
            .find(|(k, v)| k == acp::GEMINI_KEY_ENV && !v.is_empty())
            .map_or_else(
                || text.to_owned(),
                |(_, key)| text.replace(key.as_str(), "[redacted]"),
            )
    }

    fn request(&self, method: &str, params: &Value) -> Receiver<Result<Value, String>> {
        let (tx, rx) = mpsc::channel();
        let id = {
            let mut s = lock(&self.state);
            let id = s.next;
            s.next += 1;
            s.pending.insert(id, tx);
            id
        };
        self.proc.write(&acp::request(id, method, params));
        rx
    }

    fn call(&self, method: &str, params: &Value) -> Result<Value, String> {
        let rx = self.request(method, params);
        let got = if self.host == Host::Antigravity {
            rx.recv_timeout(ACP_HANDSHAKE)
                .map_err(|_| format!("{method} timed out"))
        } else {
            rx.recv().map_err(|_| "the agent stopped".to_owned())
        };
        got?.map_err(|e| self.redact(&e))
    }

    fn handshake(self: &Arc<Self>) {
        let l = &self.launch;
        let cwd = l.cwd.to_string_lossy();
        let opened = (|| -> Result<String, String> {
            let initialized = self.call("initialize", &acp::initialize_params(self.host))?;
            self.takes_images.store(
                acp::takes_images(&initialized),
                std::sync::atomic::Ordering::SeqCst,
            );
            let params = acp::session_params(
                self.host,
                &cwd,
                &l.server,
                &l.mcp_url,
                &l.token,
                l.resume.as_deref(),
                &l.instructions,
            );
            let reply = self.call(acp::open_method(self.host, l.resume.is_some()), &params)?;
            let id = match self.host {
                Host::Cursor => l.resume.clone().or_else(|| acp::session_id(&reply)),
                Host::Antigravity => acp::session_id(&reply),
            };
            id.ok_or_else(|| format!("{} did not name the conversation", self.name()))
        })();
        match opened {
            Ok(id) => {
                lock(&self.state).session = Some(id.clone());
                (self.hooks.host_session)(id.clone());
                if let Some(model) = &l.model {
                    if let Err(e) = self.call(
                        "session/set_model",
                        &json!({ "sessionId": id, "modelId": model }),
                    ) {
                        (self.hooks.event)(Event::Error(format!(
                            "{} kept its current model, not {model}: {e}",
                            self.name()
                        )));
                    }
                }
                lock(&self.state).open = true;
                self.pump();
            }
            Err(e) if !self.proc.has_exited() => {
                (self.hooks.event)(Event::Error(format!(
                    "{} could not start: {e}",
                    self.name()
                )));
                match self.host {
                    Host::Cursor => (self.hooks.event)(Event::State(State::Ended)),
                    Host::Antigravity => self.proc.control.terminate(),
                }
            }
            Err(_) => {}
        }
    }

    fn name(&self) -> &'static str {
        if self.host == Host::Cursor {
            "Cursor"
        } else {
            "Antigravity"
        }
    }

    fn pump(self: &Arc<Self>) {
        let (session, spoken, images) = {
            let mut s = lock(&self.state);
            if s.busy || !s.open || self.proc.has_exited() {
                return;
            }
            let Some(message) = s.queue.pop_front() else {
                return;
            };
            let Some(session) = s.session.clone() else {
                return;
            };
            // An agent that takes no image blocks reads each image from its path, which its words name.
            let message = if self.takes_images.load(std::sync::atomic::Ordering::SeqCst) {
                message
            } else {
                message.by_path()
            };
            let images: Vec<(String, String)> = message
                .images()
                .filter_map(|g| Some((g.attachment.media_type.clone(), g.data.clone()?)))
                .collect();
            let text = message.words();
            s.busy = true;
            s.turn_text.clear();
            let lead = self.host == Host::Cursor && !s.introduced && self.launch.resume.is_none();
            s.introduced = true;
            (
                session,
                if lead {
                    acp::with_instructions(&text, &self.launch.instructions)
                } else {
                    text
                },
                images,
            )
        };
        let images: Vec<(&str, &str)> = images
            .iter()
            .map(|(media, data)| (media.as_str(), data.as_str()))
            .collect();
        let params = acp::prompt_params(&session, &spoken, &images);
        if self.host == Host::Antigravity {
            // Antigravity's reply to the prompt names its stop reason; the line reader ends the turn.
            let mut s = lock(&self.state);
            let id = s.next;
            s.next += 1;
            drop(s);
            self.proc
                .write(&acp::request(id, "session/prompt", &params));
            return;
        }
        (self.hooks.event)(Event::State(State::Working));
        let me = Arc::clone(self);
        let rx = self.request("session/prompt", &params);
        std::thread::spawn(move || {
            let got = rx.recv();
            if me.proc.has_exited() {
                return;
            }
            let text = lock(&me.state).turn_text.clone();
            match got {
                Ok(Ok(result)) => {
                    let reason = result
                        .get("stopReason")
                        .and_then(Value::as_str)
                        .unwrap_or("end_turn")
                        .to_owned();
                    for e in acp::turn_end(me.host, &reason, &text) {
                        (me.hooks.event)(e);
                    }
                }
                Ok(Err(e)) => {
                    (me.hooks.event)(Event::Error(e));
                    (me.hooks.event)(Event::TurnEnd {
                        is_error: true,
                        text,
                    });
                    (me.hooks.event)(Event::State(State::Idle));
                }
                Err(_) => return,
            }
            lock(&me.state).busy = false;
            me.pump();
        });
    }

    fn on_line(self: &Arc<Self>, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        let Ok(data) = serde_json::from_str::<Value>(line)
            .map_err(drop)
            .and_then(|v| if v.is_object() { Ok(v) } else { Err(()) })
        else {
            (self.hooks.event)(Event::Error(format!(
                "the agent printed a line that is not JSON: {}",
                line.chars().take(200).collect::<String>()
            )));
            return;
        };
        let id = data
            .get("id")
            .filter(|i| i.is_number() || i.is_string())
            .cloned();
        let method = data.get("method").and_then(Value::as_str);
        match (method, id) {
            (Some(method), Some(id)) => {
                let (me, method, params) = (
                    Arc::clone(self),
                    method.to_owned(),
                    data.get("params").cloned().unwrap_or(Value::Null),
                );
                std::thread::spawn(move || me.answer_request(&id, &method, &params));
            }
            (_, Some(id)) => self.on_reply(&id, &data),
            (Some("session/update"), None) => self.on_update(&data),
            _ => {}
        }
    }

    /// Hands a reply to the request that waits on it; a reply nothing waits on goes to the
    /// host's own handling, where it has one.
    fn on_reply(self: &Arc<Self>, id: &Value, data: &Value) {
        let number = id
            .as_u64()
            .or_else(|| id.as_str().and_then(|s| s.parse().ok()));
        let waiter = number.and_then(|n| lock(&self.state).pending.remove(&n));
        let outcome = match data.get("error") {
            Some(e) => Err(e
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("the agent rejected the request")
                .to_owned()),
            None => Ok(data.get("result").cloned().unwrap_or(Value::Null)),
        };
        if let Some(w) = waiter {
            // The waiter may have given up on a reply that came too late.
            if w.send(outcome).is_err() {
                eprintln!(
                    "ns ui: a reply from {} came after its request gave up",
                    self.name()
                );
            }
            return;
        }
        if self.host == Host::Antigravity {
            self.antigravity_reply(data, outcome);
        }
    }

    /// Publishes the events of a session update, keeping the text of the turn as it grows.
    fn on_update(&self, data: &Value) {
        if self.host == Host::Cursor && !lock(&self.state).open {
            return;
        }
        for e in acp::update_events(self.host, data.get("params").unwrap_or(&Value::Null)) {
            if let Event::TextDelta(t) = &e {
                lock(&self.state).turn_text.push_str(t);
            }
            (self.hooks.event)(e);
        }
    }

    /// A reply with no waiter: Antigravity's answer to a prompt, which ends the turn.
    fn antigravity_reply(self: &Arc<Self>, data: &Value, outcome: Result<Value, String>) {
        let busy = lock(&self.state).busy;
        let text = std::mem::take(&mut lock(&self.state).turn_text);
        match outcome {
            Err(e) if busy => {
                (self.hooks.event)(Event::Error(self.redact(&e)));
                (self.hooks.event)(Event::TurnEnd {
                    is_error: true,
                    text: String::new(),
                });
                (self.hooks.event)(Event::State(State::Idle));
            }
            Ok(_) => {
                let Some(reason) = data.pointer("/result/stopReason").and_then(Value::as_str)
                else {
                    return;
                };
                for e in acp::turn_end(Host::Antigravity, reason, &text) {
                    (self.hooks.event)(e);
                }
            }
            Err(_) => return,
        }
        lock(&self.state).busy = false;
        self.pump();
    }

    fn ask(&self, tool: String, input: Value) -> Answer {
        (self.hooks.ask)(tool, input)
    }

    fn answer_request(&self, id: &Value, method: &str, params: &Value) {
        let server = &self.launch.server;
        let result = match (self.host, method) {
            (_, "session/request_permission") => acp::permission(self.host, params).map(|p| {
                let tools: Vec<&str> = self
                    .launch
                    .catalog_tools
                    .iter()
                    .map(String::as_str)
                    .collect();
                let allow = if self.host == Host::Cursor
                    && acp::own_catalog_tool(&p.tool, server, &tools)
                {
                    true
                } else {
                    matches!(self.ask(p.tool.clone(), p.input.clone()), Answer::Allow(_))
                };
                acp::permission_reply(self.host, &p.options, allow)
            }),
            (Host::Cursor, acp::ASK_QUESTION_METHOD) => acp::cursor_questions(params).map(|qs| {
                let (tool, input) = acp::cursor_ask(&qs);
                acp::cursor_answers(&qs, &self.ask(tool, input))
            }),
            (Host::Antigravity, "elicitation/create") => {
                let (tool, input) = acp::form_ask(params);
                Some(acp::form_reply(params, &self.ask(tool, input)))
            }
            _ => {
                self.proc.write(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": METHOD_NOT_FOUND, "message": format!("nightshift does not handle {method}") } }));
                return;
            }
        };
        let body = result.unwrap_or_else(|| json!({ "outcome": { "outcome": "cancelled" } }));
        self.proc
            .write(&json!({ "jsonrpc": "2.0", "id": id, "result": body }));
    }
}

impl Agent for AcpAgent {
    fn send(&self, message: &Outgoing) {
        if self.proc.has_exited() {
            return;
        }
        lock(&self.state).queue.push_back(message.clone());
        if let Some(me) = self.me.upgrade() {
            me.pump();
        }
    }

    fn stop(&self) {
        if self.proc.has_exited() {
            return;
        }
        let (session, busy) = {
            let s = lock(&self.state);
            (s.session.clone(), s.busy)
        };
        if let Some(id) = session {
            if busy {
                self.proc.write(&acp::notification(
                    "session/cancel",
                    &json!({ "sessionId": id }),
                ));
            }
            if self.host == Host::Antigravity {
                let n = {
                    let mut s = lock(&self.state);
                    s.next += 1;
                    s.next - 1
                };
                self.proc.write(&acp::request(
                    n,
                    "session/close",
                    &json!({ "sessionId": id }),
                ));
            }
        }
        self.proc.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, PipeWriter, Write};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use serde_json::{json, Value};

    use super::{launch, Control, Hooks, Launch, Outgoing, Pipes, Spawner};
    use nightshift_domain::chat::{Answer, ContextReport, Event, State};

    /// A recorded agent: the test writes what it prints and reads what the connector sends it.
    struct Fake {
        out: Mutex<Option<PipeWriter>>,
    }

    /// The fake's handle: stopping it ends what it prints.
    struct Handle(Arc<Fake>);

    impl Control for Handle {
        fn terminate(&self) {
            self.0.out.lock().unwrap().take();
        }
        fn kill(&self) {
            self.0.out.lock().unwrap().take();
        }
        fn wait(&self) -> Option<i32> {
            Some(0)
        }
    }

    /// The command, arguments and environment the fake was started with.
    type Started = Option<(String, Vec<String>, Vec<(String, String)>)>;

    struct Played {
        fake: Arc<Fake>,
        sent: Arc<Mutex<Vec<Value>>>,
        started: Arc<Mutex<Started>>,
        events: Arc<Mutex<Vec<Event>>>,
        hosts: Arc<Mutex<Vec<String>>>,
        exited: Arc<Mutex<bool>>,
    }

    impl Played {
        fn print(&self, lines: &str) {
            let mut out = self.fake.out.lock().unwrap();
            let w = out.as_mut().unwrap();
            w.write_all(lines.as_bytes()).unwrap();
            w.flush().unwrap();
        }
        fn end(&self) {
            self.fake.out.lock().unwrap().take();
        }
        fn wait_for(&self, done: impl Fn(&Played) -> bool) {
            for _ in 0..500 {
                if done(self) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!(
                "the agent never got there: sent {:?}, events {:?}",
                self.sent.lock().unwrap(),
                self.events.lock().unwrap()
            );
        }
        fn methods(&self) -> Vec<String> {
            self.sent
                .lock()
                .unwrap()
                .iter()
                .filter_map(|m| m.get("method").and_then(Value::as_str).map(str::to_owned))
                .collect()
        }
    }

    fn options() -> Launch {
        Launch {
            cwd: PathBuf::from("/work/project"),
            model: Some("gpt-test".into()),
            resume: None,
            fork: None,
            mcp_url: "http://127.0.0.1:4848/api/mcp/sessions/s1".into(),
            token: "secret-token".into(),
            server: "nightshift".into(),
            permission_tool: "permission".into(),
            catalog_tools: vec!["catalog".into(), "describe".into(), "execute".into()],
            wait_ms: 86_400_000,
            instructions: "Be helpful.".into(),
            env: vec![("CODEX_API_KEY".into(), "saved-key".into())],
            command: "agent-cli".into(),
            effort: None,
            read_dirs: Vec::new(),
        }
    }

    fn play(host: &str, l: Launch, answer: Answer) -> (Played, Arc<dyn super::Agent>) {
        let (agent_out, fake_out) = std::io::pipe().unwrap();
        let (to_agent_reader, to_agent) = std::io::pipe().unwrap();
        let fake = Arc::new(Fake {
            out: Mutex::new(Some(fake_out)),
        });
        let sent = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&sent);
        std::thread::spawn(move || {
            for line in BufReader::new(to_agent_reader)
                .lines()
                .map_while(Result::ok)
            {
                kept.lock()
                    .unwrap()
                    .push(serde_json::from_str(&line).unwrap_or(Value::String(line)));
            }
        });
        let started = Arc::new(Mutex::new(None));
        let (seen, ctl) = (Arc::clone(&started), Arc::clone(&fake));
        let parts = Mutex::new(Some((to_agent, agent_out)));
        let spawner: Spawner = Arc::new(move |command, args, _cwd, env| {
            *seen.lock().unwrap() = Some((command.to_owned(), args.to_vec(), env.to_vec()));
            let (stdin, stdout) = parts.lock().unwrap().take().unwrap();
            Ok(Pipes {
                stdin: Box::new(stdin),
                stdout: Box::new(stdout),
                stderr: Box::new(std::io::empty()),
                control: Box::new(Handle(Arc::clone(&ctl))),
            })
        });
        let (events, hosts, exited) = (
            Arc::new(Mutex::new(Vec::new())),
            Arc::new(Mutex::new(Vec::new())),
            Arc::new(Mutex::new(false)),
        );
        let (e, h, x) = (Arc::clone(&events), Arc::clone(&hosts), Arc::clone(&exited));
        let hooks = Arc::new(Hooks {
            event: Box::new(move |ev| e.lock().unwrap().push(ev)),
            host_session: Box::new(move |id| h.lock().unwrap().push(id)),
            exit: Box::new(move |_, _| *x.lock().unwrap() = true),
            ask: Box::new(move |_, _| answer.clone()),
        });
        let agent = launch(host, &spawner, l, &hooks).unwrap();
        (
            Played {
                fake,
                sent,
                started,
                events,
                hosts,
                exited,
            },
            agent,
        )
    }

    #[test]
    fn claude_replays_its_recorded_hello_and_sends_the_message_as_stream_json() {
        let (p, agent) = play("claude", options(), Answer::Allow(None));
        agent.send(&Outgoing::text(
            "Reply with exactly: hello from the recording",
        ));
        p.print(include_str!(
            "../../../../../app/fixtures/chat/claude-hello.jsonl"
        ));
        p.end();
        p.wait_for(|p| *p.exited.lock().unwrap());
        let hello = "hello from the recording".to_owned();
        assert_eq!(
            *p.events.lock().unwrap(),
            vec![
                Event::State(State::Working),
                Event::TextDelta(hello.clone()),
                Event::Message {
                    assistant: true,
                    text: hello.clone()
                },
                // The room the recorded turn took, as its result reports it.
                Event::Context {
                    report: ContextReport {
                        used: Some(49_602),
                        window: Some(1_000_000),
                        model: Some("claude-sonnet-5-5".into()),
                        parts: vec![("cache", 0), ("last-turn", 8), ("session-total", 49_602)],
                    },
                    settled: true,
                },
                Event::TurnEnd {
                    is_error: false,
                    text: hello
                },
                Event::State(State::Idle),
            ]
        );
        p.wait_for(|p| !p.sent.lock().unwrap().is_empty());
        assert_eq!(
            p.sent.lock().unwrap()[0],
            json!({ "type": "user", "message": { "role": "user", "content": "Reply with exactly: hello from the recording" } })
        );
        // The connector starts the CLI the session names, which is the host descriptor's.
        let (command, _, env) = p.started.lock().unwrap().clone().unwrap();
        assert_eq!(command, "agent-cli");
        assert!(env
            .iter()
            .any(|(k, v)| k == "CODEX_API_KEY" && v == "saved-key"));
    }

    #[test]
    fn codex_shakes_hands_starts_the_thread_and_replays_its_recorded_turn() {
        let (p, agent) = play("codex", options(), Answer::Allow(None));
        agent.send(&Outgoing::text(
            "Reply with exactly: hello from the recording",
        ));
        p.print(include_str!(
            "../../../../../app/fixtures/chat/codex-hello.jsonl"
        ));
        p.wait_for(|p| p.methods().len() >= 4);
        p.end();
        p.wait_for(|p| *p.exited.lock().unwrap());
        assert_eq!(
            p.methods(),
            ["initialize", "initialized", "thread/start", "turn/start"]
        );
        let sent = p.sent.lock().unwrap().clone();
        assert_eq!(
            sent[2]["params"]["config"]["mcp_servers"]["nightshift"]["bearer_token_env_var"],
            "NIGHTSHIFT_MCP_TOKEN"
        );
        assert_eq!(
            sent[3]["params"]["threadId"],
            "00000000-0000-7000-8000-000000000014"
        );
        assert!(!serde_json::to_string(&sent)
            .unwrap()
            .contains("secret-token"));
        let (_, _, env) = p.started.lock().unwrap().clone().unwrap();
        assert!(env
            .iter()
            .any(|(k, v)| k == "NIGHTSHIFT_MCP_TOKEN" && v == "secret-token"));
        assert!(p
            .hosts
            .lock()
            .unwrap()
            .contains(&"00000000-0000-7000-8000-000000000014".to_owned()));
        let hello = "hello from the recording".to_owned();
        assert_eq!(
            *p.events.lock().unwrap(),
            vec![
                // Codex's own name for the turn, kept so a rewind can fork through it.
                Event::HostTurn("turn-1".into()),
                Event::State(State::Working),
                Event::TextDelta(hello.clone()),
                Event::Message {
                    assistant: true,
                    text: hello
                },
                Event::TurnEnd {
                    is_error: false,
                    text: String::new()
                },
                Event::State(State::Idle),
            ]
        );
    }

    #[test]
    fn codex_compacts_on_its_own_request_once_the_conversation_has_an_id() {
        let (p, agent) = play("codex", options(), Answer::Allow(None));
        assert!(!agent.compact(), "there is no conversation to compact yet");
        agent.send(&Outgoing::text("hello"));
        p.print(&format!(
            "{}\n{}\n",
            json!({ "id": 1, "result": {} }),
            json!({ "id": 2, "result": { "thread": { "id": "t" } } })
        ));
        p.wait_for(|p| {
            p.sent
                .lock()
                .unwrap()
                .iter()
                .any(|m| m["method"] == "turn/start")
        });
        assert!(agent.compact());
        let asked = |p: &Played| {
            p.sent
                .lock()
                .unwrap()
                .iter()
                .find(|m| m["method"] == "thread/compact/start")
                .cloned()
        };
        p.wait_for(|p| asked(p).is_some());
        let request = asked(&p).expect("the request");
        assert_eq!(request["params"], json!({ "threadId": "t" }));
        // A refusal is said in the conversation, in words.
        p.print(&format!(
            "{}\n",
            json!({ "id": request["id"], "error": { "message": "nothing to compact" } })
        ));
        p.wait_for(|p| {
            p.events.lock().unwrap().iter().any(|e| {
                matches!(e, Event::Error(why) if why.contains("could not compact the conversation") && why.contains("nothing to compact"))
            })
        });
    }

    #[test]
    fn codex_puts_a_command_approval_to_the_person_and_sends_back_the_offered_decision() {
        let (p, agent) = play("codex", options(), Answer::Allow(None));
        agent.send(&Outgoing::text("write ping"));
        let approval = json!({ "id": 4, "method": "item/commandExecution/requestApproval", "params": { "command": "printf ping > ping.txt", "cwd": "/work/project" } });
        p.print(&format!(
            "{}\n{}\n{approval}\n",
            json!({ "id": 1, "result": {} }),
            json!({ "id": 2, "result": { "thread": { "id": "t" } } })
        ));
        p.wait_for(|p| {
            p.sent
                .lock()
                .unwrap()
                .iter()
                .any(|m| m.get("id") == Some(&json!(4)))
        });
        assert!(p
            .sent
            .lock()
            .unwrap()
            .contains(&json!({ "id": 4, "result": { "decision": "accept" } })));
        p.end();
    }

    /// A message carrying one image, sent inside the message when `data` is given, and one file.
    fn with_image(data: Option<&str>) -> Outgoing {
        use nightshift_domain::attachment::{Attachment, Delivery, Going, Kind};
        let upload = |name: &str, media: &str| Attachment {
            id: name.into(),
            kind: Kind::Upload,
            name: name.into(),
            media_type: media.into(),
            bytes: 3,
            path: format!("/app/attachments/s1/{name}"),
            record: None,
        };
        Outgoing {
            text: "what is in these?".into(),
            attachments: vec![
                Going {
                    attachment: upload("shot.png", "image/png"),
                    delivery: Delivery::Image,
                    data: data.map(str::to_owned),
                },
                Going {
                    attachment: upload("notes.txt", "text/plain"),
                    delivery: Delivery::Path,
                    data: None,
                },
            ],
        }
    }

    #[test]
    fn claude_gets_an_image_as_an_image_block_and_reads_the_attachments_folder() {
        let (p, agent) = play(
            "claude",
            Launch {
                read_dirs: vec![PathBuf::from("/app/attachments/s1")],
                ..options()
            },
            Answer::Allow(None),
        );
        agent.send(&with_image(Some("iVBO")));
        p.wait_for(|p| !p.sent.lock().unwrap().is_empty());
        let content = p.sent.lock().unwrap()[0]["message"]["content"].clone();
        assert_eq!(
            content[1],
            json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "iVBO" } })
        );
        let words = content[0]["text"].as_str().unwrap();
        assert!(words.contains("notes.txt (file): /app/attachments/s1/notes.txt"));
        let (_, args, _) = p.started.lock().unwrap().clone().unwrap();
        let at = args.iter().position(|a| a == "--add-dir").unwrap();
        assert_eq!(args[at + 1], "/app/attachments/s1");
        p.end();
    }

    #[test]
    fn codex_gets_an_image_as_a_local_image_it_reads_from_its_path() {
        let (p, agent) = play("codex", options(), Answer::Allow(None));
        agent.send(&with_image(None));
        p.print(include_str!(
            "../../../../../app/fixtures/chat/codex-hello.jsonl"
        ));
        p.wait_for(|p| p.methods().contains(&"turn/start".to_owned()));
        let turn = p
            .sent
            .lock()
            .unwrap()
            .iter()
            .find(|m| m["method"] == "turn/start")
            .cloned()
            .unwrap();
        assert_eq!(
            turn["params"]["input"][1],
            json!({ "type": "localImage", "path": "/app/attachments/s1/shot.png" })
        );
        assert!(turn["params"]["input"][0]["text"]
            .as_str()
            .unwrap()
            .contains("shot.png (image, shown in this message)"));
        p.end();
    }

    /// The first prompt Cursor is sent, after an opening whose `initialize` reply is `initialized`.
    fn cursor_prompt(initialized: &Value, message: &Outgoing) -> Value {
        let (p, agent) = play(
            "cursor",
            Launch {
                model: None,
                ..options()
            },
            Answer::Allow(None),
        );
        agent.send(message);
        p.wait_for(|p| p.methods().contains(&"initialize".to_owned()));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 1, "result": initialized })
        ));
        p.wait_for(|p| p.methods().contains(&"session/new".to_owned()));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessionId": "sess-1" } })
        ));
        p.wait_for(|p| p.methods().contains(&"session/prompt".to_owned()));
        let prompt = p
            .sent
            .lock()
            .unwrap()
            .iter()
            .find(|m| m["method"] == "session/prompt")
            .cloned()
            .unwrap();
        p.end();
        prompt["params"]["prompt"].clone()
    }

    #[test]
    fn an_acp_agent_gets_image_blocks_only_when_it_says_its_prompts_take_them() {
        let message = with_image(Some("iVBO"));
        let taking = json!({ "protocolVersion": 1, "agentCapabilities": { "promptCapabilities": { "image": true } } });
        assert_eq!(
            cursor_prompt(&taking, &message)[1],
            json!({ "type": "image", "mimeType": "image/png", "data": "iVBO" })
        );
        // Silent on images is no images: the agent reads the picture from the path its words name.
        let silent = cursor_prompt(&json!({ "protocolVersion": 1 }), &message);
        assert_eq!(silent.as_array().unwrap().len(), 1);
        assert!(silent[0]["text"]
            .as_str()
            .unwrap()
            .contains("shot.png (file): /app/attachments/s1/shot.png"));
    }

    #[test]
    fn cursor_opens_its_session_leads_the_first_prompt_and_answers_a_permission() {
        let (p, agent) = play(
            "cursor",
            Launch {
                model: None,
                ..options()
            },
            Answer::Allow(None),
        );
        agent.send(&Outgoing::text("search for the pear"));
        p.wait_for(|p| p.methods().contains(&"initialize".to_owned()));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 1, "result": { "protocolVersion": 1 } })
        ));
        p.wait_for(|p| p.methods().contains(&"session/new".to_owned()));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessionId": "sess-pear" } })
        ));
        p.wait_for(|p| p.methods().contains(&"session/prompt".to_owned()));
        let prompt = p
            .sent
            .lock()
            .unwrap()
            .iter()
            .find(|m| m["method"] == "session/prompt")
            .cloned()
            .unwrap();
        assert_eq!(
            prompt["params"]["prompt"][0]["text"],
            "Be helpful.\n\nsearch for the pear"
        );
        p.print(include_str!(
            "../../../../../app/fixtures/chat/cursor-pear.jsonl"
        ));
        p.wait_for(|p| {
            p.sent
                .lock()
                .unwrap()
                .iter()
                .any(|m| m.get("id") == Some(&json!(7)))
        });
        assert!(p
            .sent
            .lock()
            .unwrap()
            .iter()
            .any(|m| m["id"] == 7 && m["result"]["outcome"]["optionId"] == "allow-once"));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 3, "result": { "stopReason": "end_turn" } })
        ));
        p.wait_for(|p| {
            p.events
                .lock()
                .unwrap()
                .contains(&Event::State(State::Idle))
        });
        let events = p.events.lock().unwrap().clone();
        assert!(events.contains(&Event::Message {
            assistant: true,
            text: "I'll search for that exact term now.pear".into()
        }));
        assert!(events.contains(&Event::TurnEnd {
            is_error: false,
            text: "I'll search for that exact term now.pear".into()
        }));
        assert_eq!(*p.hosts.lock().unwrap(), ["sess-pear"]);
        p.end();
    }

    #[test]
    fn antigravity_resumes_its_session_and_ends_the_turn_on_the_prompts_stop_reason() {
        let l = Launch {
            model: None,
            resume: Some("11111111-1111-4111-8111-111111111111".into()),
            env: vec![("GEMINI_API_KEY".into(), "gk".into())],
            ..options()
        };
        let (p, agent) = play("antigravity", l, Answer::Allow(None));
        agent.send(&Outgoing::text("say hello"));
        p.wait_for(|p| p.methods().contains(&"initialize".to_owned()));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 1, "result": {} })
        ));
        p.wait_for(|p| p.methods().contains(&"session/resume".to_owned()));
        let resumed = p
            .sent
            .lock()
            .unwrap()
            .iter()
            .find(|m| m["method"] == "session/resume")
            .cloned()
            .unwrap();
        assert_eq!(
            resumed["params"]["_meta"]["antigravity"]["systemPrompt"]["append"],
            "Be helpful."
        );
        p.print(&format!("{}\n", json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessionId": "11111111-1111-4111-8111-111111111111" } })));
        p.wait_for(|p| p.methods().contains(&"session/prompt".to_owned()));
        p.print(include_str!(
            "../../../../../app/fixtures/chat/antigravity-hello.jsonl"
        ));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 3, "result": { "stopReason": "end_turn" } })
        ));
        p.wait_for(|p| {
            p.events
                .lock()
                .unwrap()
                .contains(&Event::State(State::Idle))
        });
        assert!(p.events.lock().unwrap().contains(&Event::Message {
            assistant: true,
            text: "hello from the recording".into()
        }));
        let (_, args, _) = p.started.lock().unwrap().clone().unwrap();
        assert_eq!(args[0], "--settings");
        p.end();
    }
}
