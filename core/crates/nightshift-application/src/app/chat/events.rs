//! A conversation's events: what reaches the screen, what is kept in its record and transcript,
//! and how its state moves as the agent works.

use crate::crew::agent_process;
use crate::system::app_store::KeptEvent;

use std::sync::mpsc;

use super::{domain, json, value, Chat, Event, State, Summary, Value};

impl Chat {
    pub(super) fn event_json(event: &Event) -> Value {
        event.to_json(|s| value("SESSION_STATES", s.key()).to_owned())
    }

    /// Publish an event to the screens. `place` is its number in the conversation and its turn;
    /// a state has none, since it is where the session stands and not part of what was said.
    pub(super) fn publish(
        &self,
        summary: &Summary,
        event: &Event,
        place: Option<(i64, i64)>,
        at: &str,
    ) {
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

    /// Tell whoever waits on the session how `turn` ended, by outcome key; one who waits for a
    /// later turn goes on waiting. `None` ends the wait whichever turn it is for.
    pub(super) fn settle(&self, id: &str, turn: Option<i64>, outcome: &'static str) {
        let watcher = {
            let mut all = self
                .watchers
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let due = all
                .get(id)
                .is_some_and(|(from, _)| turn.is_none_or(|turn| turn >= *from));
            due.then(|| all.remove(id)).flatten()
        };
        if let Some((_, w)) = watcher {
            if w.send(outcome).is_err() {
                eprintln!(
                    "ns ui: the scheduled prompt of {id} stopped listening before its turn ended"
                );
            }
        }
    }

    /// Hear once how the turn the session is in ends, or its next one when it is in none: `done`,
    /// `failed` or `stopped`.
    #[must_use]
    pub fn watch(&self, id: &str) -> mpsc::Receiver<&'static str> {
        let (tx, rx) = mpsc::channel();
        let from = self
            .lock()
            .get(id)
            .map_or(0, |l| l.thread.turn + i64::from(!l.thread.in_turn));
        self.watchers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.to_owned(), (from, tx));
        rx
    }

    pub(super) fn record(&self, id: &str, event: &Event) {
        self.record_from(id, None, event);
    }

    /// Take one event into the conversation: number it, publish it, and keep it unless it only
    /// passes by. `launched` names the agent launch it came from; one from a launch that is no
    /// longer the current one is dropped.
    pub(super) fn record_from(&self, id: &str, launched: Option<u64>, event: &Event) {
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
        // A reply the host cut off, such as by a sign-in that ran out, is kept as far as it got.
        if matches!(
            event,
            Event::SignInNeeded
                | Event::TrustNeeded { .. }
                | Event::Error(_)
                | Event::TurnEnd { is_error: true, .. }
        ) {
            let text = self
                .lock()
                .get_mut(id)
                .map_or_default(|l| std::mem::take(&mut l.thread.partial));
            if !text.trim().is_empty() {
                self.take(
                    id,
                    &Event::Message {
                        assistant: true,
                        text,
                    },
                );
            }
        }
        self.take(id, event);
    }

    pub(super) fn take(&self, id: &str, event: &Event) {
        if matches!(event, Event::TurnEnd { .. }) {
            self.keep_unsettled_context(id);
        }
        if let Event::State(s) = event {
            if *s == State::Ended {
                self.settle(id, None, "stopped");
            }
            self.take_state(id, *s);
            return;
        }
        let at = crate::system::clock::utc_millis();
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
        self.keep_event(id, event, seq, turn, &at);
        // The turn is over: the person's late answers go next, then what waits in the line, unless the person has to act
        // first; those messages would be refused as this one was, so they keep waiting.
        if let Event::TurnEnd { is_error, .. } = event {
            if !self.let_held_back_go(id) && !self.tell_answers(id) {
                self.send_waiting(id);
            }
            // Whoever hears of the end finds the turn kept, and the next one begun when one waited.
            self.settle(id, Some(turn), if *is_error { "failed" } else { "done" });
        }
    }

    /// Let go of an agent whose turn was refused until the person acts; whether it was. It may hold
    /// its old sign-in or trust for as long as it runs, so the next message starts one that reads
    /// them as they are then and resumes the same conversation.
    fn let_held_back_go(&self, id: &str) -> bool {
        let agent = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else { return false };
            if !std::mem::take(&mut l.thread.held_back) {
                return false;
            }
            l.thread.launch += 1;
            l.agent.take()
        };
        self.set_state(id, State::Idle);
        if let Some(agent) = agent {
            // Its output is read on this thread, so waiting for its exit happens on another.
            std::thread::spawn(move || agent.stop());
        }
        true
    }

    /// A turn that ends keeps the last report of the room it took, when one arrived while it ran
    /// and was not kept yet.
    pub(super) fn keep_unsettled_context(&self, id: &str) {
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
    pub(super) fn take_state(&self, id: &str, state: State) {
        let began_again =
            state == State::Idle && self.lock().get(id).is_some_and(|l| l.thread.in_turn);
        if !began_again {
            self.set_state(id, state);
        }
    }

    /// Keeps an event that does not pass by: in the store, numbered, and as transcript lines.
    pub(super) fn keep_event(&self, id: &str, event: &Event, seq: i64, turn: i64, at: &str) {
        let kept = Self::kept(event, seq, turn, at);
        let ends = matches!(event, Event::TurnEnd { .. } | Event::Interrupted { .. });
        let written = self.with_store(|store| {
            if ends && store.end_turn(id, agent_process::this_app(), Some(&kept))? {
                return Ok(());
            }
            store.append_event(id, &kept)
        });
        if let Err(e) = written {
            eprintln!("ns ui: keeping a chat event of {id} failed: {e:?}");
        }
        self.transcribe(id, event, at);
    }

    /// The event as the store keeps it.
    pub(super) fn kept(event: &Event, seq: i64, turn: i64, at: &str) -> KeptEvent {
        KeptEvent {
            seq,
            turn,
            at: at.to_owned(),
            json: Self::event_json(event).to_string(),
        }
    }

    /// Keeps an event as lines of the conversation's transcript.
    pub(super) fn transcribe(&self, id: &str, event: &Event, at: &str) {
        let Ok(summary) = self.session(id) else {
            return;
        };
        if matches!(
            event,
            Event::TurnEnd {
                is_error: true,
                text
            } if text.is_empty()
        ) && self.held_note_before(id)
        {
            return;
        }
        let lines = domain::transcript_lines(event, at, &summary.host);
        if !lines.is_empty() {
            if let Err(e) = self.append(id, &lines) {
                eprintln!("ns ui: recording a chat event of {id} failed: {e:?}");
            }
        }
    }

    /// Whether the event kept just before this one, in the same turn, is a trust or sign-in note.
    fn held_note_before(&self, id: &str) -> bool {
        let Ok(events) = self.with_store(|store| store.events(id, 0)) else {
            return false;
        };
        let Some(current) = events.last() else {
            return false;
        };
        let Some(previous) = events.len().checked_sub(2).and_then(|at| events.get(at)) else {
            return false;
        };
        if previous.turn != current.turn {
            return false;
        }
        let Ok(kept) = serde_json::from_str::<Value>(&previous.json) else {
            return false;
        };
        matches!(
            kept.get("kind").and_then(Value::as_str),
            Some("trust-needed" | "sign-in-needed")
        )
    }

    pub(super) fn set_state(&self, id: &str, state: State) {
        if state == State::Ended {
            self.settle(id, None, "stopped");
        }
        let changed = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else { return };
            l.idle_since =
                (state == State::Idle && l.agent.is_some()).then(crate::system::clock::instant);
            if l.stored.summary.state == state {
                return;
            }
            l.stored.summary.state = state;
            l.stored.summary.clone()
        };
        self.publish(
            &changed,
            &Event::State(state),
            None,
            &crate::system::clock::utc_millis(),
        );
    }
}
