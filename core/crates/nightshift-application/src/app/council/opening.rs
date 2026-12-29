//! Starting a council: its participants, their labels, and a conversation for each.

use std::collections::BTreeSet;
use std::path::PathBuf;

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::council::{Context, Participant, Settings};
use nightshift_domain::punch::shift_name_or;
use serde_json::Value;

use super::{Council, CouncilError, Councils, Live, Member};

/// What a participant nobody named is called, with its number.
pub(super) const UNNAMED: &str = "Participant";

/// `base` with the first number from `from` on that makes a name still free.
pub(super) fn numbered(base: &str, from: usize, free: impl Fn(&str) -> bool) -> String {
    let mut n = from;
    loop {
        let label = format!("{base} {n}");
        if free(&label) {
            return label;
        }
        n += 1;
    }
}

/// Checks that `label` is not empty and that no member but `participant` is called it.
pub(super) fn label_free(
    members: &[Member],
    participant: &str,
    label: &str,
) -> Result<(), CouncilError> {
    let taken = members
        .iter()
        .any(|m| m.p.id != participant && m.p.label.eq_ignore_ascii_case(label.trim()));
    if label.trim().is_empty() {
        return Err(CouncilError::Invalid("a participant needs a name".into()));
    }
    if taken {
        return Err(CouncilError::Invalid(format!(
            "another participant is called {label}: choose another name"
        )));
    }
    Ok(())
}

/// One participant a council's start or a join names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joining {
    pub seat: Seat,
    pub label: Option<String>,
    pub groups: Vec<String>,
    pub context: Option<Context>,
    /// The character it alone acts as; `None` follows the project's or the person's choice.
    pub character: Option<String>,
}

/// Says which participant of a council's start a refusal is about, by its place from 1.
fn of_seat(e: CouncilError, at: usize) -> CouncilError {
    match e {
        CouncilError::Invalid(why) => CouncilError::Invalid(format!("participant {at}: {why}")),
        other => other,
    }
}

impl Councils {
    /// Start a council on one of `project_id`'s waiting plans with `joining`, its settings
    /// `settings` laid over the defaults. Answers its id.
    ///
    /// # Errors
    /// No such project or plan, a participant whose seat cannot hold a conversation, or settings
    /// that are not ones.
    pub fn start(
        &self,
        project_id: &str,
        plan_key: &str,
        joining: &[Joining],
        settings: Option<&Value>,
    ) -> Result<String, CouncilError> {
        let project = crate::app::projects::by_id(project_id)
            .map_err(|e| CouncilError::Store(format!("{e:?}")))?
            .ok_or_else(|| CouncilError::Unknown(project_id.to_owned()))?;
        let project_path = PathBuf::from(&project.path);
        let plan = self
            .plans
            .read(&project_path, plan_key)
            .map_err(|_| CouncilError::Unknown(plan_key.to_owned()))?;
        let identity = self
            .plans
            .identity(&project_path, plan_key)
            .map_err(CouncilError::Store)?;
        let defaults = Settings::default();
        let settings = match settings {
            Some(change) => defaults.with(change).map_err(CouncilError::Invalid)?,
            None => defaults.clone(),
        };
        let title = shift_name_or(&plan.text, plan_key);
        let mut members = Vec::new();
        let seated = joining
            .iter()
            .enumerate()
            .try_for_each(|(at, j)| -> Result<(), CouncilError> {
                let m = self
                    .member(&project.id, &title, j, &members)
                    .map_err(|e| of_seat(e, at + 1))?;
                members.push(m);
                Ok(())
            })
            .and_then(|()| {
                let everyone: Vec<Participant> = members.iter().map(|m| m.p.clone()).collect();
                settings
                    .naming(&everyone, &defaults)
                    .map_err(CouncilError::Invalid)
            });
        let settings = match seated {
            Ok(settings) => settings,
            Err(e) => {
                self.unseat(&members);
                return Err(e);
            }
        };
        let id = crate::record::ids::random_id();
        let council = Council {
            id: id.clone(),
            project_id: project.id,
            project: project_path,
            plan_key: plan_key.to_owned(),
            plan: identity,
            title,
            created_at: crate::system::clock::utc_millis(),
            settings,
            members,
            entries: Vec::new(),
            questions: 0,
        };
        self.lock().insert(
            id.clone(),
            Live {
                council,
                busy: false,
                stopping: false,
                answering: BTreeSet::new(),
                to_verify: Vec::new(),
            },
        );
        self.keep(&id);
        Ok(id)
    }

    /// Take back the conversations of participants whose council did not start.
    fn unseat(&self, members: &[Member]) {
        for m in members {
            if let Err(e) = self.chat.delete(&m.session) {
                eprintln!(
                    "ns ui: the conversation {} of a council that did not start stayed: {e:?}",
                    m.session
                );
            }
        }
    }
}
