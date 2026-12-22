//! Turns another app on the same store began and left without an end. An app that ends while its
//! agent answers writes no end, and its agent still finishes the command in its hands; an app that
//! runs beside this one may be in the middle of its turn. A turn is closed here only when neither
//! its app nor that app's agents run any more.

use nightshift_infra::agent_process;
use nightshift_infra::app_store::KeptEvent;
use serde_json::Value;

use super::{now, Chat, ChatError, Event};

/// Whether the turn of the last of `events` has ended.
fn ended(events: &[KeptEvent]) -> bool {
    let is_end = |e: &KeptEvent| {
        serde_json::from_str::<Value>(&e.json)
            .is_ok_and(|v| v["kind"] == "turn-end" || v["kind"] == "interrupted")
    };
    events
        .last()
        .is_some_and(|last| events.iter().any(|e| e.turn == last.turn && is_end(e)))
}

impl Chat {
    /// Note which of the conversations kept as `working` hold a turn without an end, and look at
    /// each.
    pub(super) fn find_left_open(&self, working: &[String]) -> Result<(), ChatError> {
        for id in working {
            let events = self.with_store(|store| store.events(id, 0))?;
            if let Some(l) = self.lock().get_mut(id) {
                l.left_open = !events.is_empty() && !ended(&events);
            }
        }
        self.look_at_left_open();
        Ok(())
    }

    /// Follow every turn another app left open, and close those nothing works on any more.
    pub(super) fn look_at_left_open(&self) {
        let left: Vec<(String, Option<String>)> = self
            .lock()
            .iter()
            .filter(|(_, l)| l.left_open)
            .map(|(id, l)| (id.clone(), l.stored.app.clone()))
            .collect();
        for (id, app) in left {
            // Asked before the events are read: once neither runs, nothing more is kept.
            let at_work = app.as_deref().is_some_and(agent_process::app_runs)
                || agent_process::agent_at_work(app.as_deref());
            match self.follow(&id) {
                Ok(true) if !at_work => self.close_left_open(&id),
                Ok(_) => {}
                Err(e) => eprintln!("ns ui: the open turn of {id} could not be followed: {e:?}"),
            }
        }
    }

    /// Bring a conversation whose turn another app left open up to date with what that app has
    /// kept since; whether that turn is open still.
    fn follow(&self, id: &str) -> Result<bool, ChatError> {
        let seen = match self.lock().get(id) {
            Some(l) if l.left_open => l.thread.seq,
            _ => return Ok(false),
        };
        let new = self.with_store(|store| store.events(id, seen))?;
        let Some(last) = new.last() else {
            return Ok(true);
        };
        let (summary, open) = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id).filter(|l| l.left_open) else {
                return Ok(false);
            };
            l.thread.seq = last.seq;
            l.thread.turn = last.turn;
            l.left_open = !ended(&new);
            (l.stored.summary.clone(), l.left_open)
        };
        // The other app's events never reached this one's screens: they read the conversation again.
        self.publish(&summary, &Event::State(summary.state), None, &now());
        Ok(open)
    }

    /// Whether another app that runs now is in the middle of the conversation's turn.
    pub(super) fn answers_elsewhere(&self, id: &str) -> Result<bool, ChatError> {
        if !self.follow(id)? {
            return Ok(false);
        }
        let app = self.lock().get(id).and_then(|l| l.stored.app.clone());
        Ok(app.as_deref().is_some_and(agent_process::app_runs))
    }

    /// Close the turn another app left open, when the conversation holds one: its reply broke off.
    pub(super) fn close_left_open(&self, id: &str) {
        let event = Event::Interrupted {
            text: String::new(),
        };
        let at = now();
        let (summary, seq, turn) = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id).filter(|l| l.left_open) else {
                return;
            };
            l.left_open = false;
            l.thread.advance(&event);
            (l.stored.summary.clone(), l.thread.seq, l.thread.turn)
        };
        self.publish(&summary, &event, Some((seq, turn)), &at);
        self.keep_event(id, &event, &summary, seq, turn, &at);
    }
}
