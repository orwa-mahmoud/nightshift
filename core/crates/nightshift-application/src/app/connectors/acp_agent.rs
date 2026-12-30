//! The Agent Client Protocol connector: Cursor and Antigravity, a JSON-RPC conversation over the agent's pipes.

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::host::chat_wire::acp::{self, Host};
use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::{trust_command, Answer, Event, State};
use nightshift_domain::scheduled::Access;

use super::{lock, Agent, Hooks, Launch, Proc, Spawner, ACP_HANDSHAKE, METHOD_NOT_FOUND};

/// What the agent has said in the turn in hand.
#[derive(Default)]
struct Said {
    text: String,
    /// It thought or used a tool since it last said something.
    broke: bool,
}

impl Said {
    /// Adds a piece as it streams in; one after a thought or a tool opens a paragraph of its own.
    fn add(&mut self, piece: &mut String) {
        if std::mem::take(&mut self.broke) && !self.text.is_empty() {
            piece.insert_str(0, "\n\n");
        }
        self.text.push_str(piece);
    }
}

#[derive(Default)]
struct AcpState {
    next: u64,
    session: Option<String>,
    open: bool,
    busy: bool,
    introduced: bool,
    said: Said,
    queue: VecDeque<Outgoing>,
    pending: BTreeMap<u64, Sender<Result<Value, String>>>,
    /// The last `session/update` of each tool call, by `toolCallId`.
    calls: BTreeMap<String, Value>,
}

pub(super) struct AcpAgent {
    /// This agent, for the turns a send starts on their own threads.
    me: std::sync::Weak<AcpAgent>,
    host: Host,
    proc: Arc<Proc>,
    state: Arc<Mutex<AcpState>>,
    /// The agent said, opening the conversation, that its prompts take image blocks.
    takes_images: AtomicBool,
    /// What the person has to do before the agent takes a request, once it refused one for that.
    refusal: Mutex<Option<Event>>,
    launch: Launch,
    hooks: Arc<Hooks>,
}

