//! Scheduled prompts work as conversations, so their transcripts and questions show like any other.

use std::sync::Arc;

use nightshift_domain::character::Offered;

use super::super::schedules;
use super::super::skills::Skills;
use super::{Chat, ChatError};

/// What an agent is told of the skill `key` its prompt follows: where its instructions are when it
/// is one of the person's library, and its name alone when it is one the agent has itself.
fn skill_line(key: &str, offered: Option<&Offered>) -> String {
    offered.map_or_else(
        || format!("Follow the {key} skill."),
        |skill| {
            format!(
                "Follow the {key} skill: read its instructions in {} first; \
                 the files they mention are in that file's folder.",
                skill.file
            )
        },
    )
}

/// What a scheduled prompt asks: the prompt, the skill to follow, `offered` when the person's
/// library holds it, and the context the person gave.
#[must_use]
pub fn scheduled_message(
    s: &nightshift_domain::scheduled::Schedule,
    offered: Option<&Offered>,
) -> String {
    [
        s.prompt.clone().unwrap_or_default(),
        s.skill
            .as_deref()
            .map_or_else(String::new, |key| skill_line(key, offered)),
        s.context
            .as_ref()
            .map_or_else(String::new, |c| format!("Context:\n{c}")),
    ]
    .into_iter()
    .filter(|p| !p.is_empty())
    .collect::<Vec<_>>()
    .join("\n\n")
}

/// Scheduled prompts as chat sessions on the schedule's agent, in its project's folder, so their
/// transcripts and questions show in the app like any other.
pub struct ChatPrompts {
    pub chat: Arc<Chat>,
    /// The person's skills, one of which a prompt may follow.
    pub skills: Arc<Skills>,
}

impl schedules::Launcher for ChatPrompts {
    fn start_prompt(
        &self,
        s: &nightshift_domain::scheduled::Schedule,
    ) -> Result<schedules::PromptSession, String> {
        let seat = schedules::check(&schedules::Wanted::of(s))?;
        let skill = match &s.skill {
            Some(key) => self
                .skills
                .offered_by_key(key)
                .map_err(|e| format!("the skill {key} could not be looked up: {e:?}"))?,
            None => None,
        };
        let project = s
            .project_path
            .as_deref()
            .map(nightshift_domain::project::id);
        let session = self
            .chat
            .start_scheduled(&seat, project)
            .map_err(|e| match e {
                ChatError::Invalid(why) => why,
                other => format!("{other:?}"),
            })?;
        // No one is there to answer a scheduled prompt: its agent works at the schedule's access,
        // and what it asks is refused at once.
        self.chat
            .work_unattended(
                &session.id,
                nightshift_domain::scheduled::Access::of(s.access.as_deref()),
            )
            .map_err(|e| format!("{e:?}"))?;
        let finished = self.chat.watch(&session.id);
        self.chat
            .send(&session.id, &scheduled_message(s, skill.as_ref()))
            .map_err(|e| format!("{e:?}"))?;
        let (chat, id) = (Arc::clone(&self.chat), session.id.clone());
        let (asked, of) = (Arc::clone(&self.chat), session.id.clone());
        Ok(schedules::PromptSession {
            session_id: session.id,
            finished,
            stop: Arc::new(move || {
                if let Err(e) = chat.stop_session(&id) {
                    eprintln!("ns ui: stopping the scheduled chat {id} failed: {e:?}");
                }
                chat.settle(&id, None, "stopped");
            }),
            used: Box::new(move || asked.used_tokens(&of)),
        })
    }
}
