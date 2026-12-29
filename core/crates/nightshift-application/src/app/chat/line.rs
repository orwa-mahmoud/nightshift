//! A conversation's line: the messages the person wrote while the agent was busy. The app's
//! store keeps it with the conversation, so every window and a restart see the same line. One
//! message goes out when a turn ends, or all of them together, as the person chose. A message is
//! marked as going out before it is handed to the agent and leaves the line only once the
//! conversation holds it, so after a crash the app knows which message it cannot vouch for, and
//! never sends that one again by itself.

use crate::system::app_store::{Line, Queued};
use serde_json::{json, Value};

use super::{Chat, ChatError, Event};

/// A message waits its turn.
pub const WAITING: &str = "waiting";
/// It is being handed to the agent.
pub const SENDING: &str = "sending";
/// It may or may not have reached the agent: the app stopped while it was going out.
pub const UNCERTAIN: &str = "uncertain";
/// A file it carries was gone, or could not go, when its turn came. It holds the line behind it
/// until the person changes, settles or removes it; nothing of it is sent in part.
pub const HELD: &str = "held";
/// One message goes at the end of each turn.
pub const EACH: &str = "each";
/// All waiting messages go together as one turn.
pub const TOGETHER: &str = "together";

/// One change to a conversation's line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineChange {
    Add {
        text: String,
        attachments: Vec<String>,
    },
    /// New words, and the attachments it carries when they are named: the list is replaced.
    Edit {
        id: String,
        text: String,
        attachments: Option<Vec<String>>,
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
    /// To the front of the line: its agent cannot be redirected in the middle of a turn, or
    /// answers in another app.
    Next,
}

impl Chat {
    /// The line as the contract shapes it, each message with what it carries as it stands now.
    #[must_use]
    pub fn line_view(&self, id: &str, line: &Line) -> Value {
        json!({
            "revision": line.revision,
            "mode": line.mode,
            "messages": line.messages.iter().map(|m| json!({
                "id": m.id, "text": m.text, "state": m.state,
                "attachments": self.views(id, &m.attachments),
            })).collect::<Vec<_>>(),
        })
    }

