//! Scheduled prompts run as chat sessions, so their transcripts and questions show like any other.

use std::sync::Arc;

use nightshift_domain::chat::Purpose;

use super::super::schedules;
use super::{Chat, ChatError};

/// What a scheduled prompt asks: the prompt, the skill to follow, and the context the person gave.
#[must_use]
pub fn scheduled_message(s: &nightshift_domain::scheduled::Schedule) -> String {
    [
        s.prompt.clone().unwrap_or_default(),
        s.skill
            .as_ref()
            .map_or_else(String::new, |k| format!("Follow the {k} skill.")),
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
pub struct ChatPrompts(pub Arc<Chat>);

impl schedules::Launcher for ChatPrompts {
    fn start_prompt(
        &self,
        s: &nightshift_domain::scheduled::Schedule,
    ) -> Result<schedules::PromptRun, String> {
        let seat = schedules::check(&schedules::Wanted::of(s))?;
        let project = s
            .project_path
            .as_deref()
            .map(nightshift_domain::project::id);
        let purpose = if project.is_some() {
            Purpose::Run
        } else {
            Purpose::Assistant
        };
        let session = self.0.start(&seat, purpose, project).map_err(|e| match e {
            ChatError::Invalid(why) => why,
            other => format!("{other:?}"),
        })?;
        // No one is there to answer a scheduled prompt: its agent works at the schedule's access,
        // and what it asks is refused at once.
        self.0
            .work_unattended(
                &session.id,
                nightshift_domain::scheduled::Access::of(s.access.as_deref()),
            )
            .map_err(|e| format!("{e:?}"))?;
        let finished = self.0.watch(&session.id);
        self.0
            .send(&session.id, &scheduled_message(s))
            .map_err(|e| format!("{e:?}"))?;
        let (chat, id) = (Arc::clone(&self.0), session.id.clone());
        Ok(schedules::PromptRun {
            session_id: session.id,
            finished,
            stop: Arc::new(move || {
                if let Err(e) = chat.stop_session(&id) {
                    eprintln!("ns ui: stopping the scheduled chat {id} failed: {e:?}");
                }
                chat.settle(&id, "stopped");
            }),
        })
    }
}
