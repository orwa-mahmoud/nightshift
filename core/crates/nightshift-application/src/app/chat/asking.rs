//! What the person is asked before the conversation's agent changes a record: which changes they
//! are asked about, and what they answered.

use nightshift_domain::attachment::Outgoing;
use nightshift_domain::chat::ApprovalAnswered;
use nightshift_domain::delegation::AskBefore;

use super::super::catalog::Conversations;
use super::{Chat, ChatError, Event, State, Summary};

impl Chat {
    /// Set which of the agent's changes the person is asked about first in this conversation; a
    /// change that already waits goes ahead when they are no longer asked about it. Only the
    /// person's own click reaches this.
    ///
    /// # Errors
    /// No such session, or its record cannot be kept.
    pub fn ask_before(&self, id: &str, asks: AskBefore) -> Result<Summary, ChatError> {
        let stored = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            l.stored.summary.ask_before = asks;
            l.stored.clone()
        };
        self.save(&stored)?;
        self.publish(
            &stored.summary,
            &Event::State(stored.summary.state),
            None,
            &crate::system::clock::utc_millis(),
        );
        if let Err(e) = self.bridge.reconsider() {
            eprintln!("ns ui: a change the conversation {id} asks no more about still waits: {e}");
        }
        Ok(stored.summary)
    }

    /// The conversations whose agent waits for the person on a permission or a question of its
    /// own, by id.
    #[must_use]
    pub fn asking(&self) -> Vec<String> {
        self.lock()
            .iter()
            .filter(|(_, l)| !l.pending.is_empty())
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Tell the agent, as a turn of its own, the answers it did not wait for; whether there were
    /// any to tell.
    pub(super) fn tell_answers(&self, id: &str) -> bool {
        let waiting = self
            .lock()
            .get(id)
            .is_some_and(|l| !l.untold.is_empty() && (!l.thread.in_turn || l.agent.is_none()));
        if !waiting {
            return false;
        }
        if let Err(e) = self.hand_over(id, &Outgoing::default(), false) {
            eprintln!("ns ui: the person's answer was not told to the agent of {id}: {e:?}");
            self.record(id, &Event::Error(format!("{e:?}")));
            self.set_state(id, State::Idle);
        }
        true
    }
}

impl Conversations for Chat {
    fn answered(&self, session: &str, answered: ApprovalAnswered, told: Option<String>) {
        self.record(session, &Event::Approval(answered));
        let Some(told) = told else { return };
        if let Some(l) = self.lock().get_mut(session) {
            l.untold.push(told);
        }
        // An agent may take a while to start, and the screen waits for this answer.
        if let Some(chat) = self.me.upgrade() {
            let id = session.to_owned();
            std::thread::spawn(move || chat.tell_answers(&id));
        }
    }
}
