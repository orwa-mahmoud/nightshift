//! A council's members: joining one, leaving one and renaming a member.

use super::opening::label_free;
use super::{from_chat, ChatError, CouncilError, Councils, Entry, Joining, Renaming};

impl Councils {
    /// A participant joins at any point; its first message tells it what its context setting names.
    ///
    /// # Errors
    /// No such council, or a seat that cannot hold a conversation.
    pub fn join(&self, id: &str, joining: &Joining) -> Result<String, CouncilError> {
        let council = self.with_council(id, |l| Ok(l.council.clone()))?;
        let plan = self.title(&council);
        let m = self.member(&council.project_id, &plan, joining, &council.members)?;
        let pid = m.p.id.clone();
        self.with_council(id, |l| {
            l.council.members.push(m);
            Ok(())
        })?;
        self.record(
            id,
            Entry::Joined {
                participant: pid.clone(),
            },
        );
        Ok(pid)
    }

    /// A participant leaves; what it said stays in the council's record, and a role only it had goes
    /// to whom the settings give it by default.
    ///
    /// # Errors
    /// No such council or participant.
    pub fn leave(&self, id: &str, participant: &str) -> Result<(), CouncilError> {
        let session = self.with_council(id, |l| {
            let m = l
                .council
                .members
                .iter_mut()
                .find(|m| m.p.id == participant && !m.p.left)
                .ok_or_else(|| CouncilError::Unknown(participant.to_owned()))?;
            m.p.left = true;
            let (gone, session) = (m.p.clone(), m.session.clone());
            l.council.settings = l.council.settings.clone().without(&gone);
            Ok(session)
        })?;
        self.record(
            id,
            Entry::Left {
                participant: participant.to_owned(),
            },
        );
        match self.chat.stop_session(&session) {
            Ok(()) | Err(ChatError::Unknown(_)) => Ok(()),
            Err(e) => Err(from_chat(e)),
        }
    }

    /// Rename a participant, put it in groups, or set what it alone is told.
    ///
    /// # Errors
    /// No such council or participant, or a label another participant has.
    pub fn rename(
        &self,
        id: &str,
        participant: &str,
        change: &Renaming,
    ) -> Result<(), CouncilError> {
        let character = match &change.character {
            None => None,
            Some(None) => Some(None),
            Some(Some(c)) => Some(Some(self.bound(c)?)),
        };
        let (council, session) = self.with_council(id, |l| {
            if let Some(label) = &change.label {
                label_free(&l.council.members, participant, label)?;
            }
            let m = l
                .council
                .members
                .iter_mut()
                .find(|m| m.p.id == participant)
                .ok_or_else(|| CouncilError::Unknown(participant.to_owned()))?;
            m.rename(change, character.as_ref());
            let session = m.session.clone();
            Ok((l.council.clone(), session))
        })?;
        if change.label.is_some() {
            let label = council.label(participant);
            self.name_conversation(&session, &self.title(&council), &label)?;
        }
        if let Some(bound) = character {
            self.chat
                .choose_character(&session, bound.map(|b| b.id))
                .map_err(from_chat)?;
        }
        self.keep(id);
        Ok(())
    }
}
