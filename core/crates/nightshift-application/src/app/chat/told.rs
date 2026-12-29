//! What a conversation's agent is told besides the person's messages, as far as this app tells it.

use std::path::PathBuf;

use nightshift_domain::chosen_skills::Chosen;

use super::{Chat, ChatError};

/// A conversation, and what this app gave its agent.
pub struct ChatTold {
    pub host: String,
    pub connection: Option<String>,
    pub folder: PathBuf,
    /// The host's own conversation; `None` until a first message starts it.
    pub host_session: Option<String>,
    /// What it is told as it starts: what the conversation is for and may do.
    pub purpose: String,
    /// The character it acts as, as its agent is told of it.
    pub character: Option<String>,
    /// The skills the person chose that it was given with a message.
    pub skills: Vec<Chosen>,
}

impl Chat {
    /// What the agent of the conversation `id` is told.
    ///
    /// # Errors
    /// No such session, or its records cannot be read.
    pub fn told(&self, id: &str) -> Result<ChatTold, ChatError> {
        let (stored, is_scheduled) = {
            let sessions = self.lock();
            let live = sessions
                .get(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            (live.stored.clone(), live.unattended.is_some())
        };
        let character = stored
            .character(&self.book()?)
            .map(|(character, _)| self.brief_of(character))
            .transpose()?;
        Ok(ChatTold {
            purpose: Self::instructions_for(&stored.summary, is_scheduled),
            character,
            skills: self.chosen(&self.told_skills(id)?)?,
            folder: PathBuf::from(stored.cwd),
            host_session: stored.host_session,
            connection: stored.summary.connection,
            host: stored.summary.host,
        })
    }
}
