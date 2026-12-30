//! Each agent's way of running a conversation: Claude Code's stream-json, Codex's app-server, and
//! the Agent Client Protocol of Cursor and Antigravity. A connector starts the person's own CLI,
//! turns what it prints into the session's events, asks the person what it asks, and stops it.
//! It reaches the process only through [`Pipes`], so a test plays a recorded agent the same way.
//! Each host registers its connector in [`shipped`]; the session asks the host registry for it.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::Value;

pub use crate::crew::agent_process::{Control, Pipes};
use crate::host::chat_wire::acp::Host;
use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::{Answer, AskReason, Event};

mod acp_agent;
mod claude_agent;
mod codex_agent;
use acp_agent::AcpAgent;
use claude_agent::Claude;
use codex_agent::Codex;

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
    /// Whether `cwd` is a folder the app made for itself, with nothing of the person's in it.
    pub own_folder: bool,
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
    /// Where a connector that hands its agent the instructions as a file writes them.
    pub instructions_file: PathBuf,
    /// The environment of the session's connection: its settings and its key, and nothing of
    /// another connection.
    pub env: Vec<(String, String)>,
    /// Folders beside the working one the agent reads without asking: the one the conversation's
    /// attachments are kept in.
    pub read_dirs: Vec<PathBuf>,
    /// The access an agent no one answers works with; `None` when the person is there to ask.
    pub unattended: Option<nightshift_domain::scheduled::Access>,
}

