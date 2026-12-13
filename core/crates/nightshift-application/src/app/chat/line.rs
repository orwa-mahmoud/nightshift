//! A conversation's line: the messages the person wrote while the agent was busy. The app's
//! store keeps it with the conversation, so every window and a restart see the same line. One
//! message goes out when a turn ends, or all of them together, as the person chose. A message is
//! marked as going out before it is handed to the agent and leaves the line only once the
//! conversation holds it, so after a crash the app knows which message it cannot vouch for, and
//! never sends that one again by itself.

use nightshift_infra::app_store::{Line, Queued};
use serde_json::{json, Value};

use super::{now, Chat, ChatError, Event};

/// A message waits its turn.
pub const WAITING: &str = "waiting";
/// It is being handed to the agent.
pub const SENDING: &str = "sending";
/// It may or may not have reached the agent: the app stopped while it was going out.
pub const UNCERTAIN: &str = "uncertain";
/// One message goes at the end of each turn.
pub const EACH: &str = "each";
/// All waiting messages go together as one turn.
pub const TOGETHER: &str = "together";

/// One change to a conversation's line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineChange {
    Add {
        text: String,
    },
    Edit {
        id: String,
        text: String,
    },
    Remove {
        id: String,
    },
    /// Put the message at `to`, counted from zero among the line's messages.
    Move {
        id: String,
        to: usize,
    },
    Clear,
    Mode(String),
    /// Send it now: into the running turn where the agent can take it, else next.
    SendNow {
        id: String,
    },
    /// Settle a message the app cannot vouch for: `again` sends it once more when its turn
    /// comes, otherwise it is taken as delivered and leaves the line.
    Settle {
        id: String,
        again: bool,
    },
}

/// How a message asked to go now went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Went {
    /// Into the conversation, now.
    Now,
    /// To the front of the line: this agent cannot be redirected in the middle of a turn.
    Next,
}

/// The line as the contract shapes it.
#[must_use]
pub fn line_json(line: &Line) -> Value {
    json!({
        "revision": line.revision,
        "mode": line.mode,
        "messages": line.messages.iter().map(|m| json!({ "id": m.id, "text": m.text, "state": m.state })).collect::<Vec<_>>(),
    })
}

fn stale(line: &Line) -> ChatError {
    ChatError::Stale(line_json(line))
}

impl Chat {
    fn hold_lines(&self) -> std::sync::MutexGuard<'_, ()> {
        self.lines
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A conversation's line as it stands.
    ///
    /// # Errors
    /// No such session, or the store cannot be read.
    pub fn line(&self, id: &str) -> Result<Line, ChatError> {
        self.session(id)?;
        self.with_store(|store| store.line(id))
    }

    /// Keep `line` as the conversation's, one revision on, and tell the screens it changed.
    fn keep_line(&self, id: &str, mut line: Line) -> Result<Line, ChatError> {
        line.revision += 1;
        self.with_store(|store| store.put_line(id, &line))?;
        if let Some(summary) = self.lock().get(id).map(|l| l.stored.summary.clone()) {
            self.publish(&summary, &Event::Line, None, &now());
        }
        Ok(line)
    }

    /// Whether the conversation's agent is in the middle of a turn.
    fn in_turn(&self, id: &str) -> bool {
        self.lock()
            .get(id)
            .is_some_and(|l| l.thread.in_turn && l.agent.is_some())
    }

    /// Take the person's message: into the conversation when the agent is free, into the line
    /// while it is busy. `true` when it went into the line.
    ///
    /// # Errors
    /// No such session, an empty message, or the agent cannot start.
    pub fn say(&self, id: &str, text: &str) -> Result<bool, ChatError> {
        if text.trim().is_empty() {
            return Err(ChatError::Invalid("a message needs some text".into()));
        }
        if !self.in_turn(id) {
            self.send(id, text)?;
            return Ok(false);
        }
        self.change_line(
            id,
            LineChange::Add {
                text: text.to_owned(),
            },
            None,
        )?;
        Ok(true)
    }

