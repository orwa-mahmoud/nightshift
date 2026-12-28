//! Turns another app on the same store holds. The store says which app runs a conversation's turn,
//! from before the turn's message is kept until its end is. An app that ends while its agent
//! answers writes no end, and its agent still finishes the command in its hands; an app that runs
//! beside this one may be in the middle of its turn. A turn is closed here only when neither its
//! app nor that app's agents run any more, and only while that app still holds it.

use crate::crew::agent_process::{agent_at_work, app_runs, this_app};
use crate::system::app_store::KeptEvent;
use serde_json::Value;

use super::{Chat, ChatError, Event};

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
    /// Take the conversation's turn for this app, up to date with what others kept of it.
    pub(super) fn take_turn(&self, id: &str) -> Result<(), ChatError> {
        if self.answers_elsewhere(id)?
            || !self.with_store(|store| store.take_turn(id, this_app()))?
        {
            return Err(ChatError::Answering);
        }
        Ok(())
    }

    /// Give back a turn this app took whose agent could not start: it has no end to keep.
    pub(super) fn let_turn_go(&self, id: &str) {
        if let Err(e) = self.with_store(|store| store.end_turn(id, this_app(), None)) {
            eprintln!("ns ui: the turn of {id} that did not start is still held: {e:?}");
        }
    }

    /// Follow every turn another app holds or has ended since the last look, and carry on from
    /// those that are over. This app numbers an event before it keeps it, so a conversation that
    /// keeps a later one than this app knows was written by another.
    pub(super) fn look_at_left_open(&self) {
        let read = self.with_store(|store| Ok((store.held_turns()?, store.last_events()?)));
        let (held, last) = match read {
            Ok(read) => read,
            Err(e) => {
                eprintln!("ns ui: the turns other apps hold could not be read: {e:?}");
                return;
            }
        };
        let elsewhere: Vec<String> = self
            .lock()
            .iter()
            .filter(|(id, l)| {
                l.elsewhere.is_some()
                    || l.wrote_meanwhile
                    || held.get(*id).is_some_and(|app| app != this_app())
                    || last.get(*id).is_some_and(|seq| *seq > l.thread.seq)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in elsewhere {
            match self.follow(&id) {
                Ok(true) => {}
                Ok(false) => self.carry_on(&id),
                Err(e) => eprintln!("ns ui: the open turn of {id} could not be followed: {e:?}"),
            }
        }
    }

    /// The turn another app held is over: what the person wrote here meanwhile goes now.
    fn carry_on(&self, id: &str) {
        let wrote = self
            .lock()
            .get_mut(id)
            .is_some_and(|l| std::mem::take(&mut l.wrote_meanwhile));
        if wrote && !self.in_turn(id) {
            self.send_waiting(id);
        }
    }

    /// Whether a message has to wait for another app: one holds the conversation's turn, or what
    /// the person wrote while one did has not gone yet.
    pub(super) fn answers_elsewhere(&self, id: &str) -> Result<bool, ChatError> {
        Ok(self.follow(id)? || self.lock().get(id).is_some_and(|l| l.wrote_meanwhile))
    }

    /// The person's message went into the line because another app holds the turn.
    pub(super) fn waits_for_another(&self, id: &str) {
        if let Some(l) = self.lock().get_mut(id) {
            l.wrote_meanwhile = true;
        }
    }

    /// Bring the conversation up to date with what other apps kept, closing a turn nothing works
    /// on any more. Whether another app holds its turn still.
    fn follow(&self, id: &str) -> Result<bool, ChatError> {
        let holder = self
            .with_store(|store| store.held_turns())?
            .remove(id)
            .filter(|app| app != this_app());
        // Asked before the events are read: once nothing works on the turn, nothing more is kept.
        let at_work = match &holder {
            Some(app) => self.works_on(id, app)?,
            None => false,
        };
        if let Some(app) = holder.as_deref().filter(|_| !at_work) {
            self.close(id, app)?;
        }
        self.catch_up(id)?;
        if let Some(l) = self.lock().get_mut(id) {
            let held = std::mem::replace(&mut l.elsewhere, holder.filter(|_| at_work));
            // An app that runs sends what waits itself, once its turn is over.
            if !at_work && held.is_some_and(|app| app_runs(&app)) {
                l.wrote_meanwhile = false;
            }
        }
        Ok(at_work)
    }

    /// Whether `app` still works on the turn it holds, itself or through an agent it started. A
    /// turn whose app no record names is over once it has its end.
    fn works_on(&self, id: &str, app: &str) -> Result<bool, ChatError> {
        if app.is_empty() {
            let events = self.with_store(|store| store.events(id, 0))?;
            return Ok(!ended(&events) && agent_at_work(&self.folder, None));
        }
        Ok(app_runs(app) || agent_at_work(&self.folder, Some(app)))
    }

    /// Close the turn `app` left, unless another look did: its reply broke off.
    fn close(&self, id: &str, app: &str) -> Result<(), ChatError> {
        let events = self.with_store(|store| store.events(id, 0))?;
        let at = crate::system::clock::utc_millis();
        let broke_off = Event::Interrupted {
            text: String::new(),
        };
        let end = events
            .last()
            .filter(|_| !ended(&events))
            .map(|last| Self::kept(&broke_off, last.seq + 1, last.turn, &at));
        if self.with_store(|store| store.end_turn(id, app, end.as_ref()))? && end.is_some() {
            self.transcribe(id, &broke_off, &at);
        }
        Ok(())
    }

    /// Take up what other apps kept of the conversation since this one last looked.
    fn catch_up(&self, id: &str) -> Result<(), ChatError> {
        let Some(seen) = self.lock().get(id).map(|l| l.thread.seq) else {
            return Ok(());
        };
        let new = self.with_store(|store| store.events(id, seen))?;
        let Some(last) = new.last() else {
            return Ok(());
        };
        let summary = {
            let mut s = self.lock();
            // Its own agent may have moved it on since.
            let Some(l) = s.get_mut(id).filter(|l| l.thread.seq < last.seq) else {
                return Ok(());
            };
            l.thread.seq = last.seq;
            l.thread.turn = last.turn;
            l.stored.summary.clone()
        };
        // The other app's events never reached this one's screens: they read the conversation again.
        self.publish(
            &summary,
            &Event::State(summary.state),
            None,
            &crate::system::clock::utc_millis(),
        );
        Ok(())
    }
}