/// What a connector tells the session.
pub struct Hooks {
    pub event: Box<dyn Fn(Event) + Send + Sync>,
    pub host_session: Box<dyn Fn(String) + Send + Sync>,
    /// The host no longer has the conversation it was asked to resume.
    pub gone: Box<dyn Fn() + Send + Sync>,
    /// The agent exited: its code, `None` for a signal, and the end of what it printed on error.
    pub exit: Box<dyn Fn(Option<i32>, String) + Send + Sync>,
    /// Ask the person, with the host's settings that make it ask when it names them; blocks until
    /// they answer.
    pub ask: Box<dyn Fn(String, Value, Option<AskReason>) -> Answer + Send + Sync>,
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
    /// End it; returns once it has exited.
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

/// The variables that bind a process to the conversation or the shift it was started from.
pub(super) fn session_marks() -> Vec<String> {
    crate::host::hosts::conversation_bindings()
        .into_iter()
        .chain(WORKER_MARKS.map(str::to_owned))
        .chain([crate::rules::owner_request::CHAT_ENV.to_owned()])
        .collect()
}

/// The person's own CLIs, from the computer's path. An agent starts without the bindings of the
/// conversation the app itself was started from, so it works in the folder its session names.
#[must_use]
pub fn system_spawner() -> Spawner {
    Arc::new(|command, args, cwd, env| {
        // Nor does it start as a shift's worker: the marks of a worker's lease stay behind, so a
        // chat that watches a shift never takes that shift's lease, whichever agent it moves to.
        let unset: Vec<String> = session_marks()
            .into_iter()
            .filter(|name| !env.iter().any(|(k, _)| k == name))
            .collect();
        crate::crew::agent_process::spawn(command, args, cwd, env, &unset)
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

    /// Stop an agent in the middle of a turn: `interrupt` asks it to end the turn, so it keeps what
    /// it has written so far in its own conversation and a later message can build on it. One that
    /// does not answer within a grace is stopped as any other.
    fn stop_turn(&self, interrupt: &Value) {
        self.stopping
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.write(interrupt);
        if !self.wait_exit(STOP_GRACE) {
            self.stop();
        }
    }

    /// The agent ended its turn; whether that is the app's own stop taking effect. Its input is
    /// then closed, so it exits, and the turn's close is the stop's and not one of its own.
    fn turn_stopped(&self) -> bool {
        let stopping = self.stopping.load(std::sync::atomic::Ordering::SeqCst);
        if stopping {
            lock(&self.input).take();
        }
        stopping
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

/// The connectors of the hosts the plugin ships, by host name, each with whether its agent waits
/// for a tool as long as the person takes: Claude Code already does for its permissions, and
/// Codex is given the time with its server. The others give a tool up on a clock of their own.
#[must_use]
pub fn shipped() -> Vec<(&'static str, crate::host_registry::ChatLauncher, bool)> {
    vec![
        (
            "claude",
            Arc::new(|spawner, l, hooks| Claude::launch(spawner, &l, hooks)),
            true,
        ),
        (
            "codex",
            Arc::new(|spawner, l, hooks| Codex::launch(spawner, l, hooks)),
            true,
        ),
        (
            "cursor",
            Arc::new(|spawner, l, hooks| AcpAgent::launch(Host::Cursor, spawner, l, hooks)),
            false,
        ),
        (
            "antigravity",
            Arc::new(|spawner, l, hooks| AcpAgent::launch(Host::Antigravity, spawner, l, hooks)),
            false,
        ),
    ]
}

fn with_env(l: &Launch, extra: &[(String, String)]) -> Vec<(String, String)> {
    l.env.iter().chain(extra).cloned().collect()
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
    use nightshift_domain::scheduled::Access;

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
        gone: Arc<Mutex<bool>>,
        /// The reason each request put to the person came with.
        reasons: Arc<Mutex<Vec<Option<super::AskReason>>>>,
    }

    impl Played {
        fn requests(&self, method: &str) -> Vec<Value> {
            let sent = self.sent.lock().unwrap();
            sent.iter()
                .filter(|m| m["method"] == method)
                .cloned()
                .collect()
        }

        fn reply(&self, id: u64) -> Option<Value> {
            let sent = self.sent.lock().unwrap();
            sent.iter()
                .find(|m| m["id"] == id && m.get("method").is_none())
                .cloned()
        }

        /// Codex's recorded turn, with its answer about the person's settings where it is asked.
        fn print_codex_hello(&self) {
            let recorded = include_str!("../../../../../app/fixtures/chat/codex-hello.jsonl");
            let (thread, turn) =
                recorded.split_at(recorded.find("{\"method\"").expect("a notification"));
            self.print(thread);
            self.told_access(1, &json!({}));
            self.wait_for(|p| p.requests("turn/start").len() == 1);
            self.print(turn);
        }

        /// Codex answers the `nth` question about its settings with `config`.
        fn told_access(&self, nth: usize, config: &Value) {
            self.wait_for(|p| p.requests("config/read").len() >= nth);
            let id = self.requests("config/read")[nth - 1]["id"].clone();
            self.print(&format!(
                "{}\n",
                json!({ "id": id, "result": { "config": config, "origins": {} } })
            ));
        }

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

    /// The session's MCP token, made at run time: a token written out reads as a real one to a
    /// scan.
    fn mcp_token() -> String {
        ["mcp", "session", "s1"].join("-")
    }

    fn options() -> Launch {
        Launch {
            cwd: PathBuf::from("/work/project"),
            own_folder: false,
            model: Some("gpt-test".into()),
            resume: None,
            fork: None,
            mcp_url: "http://127.0.0.1:4848/api/mcp/sessions/s1".into(),
            token: mcp_token(),
            server: "nightshift".into(),
            permission_tool: "permission".into(),
            catalog_tools: vec!["catalog".into(), "describe".into(), "execute".into()],
            wait_ms: 86_400_000,
            instructions: "Be helpful.".into(),
            instructions_file: std::env::temp_dir()
                .join(format!("ns-connector-{}", crate::record::ids::random_id()))
                .join("s1.md"),
            env: vec![("CODEX_API_KEY".into(), "saved-key".into())],
            command: "agent-cli".into(),
            effort: None,
            read_dirs: Vec::new(),
            unattended: None,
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
        let gone = Arc::new(Mutex::new(false));
        let lost = Arc::clone(&gone);
        let reasons = Arc::new(Mutex::new(Vec::new()));
        let asked_for = Arc::clone(&reasons);
        let hooks = Arc::new(Hooks {
            event: Box::new(move |ev| e.lock().unwrap().push(ev)),
            host_session: Box::new(move |id| h.lock().unwrap().push(id)),
            gone: Box::new(move || *lost.lock().unwrap() = true),
            exit: Box::new(move |_, _| *x.lock().unwrap() = true),
            ask: Box::new(move |_, _, reason| {
                asked_for.lock().unwrap().push(reason);
                answer.clone()
            }),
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
                gone,
                reasons,
            },
            agent,
        )
    }

    #[test]
    fn no_command_line_holds_a_conversations_instructions_or_its_token() {
        for host in ["claude", "codex", "cursor", "antigravity"] {
            let l = options();
            let folder = l.instructions_file.parent().unwrap().to_owned();
            let (p, agent) = play(host, l, Answer::Allow(None));
            let (_, args, _) = p.started.lock().unwrap().clone().unwrap();
            let line = args.join(" ");
            assert!(
                !line.contains("Be helpful.") && !line.contains(&mcp_token()),
                "{host}: {line}"
            );
            #[cfg(unix)]
            for file in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = file.metadata().unwrap().permissions().mode();
                assert_eq!(
                    mode & 0o077,
                    0,
                    "{host}: {} is private",
                    file.path().display()
                );
            }
            p.end();
            agent.stop();
            if folder.exists() {
                std::fs::remove_dir_all(&folder).unwrap();
            }
        }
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
        p.print_codex_hello();
        p.wait_for(|p| p.methods().len() >= 5);
        p.end();
        p.wait_for(|p| *p.exited.lock().unwrap());
        assert_eq!(
            p.methods(),
            [
                "initialize",
                "initialized",
                "thread/start",
                "config/read",
                "turn/start"
            ]
        );
        let sent = p.sent.lock().unwrap().clone();
        assert_eq!(
            sent[2]["params"]["config"]["mcp_servers"]["nightshift"]["bearer_token_env_var"],
            "NIGHTSHIFT_MCP_TOKEN"
        );
        assert_eq!(
            sent[4]["params"]["threadId"],
            "00000000-0000-7000-8000-000000000014"
        );
        assert!(!serde_json::to_string(&sent).unwrap().contains(&mcp_token()));
        let (_, _, env) = p.started.lock().unwrap().clone().unwrap();
        assert!(env
            .iter()
            .any(|(k, v)| k == "NIGHTSHIFT_MCP_TOKEN" && *v == mcp_token()));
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
    fn a_stop_in_the_middle_of_a_turn_asks_the_agent_to_end_it_and_keeps_its_words() {
        let (p, agent) = play("claude", options(), Answer::Allow(None));
        agent.send(&Outgoing::text("write a story"));
        let stopping = std::thread::spawn(move || agent.stop());
        p.wait_for(|p| p.sent.lock().unwrap().len() == 2);
        assert_eq!(p.sent.lock().unwrap()[1]["request"]["subtype"], "interrupt");
        // Claude Code hands over what it wrote, then closes the turn as failed.
        p.print(&format!(
            "{}\n{}\n",
            json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": "Half a story" }] } }),
            json!({ "type": "result", "subtype": "error_during_execution", "is_error": true }),
        ));
        stopping.join().unwrap();
        let events = p.events.lock().unwrap().clone();
        assert!(events.contains(&Event::Message {
            assistant: true,
            text: "Half a story".into()
        }));
        assert!(
            !events.iter().any(|e| matches!(e, Event::TurnEnd { .. })),
            "a stop the person asked for is no failed turn: {events:?}"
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
        p.told_access(1, &json!({}));
        p.wait_for(|p| p.requests("turn/start").len() == 1);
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
            json!({ "id": 1, "result": { "codexHome": "/home/me/.codex" } }),
            json!({ "id": 2, "result": { "thread": { "id": "t" } } })
        ));
        p.told_access(1, &json!({ "approval_policy": "on-request" }));
        p.told_access(2, &json!({ "approval_policy": "on-request" }));
        p.wait_for(|p| p.reply(4).is_some());
        assert!(p
            .sent
            .lock()
            .unwrap()
            .contains(&json!({ "id": 4, "result": { "decision": "accept" } })));
        let reasons = p.reasons.lock().unwrap().clone();
        let [Some(reason)] = reasons.as_slice() else {
            panic!("the request says why it is made: {reasons:?}");
        };
        assert_eq!(reason.settings[0].name, "approval_policy");
        assert_eq!(reason.settings[0].value.as_deref(), Some("on-request"));
        assert_eq!(
            reason.file,
            Some(
                PathBuf::from("/home/me/.codex")
                    .join("config.toml")
                    .display()
                    .to_string()
            )
        );
        p.end();
    }

    #[test]
    fn codex_follows_the_access_the_person_gives_it_while_the_conversation_is_open() {
        let full = json!({ "approval_policy": "never", "sandbox_mode": "danger-full-access" });
        let lower = json!({ "approval_policy": "on-request", "sandbox_mode": "workspace-write" });
        let (p, agent) = play("codex", options(), Answer::Deny("no".into()));
        agent.send(&Outgoing::text("search the project"));
        p.print(&format!(
            "{}\n{}\n",
            json!({ "id": 1, "result": {} }),
            json!({ "id": 2, "result": { "thread": { "id": "t" } } })
        ));
        p.told_access(1, &lower);
        p.wait_for(|p| p.requests("turn/start").len() == 1);
        let first = p.requests("turn/start")[0]["params"].clone();
        assert_eq!(first["approvalPolicy"], "untrusted");
        assert_eq!(first["sandboxPolicy"]["type"], "workspaceWrite");
        // The person gives full access in the middle of the turn: its next command goes ahead.
        p.print(&format!(
            "{}\n",
            json!({ "id": 90, "method": "item/commandExecution/requestApproval", "params": { "command": "rg council" } })
        ));
        p.told_access(2, &full);
        p.wait_for(|p| p.reply(90).is_some());
        assert_eq!(p.reply(90).unwrap()["result"]["decision"], "accept");
        assert!(p.reasons.lock().unwrap().is_empty(), "nobody was asked");
        let end = json!({ "method": "turn/completed", "params": { "threadId": "t", "turn": { "id": "u", "status": "completed" } } });
        p.print(&format!("{end}\n"));
        // The next turn never asks, and one after the access is lowered asks again.
        agent.send(&Outgoing::text("again"));
        p.told_access(3, &full);
        p.wait_for(|p| p.requests("turn/start").len() == 2);
        let second = p.requests("turn/start")[1]["params"].clone();
        assert_eq!(second["approvalPolicy"], "never");
        assert_eq!(second["sandboxPolicy"]["type"], "dangerFullAccess");
        p.print(&format!("{end}\n"));
        agent.send(&Outgoing::text("and again"));
        p.told_access(4, &lower);
        p.wait_for(|p| p.requests("turn/start").len() == 3);
        assert_eq!(
            p.requests("turn/start")[2]["params"]["approvalPolicy"],
            "untrusted"
        );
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
                unattended: None,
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
        p.print_codex_hello();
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
        let (_, args, _) = p.started.lock().unwrap().clone().unwrap();
        assert!(!args.iter().any(|a| a == "--trust"), "{args:?}");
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
            text: "I'll search for that exact term now.\n\npear".into()
        }));
        assert!(events.contains(&Event::TurnEnd {
            is_error: false,
            text: "I'll search for that exact term now.\n\npear".into()
        }));
        assert_eq!(*p.hosts.lock().unwrap(), ["sess-pear"]);
        p.end();
    }

    /// The first message the app sent with `method`.
    fn sent_as(p: &Played, method: &str) -> Value {
        p.wait_for(|p| p.methods().contains(&method.to_owned()));
        p.sent
            .lock()
            .unwrap()
            .iter()
            .find(|m| m["method"] == method)
            .cloned()
            .unwrap()
    }

    /// What the app answered to the program's request `id`.
    fn answered(p: &Played, id: u64) -> Value {
        p.wait_for(|p| {
            p.sent
                .lock()
                .unwrap()
                .iter()
                .any(|m| m.get("id") == Some(&json!(id)))
        });
        let sent = p.sent.lock().unwrap();
        let answer = sent.iter().find(|m| m["id"] == id).unwrap();
        answer["result"]["outcome"]["optionId"].clone()
    }

    /// Cursor asks as `id` whether its call `call` may read, naming `path` when it says one.
    fn ask_to_read(p: &Played, id: u64, call: &str, path: Option<&str>) -> Value {
        let mut tool = json!({
            "toolCallId": call,
            "title": "Read file",
            "kind": "read",
            "status": "pending"
        });
        if let Some(path) = path {
            tool["rawInput"] = json!({ "path": path });
        }
        p.print(&format!(
            "{}\n",
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "session/request_permission",
                "params": {
                    "sessionId": "sess-review",
                    "toolCall": tool,
                    "options": [
                        { "optionId": "allow-once", "name": "Allow once", "kind": "allow_once" },
                        { "optionId": "reject-once", "name": "Reject", "kind": "reject_once" }
                    ]
                }
            })
        ));
        answered(p, id)
    }