impl AcpAgent {
    pub(super) fn launch(
        host: Host,
        spawner: &Spawner,
        l: Launch,
        hooks: &Arc<Hooks>,
    ) -> Result<Arc<dyn Agent>, String> {
        let key = l
            .env
            .iter()
            .any(|(k, v)| k == acp::GEMINI_KEY_ENV && !v.is_empty());
        let reviewer = l.unattended == Some(Access::Reviewer);
        let folder = acp::session_folder(host, &l.cwd, &l.read_dirs, reviewer);
        let (proc, stdout) = Proc::new(spawner(
            &l.command,
            &acp::arguments(host, key, l.own_folder, reviewer, &l.read_dirs),
            folder,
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
            takes_images: AtomicBool::new(false),
            refusal: Mutex::new(None),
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
        match self.open_conversation() {
            Ok((id, reply)) => self.opened(&id, &reply),
            Err(e) if self.held_back() => {
                eprintln!("ns ui: {} refused to start a turn: {e}", self.name());
                self.refused_turn();
            }
            Err(e) if self.launch.resume.is_some() && acp::conversation_gone(self.host, &e) => {
                (self.hooks.gone)();
            }
            Err(e) if !self.proc.has_exited() => {
                eprintln!("ns ui: {} could not start: {e}", self.name());
                (self.hooks.event)(Event::Error(format!(
                    "{} could not start: {e}",
                    self.name()
                )));
                self.proc.control.terminate();
            }
            Err(e) => {
                eprintln!("ns ui: {} stopped while starting a turn: {e}", self.name());
            }
        }
    }

    /// Opens the conversation, or goes on with the one named: its id, and what the agent answered.
    fn open_conversation(&self) -> Result<(String, Value), String> {
        let l = &self.launch;
        let cwd = self.folder().to_string_lossy();
        let initialized = self.call("initialize", &acp::initialize_params(self.host))?;
        self.takes_images
            .store(acp::takes_images(&initialized), Ordering::SeqCst);
        let servers = if self.reviewer() {
            json!([])
        } else {
            acp::mcp_servers(&l.server, &l.mcp_url, &l.token)
        };
        let params = acp::session_params(
            self.host,
            &cwd,
            &servers,
            l.resume.as_deref(),
            &l.instructions,
        );
        let reply = self.call(acp::open_method(self.host, l.resume.is_some()), &params)?;
        let id = match self.host {
            Host::Cursor => l.resume.clone().or_else(|| acp::session_id(&reply)),
            Host::Antigravity => acp::session_id(&reply),
        };
        let id = id.ok_or_else(|| format!("{} did not name the conversation", self.name()))?;
        Ok((id, reply))
    }

    /// Sets the model and the mode of the conversation `id`, then sends what waits. One that must only
    /// read and cannot be held to it is ended.
    fn opened(self: &Arc<Self>, id: &str, reply: &Value) {
        lock(&self.state).session = Some(id.to_owned());
        (self.hooks.host_session)(id.to_owned());
        if let Some(model) = &self.launch.model {
            let value = acp::session_model(reply, model).unwrap_or_else(|| model.clone());
            if let Err(e) = self.call(
                "session/set_model",
                &json!({ "sessionId": id, "modelId": value }),
            ) {
                (self.hooks.event)(Event::Error(format!(
                    "{} kept its current model, not {model}: {e}",
                    self.name()
                )));
            }
        }
        if self.reviewer() && self.host == Host::Cursor {
            if let Err(e) = self.call("session/set_mode", &acp::ask_mode_params(id)) {
                (self.hooks.event)(Event::Error(format!(
                    "{} could not read only: {e}",
                    self.name()
                )));
                self.proc.control.terminate();
                return;
            }
        }
        lock(&self.state).open = true;
        self.pump();
    }

    /// What an error asks of the person before the agent can go on; `None` for any other error.
    fn refusal_of(&self, error: &Value) -> Option<Event> {
        if acp::needs_sign_in(error) {
            return Some(Event::SignInNeeded);
        }
        let words =
            crate::host::hosts::field(self.host.key(), "UNTRUSTED_WORDS").unwrap_or_default();
        let cwd = self.folder().to_string_lossy();
        let folder = acp::untrusted_folder(error, &words, &cwd)?;
        let cli = crate::host::hosts::cli_of(self.host.key());
        if cli.is_empty() {
            return None;
        }
        Some(Event::TrustNeeded {
            command: trust_command(&folder, &cli),
            folder,
        })
    }

    /// Whether the agent takes no request until the person has done something outside the app.
    fn held_back(&self) -> bool {
        lock(&self.refusal).is_some()
    }

    /// Ends the turn the agent refused, saying first what the person has to do.
    fn refused_turn(&self) {
        if let Some(refusal) = lock(&self.refusal).clone() {
            (self.hooks.event)(refusal);
        }
        (self.hooks.event)(Event::TurnEnd {
            is_error: true,
            text: String::new(),
        });
        (self.hooks.event)(Event::State(State::Idle));
    }

    fn name(&self) -> &'static str {
        if self.host == Host::Cursor {
            "Cursor"
        } else {
            "Antigravity"
        }
    }

    fn reviewer(&self) -> bool {
        self.launch.unattended == Some(Access::Reviewer)
    }

    fn folder(&self) -> &Path {
        acp::session_folder(
            self.host,
            &self.launch.cwd,
            &self.launch.read_dirs,
            self.reviewer(),
        )
    }

    /// The next message to send, as the prompt's parameters, and the agent marked busy with it;
    /// `None` while it cannot take one.
    fn next_prompt(&self) -> Option<Value> {
        let mut s = lock(&self.state);
        if s.busy || !s.open || self.proc.has_exited() {
            return None;
        }
        let message = s.queue.pop_front()?;
        let session = s.session.clone()?;
        // An agent that takes no image blocks reads each image from its path, which its words name.
        let message = if self.takes_images.load(Ordering::SeqCst) {
            message
        } else {
            message.by_path()
        };
        let images: Vec<(&str, &str)> = message
            .images()
            .filter_map(|g| Some((g.attachment.media_type.as_str(), g.data.as_deref()?)))
            .collect();
        s.busy = true;
        s.said = Said::default();
        let lead = self.host == Host::Cursor && !s.introduced && self.launch.resume.is_none();
        s.introduced = true;
        drop(s);
        let text = message.words();
        let spoken = if lead {
            acp::with_instructions(&text, &self.launch.instructions)
        } else {
            text
        };
        Some(acp::prompt_params(&session, &spoken, &images))
    }

    fn pump(self: &Arc<Self>) {
        let Some(params) = self.next_prompt() else {
            return;
        };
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
            let text = lock(&me.state).said.text.clone();
            if me.turn_stopped() {
                return;
            }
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
                Ok(Err(e)) if me.held_back() => {
                    eprintln!("ns ui: {} refused the turn: {e}", me.name());
                    return me.refused_turn();
                }
                Ok(Err(e)) => {
                    eprintln!("ns ui: {} could not finish the turn: {e}", me.name());
                    (me.hooks.event)(Event::Error(e.clone()));
                    (me.hooks.event)(Event::TurnEnd {
                        is_error: true,
                        text: if text.is_empty() { e } else { text },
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
        let error = data.get("error");
        if let Some(e) = error {
            eprintln!("ns ui: {} refused a request: {e}", self.name());
            if let Some(refusal) = self.refusal_of(e) {
                *lock(&self.refusal) = Some(refusal);
            }
        }
        let outcome = match error {
            Some(e) => Err(acp::error_words(e)),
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
        if let Some(update) = data.pointer("/params/update") {
            if let Some(id) = update
                .get("toolCallId")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
            {
                lock(&self.state)
                    .calls
                    .insert(id.to_owned(), update.clone());
            }
        }
        if self.host == Host::Cursor && !lock(&self.state).open {
            return;
        }
        for mut e in acp::update_events(self.host, data.get("params").unwrap_or(&Value::Null)) {
            match &mut e {
                Event::TextDelta(t) => lock(&self.state).said.add(t),
                Event::ThinkingDelta(_) | Event::ToolCall { .. } => {
                    lock(&self.state).said.broke = true;
                }
                _ => {}
            }
            (self.hooks.event)(e);
        }
    }

    /// The turn is over; whether the person's stop ended it. The agent's process may outlive its
    /// closed input, so it is then asked to end at once.
    fn turn_stopped(&self) -> bool {
        let stopped = self.proc.turn_stopped();
        if stopped {
            self.proc.control.terminate();
        }
        stopped
    }

    /// A reply with no waiter: Antigravity's answer to a prompt, which ends the turn.
    fn antigravity_reply(self: &Arc<Self>, data: &Value, outcome: Result<Value, String>) {
        let busy = lock(&self.state).busy;
        let text = std::mem::take(&mut lock(&self.state).said).text;
        if busy && self.turn_stopped() {
            return;
        }
        match outcome {
            Err(e) if self.held_back() => {
                eprintln!("ns ui: {} refused the turn: {e}", self.name());
                return self.refused_turn();
            }
            Err(e) if busy => {
                let said = self.redact(&e);
                eprintln!("ns ui: {} could not finish the turn: {said}", self.name());
                (self.hooks.event)(Event::Error(said.clone()));
                (self.hooks.event)(Event::TurnEnd {
                    is_error: true,
                    text: said,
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
        (self.hooks.ask)(tool, input, None)
    }

    fn answer_request(&self, id: &Value, method: &str, params: &Value) {
        let server = &self.launch.server;
        let result = match (self.host, method) {
            (_, "session/request_permission") => acp::permission(self.host, params).map(|p| {
                let allow = if self.reviewer() {
                    let latest = params
                        .pointer("/toolCall/toolCallId")
                        .and_then(Value::as_str)
                        .and_then(|id| lock(&self.state).calls.get(id).cloned());
                    acp::reviewer_allows(
                        self.host,
                        params,
                        self.folder(),
                        &self.launch.read_dirs,
                        latest.as_ref(),
                    )
                } else {
                    let tools: Vec<&str> = self
                        .launch
                        .catalog_tools
                        .iter()
                        .map(String::as_str)
                        .collect();
                    if acp::own_catalog_tool(self.host, &p.tool, server, &tools) {
                        true
                    } else {
                        matches!(self.ask(p.tool.clone(), p.input.clone()), Answer::Allow(_))
                    }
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
        let cancel = session
            .as_ref()
            .filter(|_| busy)
            .map(|id| acp::notification("session/cancel", &json!({ "sessionId": id })));
        if self.host == Host::Cursor {
            if let Some(cancel) = cancel {
                self.proc.stop_turn(&cancel);
                return;
            }
        } else if let Some(id) = session {
            if let Some(cancel) = cancel {
                self.proc.write(&cancel);
            }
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
        self.proc.stop();
    }
}