    fn stale(&self, id: &str, line: &Line) -> ChatError {
        ChatError::Stale(self.line_view(id, line))
    }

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
            self.publish(
                &summary,
                &Event::Line,
                None,
                &crate::system::clock::utc_millis(),
            );
        }
        Ok(line)
    }

    /// Whether the conversation's agent is in the middle of a turn.
    pub(in crate::app) fn in_turn(&self, id: &str) -> bool {
        self.lock()
            .get(id)
            .is_some_and(|l| l.thread.in_turn && l.agent.is_some())
    }

    /// Take the person's message: into the conversation when the agent is free, into the line
    /// while it is busy, in this app or another one. `true` when it went into the line.
    ///
    /// # Errors
    /// No such session, an empty message, or the agent cannot start.
    pub fn say(&self, id: &str, text: &str) -> Result<bool, ChatError> {
        self.say_with(id, text, &[], true)
    }

    /// [`Chat::say`], with the attachments the message carries, by id.
    ///
    /// # Errors
    /// As [`Chat::say`]; an attachment of another conversation; or, for a message that goes at
    /// once, an attachment that is gone or that the agent cannot take.
    pub fn say_with(
        &self,
        id: &str,
        text: &str,
        attachments: &[String],
        by_person: bool,
    ) -> Result<bool, ChatError> {
        Self::has_content(text, attachments)?;
        self.hear_sign(id, text, by_person);
        let in_turn = self.in_turn(id);
        let elsewhere = !in_turn && self.answers_elsewhere(id)?;
        if !in_turn && !elsewhere {
            self.send_with(id, text, attachments)?;
            return Ok(false);
        }
        self.change_line(
            id,
            LineChange::Add {
                text: text.to_owned(),
                attachments: attachments.to_vec(),
            },
            None,
        )?;
        if elsewhere {
            self.waits_for_another(id);
        }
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
            return Err(self.stale(id, &line));
        }
        let at = |line: &Line, wanted: &str| {
            line.messages
                .iter()
                .position(|m| m.id == wanted)
                .ok_or_else(|| ChatError::Invalid(format!("the line holds no message {wanted}")))
        };
        match change {
            LineChange::Add { text, attachments } => {
                Self::has_content(&text, &attachments)?;
                self.check_attachments(id, &attachments)?;
                line.messages.push(Queued {
                    id: crate::record::ids::random_id(),
                    text,
                    state: WAITING.to_owned(),
                    turn: 0,
                    attachments,
                });
            }
            LineChange::Edit {
                id: message,
                text,
                attachments,
            } => {
                let i = at(&line, &message)?;
                let carried = attachments.unwrap_or_else(|| line.messages[i].attachments.clone());
                Self::has_content(&text, &carried)?;
                self.check_attachments(id, &carried)?;
                let m = &mut line.messages[i];
                m.text = text;
                m.attachments = carried;
                // A held message the person changed is tried again when its turn comes.
                if m.state == HELD {
                    WAITING.clone_into(&mut m.state);
                }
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
    /// otherwise, and while another app runs the turn, to the front of the line, to go when the
    /// turn ends.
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
        let carried = line.messages[i].attachments.clone();
        let message = line.messages[i].id.clone();
        let elsewhere = running.is_none() && self.answers_elsewhere(id)?;
        match running {
            here if elsewhere || here.as_ref().is_some_and(|agent| !agent.redirects()) => {
                let moved = line.messages.remove(i);
                line.messages.insert(0, moved);
                Ok((self.keep_line(id, line)?, Some(Went::Next)))
            }
            Some(agent) => {
                let outgoing = match self.outgoing(id, &text, &carried) {
                    Ok(o) => o,
                    Err(e) => return Err(self.hold(id, line, &message, e)),
                };
                let brief = self.act(id, false)?;
                self.going_out(id, &mut line, std::slice::from_ref(&message))?;
                // The conversation holds the message before the agent does, so nothing the app
                // handed over is ever missing from the thread.
                self.record_message(id, &outgoing);
                agent.redirect(&Self::briefed(&outgoing, brief.as_deref()));
                Ok((self.gone(id, &[message])?, Some(Went::Now)))
            }
            None => {
                self.going_out(id, &mut line, std::slice::from_ref(&message))?;
                match self.send_with(id, &text, &carried) {
                    Ok(()) => Ok((self.gone(id, &[message])?, Some(Went::Now))),
                    Err(e @ ChatError::Refused(_)) => {
                        let line = self.with_store(|store| store.line(id))?;
                        Err(self.hold(id, line, &message, e))
                    }
                    Err(e) => {
                        self.back_to_waiting(id, &[message]);
                        Err(e)
                    }
                }
            }
        }
    }

    /// A message whose attachments cannot go is held where it is, and the reason is passed on.
    /// Any other failure is passed on as it is.
    fn hold(&self, id: &str, mut line: Line, message: &str, why: ChatError) -> ChatError {
        if !matches!(why, ChatError::Refused(_)) {
            return why;
        }
        let _held = self.hold_lines();
        if let Some(m) = line.messages.iter_mut().find(|m| m.id == message) {
            HELD.clone_into(&mut m.state);
            m.turn = 0;
        }
        if let Err(e) = self.keep_line(id, line) {
            eprintln!(
                "ns ui: a message of {id} whose attachment cannot go could not be held: {e:?}"
            );
        }
        why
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
            let guard = self.hold_lines();
            let Ok(mut line) = self.with_store(|store| store.line(id)) else {
                return;
            };
            // A held message keeps the line behind it, so nothing overtakes it.
            let mut picked: Vec<(String, String, Vec<String>)> = line
                .messages
                .iter()
                .take_while(|m| m.state != HELD)
                .filter(|m| m.state == WAITING)
                .map(|m| (m.id.clone(), m.text.clone(), m.attachments.clone()))
                .collect();
            if line.mode != TOGETHER {
                picked.truncate(1);
            }
            // Each one is checked on its own, so the one that cannot go is the one held, and
            // those before it still go.
            let refused = picked
                .iter()
                .enumerate()
                .find_map(|(at, (m, text, carried))| {
                    self.outgoing(id, text, carried)
                        .err()
                        .map(|why| (at, m.clone(), why))
                });
            if let Some((at, message, why)) = refused {
                picked.truncate(at);
                eprintln!("ns ui: a waiting message of {id} is held: {why:?}");
                if picked.is_empty() {
                    drop(guard);
                    self.hold(id, line, &message, why);
                    return;
                }
                if let Some(m) = line.messages.iter_mut().find(|m| m.id == message) {
                    HELD.clone_into(&mut m.state);
                }
            }
            if picked.is_empty() {
                return;
            }
            let ids: Vec<String> = picked.iter().map(|(m, _, _)| m.clone()).collect();
            if let Err(e) = self.going_out(id, &mut line, &ids) {
                eprintln!(
                    "ns ui: the next message of {id} could not be marked as going out: {e:?}"
                );
                return;
            }
            picked
        };
        let ids: Vec<String> = picked.iter().map(|(m, _, _)| m.clone()).collect();
        let text = picked
            .iter()
            .map(|(_, t, _)| t.as_str())
            .filter(|t| !t.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let carried: Vec<String> = picked.iter().flat_map(|(_, _, a)| a.clone()).collect();
        match self.send_with(id, &text, &carried) {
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
