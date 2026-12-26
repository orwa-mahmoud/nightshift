//! How a conversation plans: the skills the person chose for it and its agent's own plan mode,
//! what the agent is told of them with the next message, and a plan mode the agent left or entered
//! by itself.

use std::path::PathBuf;

use nightshift_domain::planning::{self as domain, Chosen, Planning};
use nightshift_domain::skill::SkillRef;
use serde_json::Value;

use super::{Chat, ChatError, Event, Summary};

/// A change to how a conversation plans; a part left out stays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanningChange {
    pub plan_mode: Option<bool>,
    /// The chosen skills, all of them.
    pub skills: Option<Vec<SkillRef>>,
}

impl Chat {
    /// Whether a conversation on `host` that has the skills `had` can take `change`. A skill it has
    /// already may be gone from its source, and is kept until the person takes it off.
    ///
    /// # Errors
    /// The host's agent has no plan mode, or no source offers a skill the change adds.
    pub fn check_planning(
        &self,
        host: &str,
        change: &PlanningChange,
        had: &[SkillRef],
    ) -> Result<(), ChatError> {
        if change.plan_mode == Some(true) && !crate::host_registry::chat_plan_mode(host) {
            return Err(ChatError::Invalid(format!(
                "{} has no plan mode the app can turn on: plan with it as it is, or pick an agent that has one",
                crate::host_registry::title(host)
            )));
        }
        let added: Vec<SkillRef> = change
            .skills
            .iter()
            .flatten()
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

    /// Change how the conversation plans. A running agent enters or leaves its plan mode at once;
    /// it is told of the skills, and of what its plan mode is for here, with the next message.
    ///
    /// # Errors
    /// No such session, a change it cannot take, or a record that cannot be kept.
    pub fn plan_with(&self, id: &str, change: PlanningChange) -> Result<Summary, ChatError> {
        let current = self.session(id)?;
        self.check_planning(&current.host, &change, &current.planning.skills)?;
        let (stored, agent) = {
            let mut s = self.lock();
            let l = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            let planning = &mut l.stored.summary.planning;
            if let Some(skills) = change.skills {
                planning.skills = Vec::with_capacity(skills.len());
                for skill in skills {
                    if !planning.skills.contains(&skill) {
                        planning.skills.push(skill);
                    }
                }
            }
            let turned = change.plan_mode.filter(|on| *on != planning.plan_mode);
            if let Some(on) = turned {
                planning.plan_mode = on;
            }
            (
                l.stored.clone(),
                l.agent.clone().filter(|_| turned.is_some()),
            )
        };
        self.save(&stored)?;
        if let Some(agent) = agent {
            agent.set_plan_mode(stored.summary.planning.plan_mode);
        }
        self.show(&stored.summary);
        Ok(stored.summary)
    }

    /// Show the screens the conversation as it is now, with nothing said in it.
    fn show(&self, summary: &Summary) {
        self.publish(summary, &Event::State(summary.state), None, &super::now());
    }

    /// How the agent was last told the conversation plans.
    fn told_planning(&self, id: &str) -> Result<Planning, ChatError> {
        let last = self.with_store(|store| store.last_event_of(id, domain::EVENT_KIND))?;
        last.map_or_else(
            || Ok(Planning::default()),
            |json| {
                serde_json::from_str::<Value>(&json)
                    .map(|v| Planning::from_json(&v))
                    .map_err(|e| {
                        ChatError::Store(format!(
                            "a planning event of the conversation {id} cannot be read: {e}"
                        ))
                    })
            },
        )
    }

    /// Settle how the conversation plans from the message about to go, and record it when it
    /// changed. Answers what the agent is told before the message: what changed, or all of it when
    /// `afresh` the agent starts the conversation without its own memory of it.
    pub(super) fn tell_planning(
        &self,
        id: &str,
        afresh: bool,
    ) -> Result<Option<String>, ChatError> {
        let summary = self.session(id)?;
        let now = summary.planning;
        let was = self.told_planning(id)?;
        if was != now {
            self.record(id, &Event::Planning(now.clone()));
        } else if !afresh {
            return Ok(None);
        }
        let known = if afresh { Planning::default() } else { was };
        let chosen = self.chosen(&now.skills)?;
        Ok(domain::brief(&known, &now, &chosen, summary.purpose))
    }

    /// The skills of `refs` that can be given now, with their instructions.
    fn chosen(&self, refs: &[SkillRef]) -> Result<Vec<Chosen>, ChatError> {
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

    /// The agent of the launch `launched` said whether it is in its own plan mode. Leaving it, as
    /// with a plan the person accepted, is shown in the thread; an agent that entered it by itself
    /// is told what the mode is for here with the next message.
    pub(super) fn follow_plan_mode(&self, id: &str, launched: u64, on: bool) {
        let stored = {
            let mut s = self.lock();
            let Some(l) = s.get_mut(id) else { return };
            if l.thread.launch != launched || l.stored.summary.planning.plan_mode == on {
                return;
            }
            l.stored.summary.planning.plan_mode = on;
            l.stored.clone()
        };
        let kept = self.save(&stored).and_then(|()| self.told_planning(id));
        match kept {
            // Skills chosen meanwhile stay untold here: the next message tells them.
            Ok(told) if told.plan_mode && !on => self.record(
                id,
                &Event::Planning(Planning {
                    plan_mode: false,
                    ..told
                }),
            ),
            Ok(_) => {}
            Err(e) => {
                eprintln!("ns ui: the plan mode of the conversation {id} was not kept: {e:?}");
            }
        }
        self.show(&stored.summary);
    }
}