    /// Change the line. Every change but an addition names the revision it was made from, and
    /// one made from an older revision is refused with the line as it stands, so a window never
    /// overwrites what another just did. The answer is the line after the change and, for a
    /// message sent now, how it went.
    ///
    /// # Errors
    /// No such session or message, a change made from an older revision, or the store.
    pub fn change_line(
        &self,
        id: &str,
        change: LineChange,
        based_on: Option<i64>,
    ) -> Result<(Line, Option<Went>), ChatError> {
        self.session(id)?;
        let held = self.hold_lines();
        let mut line = self.with_store(|store| store.line(id))?;
        if !matches!(change, LineChange::Add { .. }) && based_on != Some(line.revision) {
            return Err(stale(&line));
        }
        let at = |line: &Line, wanted: &str| {
            line.messages
                .iter()
                .position(|m| m.id == wanted)
                .ok_or_else(|| ChatError::Invalid(format!("the line holds no message {wanted}")))
        };
        match change {
            LineChange::Add { text } => {
                if text.trim().is_empty() {
                    return Err(ChatError::Invalid("a message needs some text".into()));
                }
                line.messages.push(Queued {
                    id: nightshift_infra::ids::random_id(),
                    text,
                    state: WAITING.to_owned(),
                    turn: 0,
                });
            }
            LineChange::Edit { id: message, text } => {
                if text.trim().is_empty() {
                    return Err(ChatError::Invalid("a message needs some text".into()));
                }
                let i = at(&line, &message)?;
                line.messages[i].text = text;
            }
            LineChange::Remove { id: message } => {
                let i = at(&line, &message)?;
                line.messages.remove(i);
            }
            LineChange::Move { id: message, to } => {
                let i = at(&line, &message)?;
                let moved = line.messages.remove(i);
                line.messages.insert(to.min(line.messages.len()), moved);
            }
            LineChange::Clear => line.messages.clear(),
            LineChange::Mode(mode) => {
                if mode != EACH && mode != TOGETHER {
                    return Err(ChatError::Invalid(format!(
                        "the line sends {EACH} or {TOGETHER}"
                    )));
                }
                line.mode = mode;
            }
            LineChange::Settle { id: message, again } => {
                let i = at(&line, &message)?;
                if again {
                    WAITING.clone_into(&mut line.messages[i].state);
                    line.messages[i].turn = 0;
                } else {
                    line.messages.remove(i);
                }
            }
            LineChange::SendNow { id: message } => {
                let i = at(&line, &message)?;
                drop(held);
                return self.send_now(id, line, i);
            }
        }
        let kept = self.keep_line(id, line)?;
        drop(held);
        // A line that gained a message while the agent sat idle has nothing to wait for.
        if !self.in_turn(id) && self.session(id)?.state == super::State::Idle && self.has_agent(id)
        {
            self.send_waiting(id);
            return Ok((self.with_store(|store| store.line(id))?, None));
        }
        Ok((kept, None))
    }

    fn has_agent(&self, id: &str) -> bool {
        self.lock().get(id).is_some_and(|l| l.agent.is_some())
    }

    /// Send the message at `i` now. Into a running turn where the agent can be redirected;
    /// otherwise to the front of the line, to go when the turn ends.
    fn send_now(
        &self,
        id: &str,
        mut line: Line,
        i: usize,
    ) -> Result<(Line, Option<Went>), ChatError> {
        let running = self
            .lock()
            .get(id)
            .and_then(|l| (l.thread.in_turn).then(|| l.agent.clone()).flatten());
        let text = line.messages[i].text.clone();
        let message = line.messages[i].id.clone();
        match running {
            Some(agent) if !agent.redirects() => {
                let moved = line.messages.remove(i);
                line.messages.insert(0, moved);
                Ok((self.keep_line(id, line)?, Some(Went::Next)))
            }
            Some(agent) => {
                self.going_out(id, &mut line, std::slice::from_ref(&message))?;
                // The conversation holds the message before the agent does, so nothing the app
                // handed over is ever missing from the thread.
                self.record(
                    id,
                    &Event::Message {
                        assistant: false,
                        text: text.clone(),
                    },
                );
                agent.redirect(&text);
                Ok((self.gone(id, &[message])?, Some(Went::Now)))
            }
            None => {
                self.going_out(id, &mut line, std::slice::from_ref(&message))?;
                match self.send(id, &text) {
                    Ok(()) => Ok((self.gone(id, &[message])?, Some(Went::Now))),
                    Err(e) => {
                        self.back_to_waiting(id, &[message]);
                        Err(e)
                    }
                }
            }
        }
    }

    /// Mark the named messages as going out, with the turn they go as, and keep the line.
    fn going_out(&self, id: &str, line: &mut Line, messages: &[String]) -> Result<(), ChatError> {
        let turn = self.lock().get(id).map_or(0, |l| l.thread.turn) + 1;
        for m in line
            .messages
            .iter_mut()
            .filter(|m| messages.contains(&m.id))
        {
            SENDING.clone_into(&mut m.state);
            m.turn = turn;
        }
        *line = self.keep_line(id, line.clone())?;
        Ok(())
    }

