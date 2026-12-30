//! Renaming a conversation, and deleting the app's copy of one.

use serde_json::json;

use super::{value, Chat, ChatError, Event, State, Summary};

/// The longest name a conversation is given.
const NAME_CHARS: usize = 200;

impl Chat {
    /// Call the conversation `title` from now on.
    ///
    /// # Errors
    /// No such session, an empty name or one too long, or a record that cannot be written.
    pub fn rename(&self, id: &str, title: &str) -> Result<Summary, ChatError> {
        let title = nightshift_domain::line_ends::one_line(title);
        if title.is_empty() || title.chars().count() > NAME_CHARS {
            return Err(ChatError::Invalid(format!(
                "a conversation's name is 1 to {NAME_CHARS} characters"
            )));
        }
        let stored = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            l.stored.summary.title = title;
            l.stored.clone()
        };
        self.save(&stored)?;
        let summary = stored.summary;
        self.publish(
            &summary,
            &Event::State(summary.state),
            None,
            &crate::system::clock::utc_millis(),
        );
        Ok(summary)
    }

    /// Delete the app's copy of the conversation: its history, its waiting messages and the files
    /// sent with it. What its agent's own program kept, and every record of a shift, stay.
    ///
    /// # Errors
    /// No such session, its agent is answering, or the copy could not be removed.
    pub fn delete(&self, id: &str) -> Result<(), ChatError> {
        {
            let s = self.lock();
            let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            let state = l.stored.summary.state;
            if matches!(state, State::Working | State::Starting) || !l.pending.is_empty() {
                return Err(ChatError::Answering);
            }
        }
        self.bridge.withdraw(id, true);
        // Off the list first, so nothing its agent still says is kept again.
        let agent = self.lock().remove(id).and_then(|l| l.agent);
        if let Some(agent) = agent {
            agent.stop();
        }
        self.with_store(|store| store.remove_session(id))?;
        for (what, gone) in [
            (
                "attachments",
                crate::system::fs::remove_dir_all(self.attachments_folder(id)),
            ),
            (
                "instructions",
                crate::system::fs::remove_file(self.instructions_file(id)),
            ),
        ] {
            match gone {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    eprintln!("ns ui: the {what} of the deleted conversation {id} stayed: {e}");
                }
                _ => {}
            }
        }
        self.sink.publish(&json!({
            "type": value("EVENT_TYPES", "chatDeleted"), "sessionId": id, "at": crate::system::clock::utc_millis(),
        }));
        Ok(())
    }
}