    #[test]
    fn a_cursor_reviewer_opens_in_ask_mode_without_the_apps_tools_and_reads_only_its_folders() {
        let (p, agent) = play(
            "cursor",
            Launch {
                cwd: PathBuf::from("/app/assistant"),
                own_folder: true,
                model: None,
                read_dirs: vec![
                    PathBuf::from("/app/attachments/s1"),
                    PathBuf::from("/work/project"),
                ],
                unattended: Some(Access::Reviewer),
                ..options()
            },
            Answer::Allow(None),
        );
        agent.send(&Outgoing::text("read the sheet"));
        p.wait_for(|p| p.methods().contains(&"initialize".to_owned()));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 1, "result": { "protocolVersion": 1 } })
        ));
        let opened = sent_as(&p, "session/new");
        assert_eq!(opened["params"]["cwd"], "/app/attachments/s1");
        assert_eq!(opened["params"]["mcpServers"], json!([]));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessionId": "sess-review" } })
        ));
        let mode = sent_as(&p, "session/set_mode");
        assert_eq!(mode["params"]["modeId"], "ask");
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 3, "result": {} })
        ));
        p.wait_for(|p| p.methods().contains(&"session/prompt".to_owned()));
        let (_, args, _) = p.started.lock().unwrap().clone().unwrap();
        assert!(args.windows(2).any(|pair| pair == ["--mode", "ask"]));
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--add-dir", "/work/project"]));
        p.print(include_str!(
            "../../../../../app/fixtures/chat/cursor-pear.jsonl"
        ));
        assert_eq!(answered(&p, 7), "reject-once");
        let sheet = "/app/attachments/s1/texts.md";
        assert_eq!(ask_to_read(&p, 8, "read_0", Some(sheet)), "allow-once");
        // A request that names no file is refused, unless its call named one before.
        assert_eq!(ask_to_read(&p, 9, "read_1", None), "reject-once");
        p.print(&format!(
            "{}\n",
            json!({
                "jsonrpc": "2.0",
                "method": "session/update",
                "params": {
                    "sessionId": "sess-review",
                    "update": {
                        "sessionUpdate": "tool_call",
                        "toolCallId": "read_2",
                        "title": "Read file",
                        "kind": "read",
                        "status": "pending",
                        "rawInput": { "path": "/app/attachments/s1/texts.md" }
                    }
                }
            })
        ));
        assert_eq!(ask_to_read(&p, 10, "read_2", None), "allow-once");
        p.end();
    }

    #[test]
    fn a_cursor_reviewer_stops_when_ask_mode_is_refused() {
        let (p, agent) = play(
            "cursor",
            Launch {
                cwd: PathBuf::from("/app/assistant"),
                own_folder: true,
                model: None,
                read_dirs: vec![
                    PathBuf::from("/app/attachments/s1"),
                    PathBuf::from("/work/project"),
                ],
                unattended: Some(Access::Reviewer),
                ..options()
            },
            Answer::Allow(None),
        );
        agent.send(&Outgoing::text("read the sheet"));
        p.wait_for(|p| p.methods().contains(&"initialize".to_owned()));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 1, "result": { "protocolVersion": 1 } })
        ));
        p.wait_for(|p| p.methods().contains(&"session/new".to_owned()));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 2, "result": { "sessionId": "sess-review" } })
        ));
        p.wait_for(|p| p.methods().contains(&"session/set_mode".to_owned()));
        p.print(&format!(
            "{}\n",
            json!({ "jsonrpc": "2.0", "id": 3, "error": { "code": -32602, "message": "unknown mode" } })
        ));
        p.wait_for(|p| {
            *p.exited.lock().unwrap() || p.methods().contains(&"session/prompt".to_owned())
        });
        assert!(
            !p.methods().contains(&"session/prompt".to_owned()),
            "{:?}",
            p.methods()
        );
        assert!(p
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|e| { matches!(e, Event::Error(text) if text.contains("could not read only")) }));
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

    #[test]
    fn an_acp_agent_that_needs_the_person_first_says_so_and_ends_the_turn() {
        let signed_out = json!({ "code": -32000, "message": "Authentication required" });
        let untrusted = json!({ "code": -32600, "message": "Invalid request: Workspace Trust Required: /work is not trusted.", "data": { "workspacePath": "/work" } });
        let unnamed =
            json!({ "code": -32600, "message": "Invalid request: Workspace Trust Required" });
        let trust = Event::TrustNeeded {
            folder: "/work".into(),
            command: "cd \"/work\"\nagent".into(),
        };
        let trust_cwd = Event::TrustNeeded {
            folder: "/work/project".into(),
            command: "cd \"/work/project\"\nagent".into(),
        };
        for (host, error, wanted) in [
            ("cursor", &signed_out, Event::SignInNeeded),
            ("antigravity", &signed_out, Event::SignInNeeded),
            ("cursor", &untrusted, trust),
            ("cursor", &unnamed, trust_cwd),
        ] {
            let l = Launch {
                model: None,
                ..options()
            };
            let (p, agent) = play(host, l, Answer::Allow(None));
            agent.send(&Outgoing::text("say hello"));
            p.wait_for(|p| p.methods().contains(&"initialize".to_owned()));
            p.print(&format!(
                "{}\n",
                json!({ "jsonrpc": "2.0", "id": 1, "result": { "protocolVersion": 1 } })
            ));
            p.wait_for(|p| p.methods().contains(&"session/new".to_owned()));
            p.print(&format!(
                "{}\n",
                json!({ "jsonrpc": "2.0", "id": 2, "error": error })
            ));
            p.wait_for(|p| {
                p.events
                    .lock()
                    .unwrap()
                    .contains(&Event::State(State::Idle))
            });
            let events = p.events.lock().unwrap().clone();
            let at = |wanted: fn(&Event) -> bool| events.iter().position(wanted);
            let needed = events.iter().position(|e| *e == wanted);
            assert!(needed.is_some(), "{host}: {events:?}");
            assert!(needed < at(|e| matches!(e, Event::TurnEnd { is_error: true, .. })));
            assert!(at(|e| matches!(e, Event::Error(_))).is_none(), "{events:?}");
            p.end();
        }
    }

    #[test]
    fn each_agent_says_when_it_no_longer_has_the_conversation_to_resume() {
        let resuming = || Launch {
            model: None,
            resume: Some("s-1".into()),
            ..options()
        };
        let (p, agent) = play("claude", resuming(), Answer::Allow(None));
        agent.send(&Outgoing::text("hello"));
        p.print(&format!("{}\n", json!({ "type": "result", "subtype": "error_during_execution", "is_error": true, "session_id": "s-1", "errors": ["No conversation found with session ID: s-1"] })));
        p.wait_for(|p| *p.gone.lock().unwrap());
        assert!(p.events.lock().unwrap().is_empty() && p.hosts.lock().unwrap().is_empty());
        p.end();

        for (host, open, error) in [
            (
                "codex",
                "thread/resume",
                json!({ "code": -32600, "message": "no rollout found for thread id s-1" }),
            ),
            (
                "cursor",
                "session/load",
                json!({ "code": -32602, "message": "Invalid params", "data": { "message": "Session \"s-1\" not found" } }),
            ),
            (
                "antigravity",
                "session/resume",
                json!({ "code": -32603, "message": "Failed to read session s-1; retry, or load it with session/load" }),
            ),
        ] {
            let (p, agent) = play(host, resuming(), Answer::Allow(None));
            agent.send(&Outgoing::text("hello"));
            p.wait_for(|p| p.methods().contains(&"initialize".to_owned()));
            p.print(&format!(
                "{}\n",
                json!({ "jsonrpc": "2.0", "id": 1, "result": {} })
            ));
            p.wait_for(|p| p.methods().contains(&open.to_owned()));
            p.print(&format!(
                "{}\n",
                json!({ "jsonrpc": "2.0", "id": 2, "error": error })
            ));
            p.wait_for(|p| *p.gone.lock().unwrap());
            assert!(p.events.lock().unwrap().is_empty(), "{host}");
            p.end();
        }
    }
}