    /// The named messages are in the conversation: they leave the line.
    fn gone(&self, id: &str, messages: &[String]) -> Result<Line, ChatError> {
        let _held = self.hold_lines();
        let mut line = self.with_store(|store| store.line(id))?;
        line.messages.retain(|m| !messages.contains(&m.id));
        self.keep_line(id, line)
    }

    fn back_to_waiting(&self, id: &str, messages: &[String]) {
        let _held = self.hold_lines();
        let reverted = self
            .with_store(|store| store.line(id))
            .and_then(|mut line| {
                for m in line
                    .messages
                    .iter_mut()
                    .filter(|m| messages.contains(&m.id))
                {
                    WAITING.clone_into(&mut m.state);
                    m.turn = 0;
                }
                self.keep_line(id, line)
            });
        if let Err(e) = reverted {
            eprintln!("ns ui: a message of {id} that was not sent could not be put back in its line: {e:?}");
        }
    }

    /// A turn ended: send what waits next. One message, or all that wait as one turn. A message
    /// the app cannot vouch for stays where it is until the person settles it.
    pub(super) fn send_waiting(&self, id: &str) {
        let picked = {
            let _held = self.hold_lines();
            let Ok(mut line) = self.with_store(|store| store.line(id)) else {
                return;
            };
            let waiting: Vec<&Queued> = line
                .messages
                .iter()
                .filter(|m| m.state == WAITING)
                .collect();
            let picked: Vec<(String, String)> = if line.mode == TOGETHER {
                waiting
                    .iter()
                    .map(|m| (m.id.clone(), m.text.clone()))
                    .collect()
            } else {
                waiting
                    .first()
                    .map(|m| (m.id.clone(), m.text.clone()))
                    .into_iter()
                    .collect()
            };
            if picked.is_empty() {
                return;
            }
            let ids: Vec<String> = picked.iter().map(|(m, _)| m.clone()).collect();
            if let Err(e) = self.going_out(id, &mut line, &ids) {
                eprintln!(
                    "ns ui: the next message of {id} could not be marked as going out: {e:?}"
                );
                return;
            }
            picked
        };
        let ids: Vec<String> = picked.iter().map(|(m, _)| m.clone()).collect();
        let text = picked
            .iter()
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        match self.send(id, &text) {
            Ok(()) => {
                if let Err(e) = self.gone(id, &ids) {
                    eprintln!(
                        "ns ui: a sent message of {id} could not be taken off its line: {e:?}"
                    );
                }
            }
            Err(e) => {
                eprintln!("ns ui: the next message of {id} was not sent: {e:?}");
                self.back_to_waiting(id, &ids);
            }
        }
    }

    /// After a start of the app: settle every message that was going out when the app stopped.
    /// One the conversation never took goes back to waiting. One the conversation took and the
    /// agent answered is delivered, and leaves. One the conversation took with nothing after it
    /// may or may not have reached the agent: it is marked so, and stays for the person.
    pub(super) fn settle_lines(&self) -> Result<(), ChatError> {
        let ids: Vec<String> = self.lock().keys().cloned().collect();
        for id in ids {
            let mut line = self.with_store(|store| store.line(&id))?;
            if !line.messages.iter().any(|m| m.state == SENDING) {
                continue;
            }
            let events = self.with_store(|store| store.events(&id, 0))?;
            line.messages.retain_mut(|m| {
                if m.state != SENDING {
                    return true;
                }
                let of_turn: Vec<Value> = events
                    .iter()
                    .filter(|e| e.turn == m.turn)
                    .filter_map(|e| serde_json::from_str(&e.json).ok())
                    .collect();
                let taken = of_turn.iter().position(|e: &Value| {
                    e["kind"] == "message"
                        && e["role"] == "user"
                        && e["text"]
                            .as_str()
                            .is_some_and(|t| t.contains(m.text.as_str()))
                });
                match taken {
                    None => {
                        WAITING.clone_into(&mut m.state);
                        m.turn = 0;
                        true
                    }
                    Some(at) if of_turn.len() > at + 1 => false,
                    Some(_) => {
                        UNCERTAIN.clone_into(&mut m.state);
                        true
                    }
                }
            });
            line.revision += 1;
            self.with_store(|store| store.put_line(&id, &line))?;
        }
        Ok(())
    }
}
