//! A council stays with its plan: the plan's identity tells which folder it is in now, whoever
//! renamed it and whether or not the app was open.

use std::path::Path;

use super::{Council, Councils};

impl Council {
    /// What the plan is read by: its identity, which no other plan ever has, else its folder.
    pub(super) fn plan_name(&self) -> &str {
        self.plan.as_deref().unwrap_or(&self.plan_key)
    }
}

impl Councils {
    /// Move each of these councils to the folder its plan is in now, and give one kept without its
    /// plan's identity the one the plan has. A council whose plan no longer waits keeps the name
    /// the plan had last.
    pub(super) fn follow_plans(&self, these: impl Fn(&Council) -> bool) {
        let kept: Vec<_> = self
            .lock()
            .values()
            .map(|l| &l.council)
            .filter(|c| these(c))
            .map(|c| {
                (
                    c.id.clone(),
                    c.project.clone(),
                    (c.plan_key.clone(), c.plan.clone()),
                )
            })
            .collect();
        for (id, project, was) in kept {
            match self.plan_now(&project, was.clone()) {
                Ok(now) if now != was => {
                    if let Some(l) = self.lock().get_mut(&id) {
                        (l.council.plan_key, l.council.plan) = now;
                    }
                    self.keep(&id);
                }
                Ok(_) => {}
                Err(why) => eprintln!(
                    "ns ui: the planning council {id} could not look for its plan {}: {why}",
                    was.0
                ),
            }
        }
    }

    /// The folder's name and the identity of a council's plan as they are now.
    fn plan_now(
        &self,
        project: &Path,
        (key, plan): (String, Option<String>),
    ) -> Result<(String, Option<String>), String> {
        let plan = match plan {
            Some(plan) => Some(plan),
            None => self.plans.identity(project, &key)?,
        };
        let now = match &plan {
            Some(plan) => self.plans.key_of(project, plan)?,
            None => None,
        };
        Ok((now.unwrap_or(key), plan))
    }

    /// The newest council working on the project's plan with the identity `plan`.
    #[must_use]
    pub fn on_plan(&self, project_id: &str, plan: &str) -> Option<String> {
        self.lock()
            .values()
            .map(|l| &l.council)
            .filter(|c| c.project_id == project_id && c.plan_name() == plan)
            .max_by(|a, b| a.created_at.cmp(&b.created_at))
            .map(|c| c.id.clone())
    }
}
