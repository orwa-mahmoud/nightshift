//! The skills the person chose for a conversation: which it can take, and what its agent is told of
//! them with the next message.

use std::path::PathBuf;

use nightshift_domain::chosen_skills::{self as domain, Chosen};
use nightshift_domain::skill::SkillRef;
use serde_json::Value;

use super::{Chat, ChatError, Event, Summary};

impl Chat {
    /// Whether a conversation that has the skills `had` can take `skills`. One it has already may be
    /// gone from its source, and is kept until the person takes it off.
    ///
    /// # Errors
    /// No source offers a skill that is added, or the skills cannot be read.
    pub fn check_skills(&self, skills: &[SkillRef], had: &[SkillRef]) -> Result<(), ChatError> {
        let added: Vec<SkillRef> = skills
            .iter()
            .filter(|s| !had.contains(s))
            .cloned()
            .collect();
        let (false, Some(source)) = (added.is_empty(), self.source()?) else {
            return Ok(());
        };
        match source.not_offered(&added).map_err(ChatError::Store)? {
            Some(why) => Err(ChatError::Invalid(why)),
            None => Ok(()),
        }
    }

    /// Choose the conversation's skills, all of them: one left out is taken off. Its agent is told
    /// with the next message.
    ///
    /// # Errors
    /// No such session, a skill it cannot take, or a record that cannot be kept.
    pub fn choose_skills(&self, id: &str, skills: Vec<SkillRef>) -> Result<Summary, ChatError> {
        self.check_skills(&skills, &self.session(id)?.skills)?;
        let mut chosen = Vec::with_capacity(skills.len());
        for skill in skills {
            if !chosen.contains(&skill) {
                chosen.push(skill);
            }
        }
        let stored = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            l.stored.summary.skills = chosen;
            l.stored.clone()
        };
        self.save(&stored)?;
        // The screens show the conversation as it is now, with nothing said in it.
        let summary = stored.summary;
        self.publish(
            &summary,
            &Event::State(summary.state),
            None,
            &crate::system::clock::utc_millis(),
        );
        Ok(summary)
    }

    /// The skills the agent was last told of.
    pub(super) fn told_skills(&self, id: &str) -> Result<Vec<SkillRef>, ChatError> {
        let last = self.with_store(|store| store.last_event_of(id, domain::EVENT_KIND))?;
        last.map_or_else(
            || Ok(Vec::new()),
            |json| {
                serde_json::from_str::<Value>(&json)
                    .map(|v| domain::from_json(&v["skills"]))
                    .map_err(|e| {
                        ChatError::Store(format!(
                            "a skills event of the conversation {id} cannot be read: {e}"
                        ))
                    })
            },
        )
    }

    /// Settle the conversation's skills from the message about to go, and record them when they
    /// changed. Answers what the agent is told before the message: what changed, or all of it when
    /// `afresh` the agent starts the conversation without its own memory of it.
    pub(super) fn tell_skills(&self, id: &str, afresh: bool) -> Result<Option<String>, ChatError> {
        let summary = self.session(id)?;
        let now = summary.skills;
        let was = self.told_skills(id)?;
        if was != now {
            self.record(id, &Event::Skills(now.clone()));
        } else if !afresh {
            return Ok(None);
        }
        let known = if afresh { Vec::new() } else { was };
        Ok(domain::brief(
            &known,
            &now,
            &self.chosen(&now)?,
            summary.purpose,
        ))
    }

    /// The skills of `refs` that can be given now, with their instructions.
    pub(super) fn chosen(&self, refs: &[SkillRef]) -> Result<Vec<Chosen>, ChatError> {
        match self.source()?.filter(|_| !refs.is_empty()) {
            Some(source) => source.chosen(refs).map_err(ChatError::Store),
            None => Ok(Vec::new()),
        }
    }

    /// The folders of the skills of `refs`, for the agent to read their other files in.
    pub(super) fn chosen_folders(&self, refs: &[SkillRef]) -> Result<Vec<PathBuf>, ChatError> {
        let chosen = self.chosen(refs)?;
        Ok(chosen.iter().map(|c| PathBuf::from(&c.folder)).collect())
    }
}
