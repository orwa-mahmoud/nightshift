//! Stopping conversations: one, all of them, the idle ones, and compacting one so it keeps its room.

use super::{Agent, Answer, Arc, Chat, ChatError, State};

impl Chat {
    /// End one session's agent, as closing the app would; its transcript stays.
    ///
    /// # Errors
    /// No such session.
    pub fn stop_session(&self, id: &str) -> Result<(), ChatError> {
        let agent = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            for (_, p) in std::mem::take(&mut l.pending) {
                drop(p.reply.send(Answer::Deny("The turn was stopped.".into())));
            }
            l.agent.take()
        };
        self.bridge.withdraw(id, false);
        if let Some(a) = agent {
            a.stop();
        }
        Ok(())
    }

    /// Ask the session's host to cut the conversation down to a summary now. A host that takes
    /// the request as a message gets it as one, in the line while a turn runs; a host with a
    /// request of its own gets that.
    ///
    /// # Errors
    /// No such session, or its host has no way to compact on request, or cannot just now.
    pub fn compact(&self, id: &str) -> Result<(), ChatError> {
        let (host, agent) = {
            let s = self.lock();
            let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (l.stored.summary.host.clone(), l.agent.clone())
        };
        match crate::host_registry::chat_compact(&host) {
            None => Err(ChatError::Invalid(format!(
                "{host} has no way to compact a conversation on request"
            ))),
            Some(crate::host_registry::Compact::Message(text)) => self.say(id, &text).map(drop),
            Some(crate::host_registry::Compact::Request) => {
                if agent.is_some_and(|a| a.compact()) {
                    Ok(())
                } else {
                    Err(ChatError::Invalid(format!(
                        "{host} is not running this conversation now; send a message, then compact"
                    )))
                }
            }
        }
    }

    /// End every agent.
    pub fn stop_all(&self) {
        let ids: Vec<String> = self.lock().keys().cloned().collect();
        for id in ids {
            if let Err(e) = self.stop_session(&id) {
                eprintln!("ns ui: stopping the chat {id} failed: {e:?}");
            }
        }
    }

    pub(super) fn stop_idle(&self) {
        // The person's idle stop, read each time so a change applies at once; none set keeps every
        // agent running. Settings that cannot be read stop nothing.
        let after = match self.person_settings() {
            Ok(settings) => crate::app::settings::idle_stop(&settings),
            Err(e) => {
                eprintln!("ns ui: the idle stop was not read, so no idle agent was stopped: {e:?}");
                None
            }
        };
        let Some(after) = after else { return };
        let due: Vec<(String, Arc<dyn Agent>)> = {
            let mut s = self.lock();
            s.iter_mut()
                .filter(|(_, l)| {
                    l.pending.is_empty()
                        && l.stored.summary.state == State::Idle
                        && l.idle_since.is_some_and(|t| t.elapsed() >= after)
                })
                .filter_map(|(id, l)| {
                    let a = l.agent.clone()?;
                    l.stopping_idle = true;
                    l.idle_since = None;
                    Some((id.clone(), a))
                })
                .collect()
        };
        for (_, agent) in due {
            agent.stop();
        }
    }
}
