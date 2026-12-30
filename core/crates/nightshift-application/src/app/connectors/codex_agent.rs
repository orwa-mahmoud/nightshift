//! The Codex connector: Codex's app-server, a JSON-RPC conversation over the agent's pipes.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::host::chat_wire::codex::{self, access::Access};
use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::{Answer, AskReason, Event};

use super::{lock, with_env, Agent, Hooks, Launch, Proc, Spawner, METHOD_NOT_FOUND};

/// What waits for the access the person gives Codex now.
enum Waits {
    Turn(Outgoing),
    Ask(Box<codex::Ask>),
}

enum Asked {
    Initialize,
    Thread,
    Access(Waits),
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
    pending: BTreeMap<u64, Asked>,
    /// The file that holds this Codex's settings, once it has said where it keeps them.
    config: Option<String>,
}

pub(super) struct Codex {
    proc: Arc<Proc>,
    state: Arc<Mutex<CodexState>>,
    /// The effort each turn carries.
    effort: Option<String>,
    cwd: String,
    /// No one answers this agent, so it keeps the access it started with.
    unattended: bool,
}

impl Codex {
    pub(super) fn launch(
        spawner: &Spawner,
        l: Launch,
        hooks: &Arc<Hooks>,
    ) -> Result<Arc<dyn Agent>, String> {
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
            cwd: l.cwd.to_string_lossy().into_owned(),
            unattended: l.unattended.is_some(),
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
        s.pending.insert(id, kind);
        id
    }

    /// The request that interrupts the running turn; `None` when none runs that Codex has named.
    fn interrupt(&self) -> Option<Value> {
        let mut s = lock(&self.state);
        let (true, Some(thread), Some(turn)) = (s.turn_open, s.thread.clone(), s.turn.clone())
        else {
            return None;
        };
        let id = s.next;
        s.next += 1;
        s.pending.insert(id, Asked::Interrupt);
        Some(codex::interrupt(id, &thread, &turn))
    }

    fn flush(&self) {
        let message = {
            let mut s = lock(&self.state);
            if s.turn_open || s.thread.is_none() {
                return;
            }
            let Some(message) = s.queue.pop_front() else {
                return;
            };
            s.turn_open = true;
            message
        };
        if self.unattended {
            self.start_turn(&message, None);
        } else {
            self.read_access(Waits::Turn(message));
        }
    }

    /// Read what the person lets Codex do now, for what `waits` on it: they may have changed it
    /// since the conversation began.
    fn read_access(&self, waits: Waits) {
        let id = self.next_id(Asked::Access(waits));
        self.proc.write(&codex::access::read(id, &self.cwd));
    }

    fn start_turn(&self, message: &Outgoing, access: Option<&Access>) {
        let id = self.next_id(Asked::Turn);
        let thread = lock(&self.state).thread.clone().unwrap_or_default();
        self.proc.write(&codex::turn(
            id,
            &thread,
            message,
            self.effort.as_deref(),
            access,
        ));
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
                drop(s);
                if self.proc.turn_stopped() {
                    break;
                }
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
            self.on_ask(ask, hooks);
        }
        if let Some(id) = parsed.unsupported {
            self.proc.write(&json!({ "id": id, "error": { "code": METHOD_NOT_FOUND, "message": "nightshift does not handle this Codex request" } }));
            (hooks.event)(Event::Error(
                "Codex asked for something this app does not handle yet".into(),
            ));
        }
    }

    /// Answers what Codex asks: a call to the app's own catalog asks there, and the rest here, after
    /// a look at whether the person still wants to be asked.
    fn on_ask(&self, ask: codex::Ask, hooks: &Arc<Hooks>) {
        if ask.own_catalog_call {
            self.proc.write(&ask.reply_for(&Answer::Allow(None)));
            return;
        }
        if ask.asks_leave() && !self.unattended {
            self.read_access(Waits::Ask(Box::new(ask)));
        } else {
            self.put_to_the_person(Box::new(ask), None, hooks);
        }
    }

    fn put_to_the_person(
        &self,
        ask: Box<codex::Ask>,
        reason: Option<AskReason>,
        hooks: &Arc<Hooks>,
    ) {
        let (proc, h) = (Arc::clone(&self.proc), Arc::clone(hooks));
        std::thread::spawn(move || {
            let answer = (h.ask)(ask.tool.clone(), ask.input.clone(), reason);
            proc.write(&ask.reply_for(&answer));
        });
    }

    /// Go on with what waited to know the person's access.
    fn go_on(&self, waits: Waits, access: &Access, hooks: &Arc<Hooks>) {
        match waits {
            Waits::Turn(message) => self.start_turn(&message, Some(access)),
            Waits::Ask(ask) if access.is_full() => {
                self.proc.write(&ask.reply_for(&Answer::Allow(None)));
            }
            Waits::Ask(ask) => {
                let config = lock(&self.state).config.clone();
                self.put_to_the_person(ask, Some(access.reason(config.as_deref())), hooks);
            }
        }
    }

    fn on_response(
        &self,
        id: u64,
        outcome: Result<codex::Replied, String>,
        l: &Launch,
        hooks: &Arc<Hooks>,
    ) {
        let Some(kind) = lock(&self.state).pending.remove(&id) else {
            return;
        };
        match (kind, outcome) {
            (Asked::Access(waits), outcome) => {
                let access = outcome
                    .and_then(|said| said.access.ok_or_else(|| "it named no settings".to_owned()))
                    .unwrap_or_else(|e| {
                        eprintln!(
                            "ns ui: Codex did not say what it may do in {}, so it asks: {e}",
                            self.cwd
                        );
                        Access::default()
                    });
                self.go_on(waits, &access, hooks);
            }
            (Asked::Turn, Err(e)) => {
                eprintln!("ns ui: Codex could not start the turn: {e}");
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
            // A fork Codex cannot make is a conversation told what was said, like one it lost.
            (Asked::Thread, Err(e))
                if l.resume.is_some() && (l.fork.is_some() || codex::conversation_gone(&e)) =>
            {
                (hooks.gone)();
            }
            // Without a conversation no message can go, so the agent ends rather than keep them.
            (Asked::Initialize | Asked::Thread, Err(e)) => {
                (hooks.event)(Event::Error(format!("Codex could not start: {e}")));
                self.proc.control.terminate();
            }
            (Asked::Initialize, Ok(said)) => {
                lock(&self.state).config = said.config;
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
                        unattended: l.unattended,
                    },
                ));
            }
            (
                Asked::Thread,
                Ok(codex::Replied {
                    thread: Some(thread),
                    ..
                }),
            ) => {
                lock(&self.state).thread = Some(thread.clone());
                (hooks.host_session)(thread);
                self.flush();
            }
            (Asked::Thread, Ok(_)) => (hooks.event)(Event::Error(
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
        lock(&self.state).queue.push_front(message.clone());
        match self.interrupt() {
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
                s.pending.insert(id, Asked::Compact);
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
        match self.interrupt() {
            Some(request) => self.proc.stop_turn(&request),
            None => self.proc.stop(),
        }
    }
}
