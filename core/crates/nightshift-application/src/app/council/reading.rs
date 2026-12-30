//! What a person reads of the councils: the list, and one of them whole.

use std::collections::BTreeSet;

use nightshift_domain::character::Scope;
use nightshift_domain::council as domain;
use serde_json::{json, Map, Value};

use super::record;
use super::{from_chat, Council, CouncilError, Councils};
use crate::app::contract::value;

impl Councils {
    /// Every council of a project, or of every project, newest first.
    #[must_use]
    pub fn list(&self, project_id: Option<&str>) -> Vec<Value> {
        self.follow_plans(|c| c.plan.is_some() && project_id.is_none_or(|p| c.project_id == p));
        let mut all = self.those(|c| project_id.is_none_or(|p| c.project_id == p));
        all.sort_by(|(a, _), (b, _)| b.created_at.cmp(&a.created_at));
        all.iter().map(|(c, busy)| self.summary(c, *busy)).collect()
    }

    /// The settings a council starts with where its start names none.
    #[must_use]
    pub fn default_settings() -> Value {
        domain::Settings::default().to_json()
    }

    /// The councils `wanted` picks as they stand, each with whether a round is going on.
    pub(super) fn those(&self, wanted: impl Fn(&Council) -> bool) -> Vec<(Council, bool)> {
        self.lock()
            .values()
            .filter(|l| wanted(&l.council))
            .map(|l| (l.council.clone(), l.busy))
            .collect()
    }

    /// What the council is called: what its plan is called now, a shift's title once it started;
    /// the title it had at the council's start when neither is there any more.
    pub(super) fn title(&self, c: &Council) -> String {
        self.plans
            .title(&c.project, c.plan_name())
            .unwrap_or_else(|why| {
                eprintln!(
                    "ns ui: what the plan of the planning council {} is called could not be read: {why}",
                    c.id
                );
                None
            })
            .unwrap_or_else(|| c.title.clone())
    }

    fn summary(&self, c: &Council, busy: bool) -> Value {
        json!({ "id": c.id, "projectId": c.project_id, "planKey": c.plan_key, "title": self.title(c), "createdAt": c.created_at, "busy": busy })
    }

    /// A council as the screens show it.
    ///
    /// # Errors
    /// No such council.
    pub fn detail(&self, id: &str) -> Result<Value, CouncilError> {
        self.follow_plans(|c| c.id == id);
        let (council, busy, answering) =
            self.with_council(id, |l| Ok((l.council.clone(), l.busy, l.answering.clone())))?;
        let editors: BTreeSet<String> =
            domain::editors(&council.participants(), &council.settings.editing)
                .iter()
                .map(|p| p.id.clone())
                .collect();
        let participants = council
            .members
            .iter()
            .map(|m| {
                let state = if m.p.left {
                    "left"
                } else if m.spent {
                    "stopped"
                } else if answering.contains(&m.p.id) {
                    "answering"
                } else {
                    "idle"
                };
                // Its conversation's choice is the participant's own, when it has one.
                let mut character = self.chat.session(&m.session).map_err(from_chat)?.character;
                if m.character.is_some() && character.from == Some(Scope::Session) {
                    character.from = Some(Scope::Participant);
                }
                Ok(json!({
                    "id": m.p.id, "label": m.p.label, "seat": m.seat.to_json(), "sessionId": m.session,
                    "groups": m.p.groups, "context": m.p.context.map(nightshift_domain::council::context_key),
                    "state": value("PARTICIPANT_STATES", state), "edits": editors.contains(&m.p.id),
                    "usedTokens": m.used, "character": character.to_json(),
                }))
            })
            .collect::<Result<Vec<Value>, CouncilError>>()?;
        let revision = self
            .plans
            .read(&council.project, council.plan_name())
            .ok()
            .map(|p| p.revision);
        let running: Map<String, Value> = self
            .chat
            .running()
            .into_iter()
            .map(|(h, n)| (h, json!(n)))
            .collect();
        Ok(json!({
            "council": self.summary(&council, busy),
            "settings": council.settings.to_json(),
            "participants": participants,
            "entries": council.entries.iter().map(|(e, at)| record::entry_json(e, at)).collect::<Vec<_>>(),
            "planRevision": revision,
            "capacity": {
                "cpus": std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
                "running": running,
            },
        }))
    }
}
