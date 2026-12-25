//! What a schedule asks for, the seat it names and the checks it passes before it is saved.

use std::path::{Path, PathBuf};

use super::request::Place;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::scheduled::{Schedule, KIND_CLEAN};
use serde_json::Value;

use super::{ScheduleError, NEEDS_CHAT, NEEDS_WORKER};
use crate::app::plan_agents;

/// What a schedule asks of its agent: the launch it makes, and the agent, model and effort it names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    pub id: String,
    /// The plan whose shift it starts; `None` for a prompt's conversation.
    pub plan: Option<String>,
    /// The project it runs in.
    pub project: Option<PathBuf>,
    pub host: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
}

impl Wanted {
    /// What the saved schedule `s` asks.
    #[must_use]
    pub fn of(s: &Schedule) -> Self {
        Self {
            id: s.id.clone(),
            plan: s.plan.clone().filter(|_| s.starts_plan()),
            project: Place::of(s).project,
            host: s.host.clone(),
            model: s.model.clone(),
            effort: s.effort.clone(),
        }
    }

    /// What a schedule in `project` would ask once `fields` are laid over `base`.
    fn with_fields(
        project: Option<&Path>,
        base: Option<&Schedule>,
        fields: Option<&Value>,
    ) -> Self {
        let mut wanted = Self {
            project: project.map(Path::to_path_buf),
            ..base.map_or_default(Self::of)
        };
        let named = |key: &str| {
            fields
                .and_then(|f| f.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        for (key, slot) in [
            ("host", &mut wanted.host),
            ("model", &mut wanted.model),
            ("effort", &mut wanted.effort),
        ] {
            if let Some(v) = named(key) {
                *slot = Some(v).filter(|v| !v.is_empty());
            }
        }
        if let Some(plan) = named("plan") {
            wanted.plan = Some(plan).filter(|p| !p.is_empty());
        } else if named("prompt").is_some_and(|p| !p.is_empty()) {
            wanted.plan = None;
        }
        wanted
    }

    /// The seat the plan's own Coordinator comes to, as Start would find it; `None` for a prompt,
    /// and for a plan that leaves its Coordinator open.
    fn coordinator(&self) -> Result<Option<Seat>, String> {
        let (Some(project), Some(plan)) = (&self.project, &self.plan) else {
            return Ok(None);
        };
        let Some(own) = plan_agents::coordinator(project, plan)? else {
            return Ok(None);
        };
        Ok(Seat::parse(&own.host).map(|seat| Seat {
            model: own.model,
            effort: own.effort,
            ..seat
        }))
    }
}

/// The seat a schedule runs on. Its agent is `host` or `host/connection`; a schedule that names
/// none runs on its plan's own Coordinator, else on the configured schedule default, else on the
/// first installed agent that offers what the launch needs. A model or an effort the schedule names is kept as written, whichever
/// way the agent was found.
///
/// # Errors
/// An agent that is not one, or no agent to run on, and what to do.
pub fn seat_of(wanted: &Wanted) -> Result<Seat, String> {
    let named = |v: &Option<String>| v.clone().filter(|v| !v.is_empty());
    let mut seat = match named(&wanted.host) {
        Some(host) => Seat::parse(&host)
            .filter(|seat| seat.model.is_none() && seat.effort.is_none())
            .ok_or_else(|| {
                format!("`{host}` is not an agent: name it as `host` or `host/connection`")
            })?,
        None if wanted.plan.is_some() => match wanted.coordinator()? {
            Some(seat) => seat,
            None => crate::app::agents::schedule_default(
                |host| crate::host_registry::worker_unavailable(host).is_none(),
                NEEDS_WORKER,
            )?,
        },
        None => crate::app::agents::schedule_default(
            |host| crate::host_registry::chat_unavailable(host).is_none(),
            NEEDS_CHAT,
        )?,
    };
    if let Some(model) = named(&wanted.model) {
        seat.model = Some(model);
    }
    if let Some(effort) = named(&wanted.effort) {
        seat.effort = Some(effort);
    }
    Ok(seat)
}

/// Whether the schedule's agent can do what the schedule asks of it, with the model and effort
/// it names: said before the schedule is saved and again before it runs.
///
/// # Errors
/// What the agent cannot do or apply, and what to do instead.
pub fn check(wanted: &Wanted) -> Result<Seat, String> {
    let seat = seat_of(wanted)?;
    if wanted.plan.is_some() {
        if let Some(why) = crate::host_registry::worker_unavailable(&seat.host) {
            return Err(why);
        }
        nightshift_domain::worker_choice::launch_choice(
            &nightshift_infra::hosts::spelling(&seat.host),
            seat.model.as_deref().unwrap_or_default(),
            seat.effort.as_deref().unwrap_or_default(),
            &[],
        )?;
        if seat.connection.is_some() {
            crate::app::agents::environment_for(&seat.host, seat.connection.as_deref())?;
        }
    } else {
        crate::app::chat::Chat::check_seat(&seat)?;
    }
    Ok(seat)
}

/// Whether the schedule that `fields` make over `base` is a cleanup, which starts no agent.
fn cleans(base: Option<&Schedule>, fields: Option<&Value>) -> bool {
    let given = |key: &str| fields.is_some_and(|f| f.get(key).is_some());
    if given("clean") {
        return true;
    }
    !given("prompt") && !given("plan") && base.is_some_and(|s| s.kind == KIND_CLEAN)
}

/// [`check`] for the schedule in `project` that `fields` make over `base`, about to be saved. A
/// schedule that names no agent on a computer with none to default to is saved as it is: there is
/// nothing yet to check it against, and its start says so.
pub(super) fn check_before_saving(
    project: Option<&Path>,
    base: Option<&Schedule>,
    fields: Option<&Value>,
) -> Result<(), ScheduleError> {
    if cleans(base, fields) {
        return Ok(());
    }
    let wanted = &Wanted::with_fields(project, base, fields);
    let unnamed = wanted.host.as_deref().is_none_or(str::is_empty);
    if unnamed && seat_of(wanted).is_err() {
        return Ok(());
    }
    check(wanted).map(drop).map_err(ScheduleError::Invalid)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::check_before_saving;

    #[test]
    fn a_cleanup_is_saved_whatever_agent_the_fields_name() {
        let saved = |fields| check_before_saving(None, None, Some(&fields));
        let agent = "no-such-agent";
        assert!(saved(json!({ "prompt": "Check.", "host": agent })).is_err());
        assert_eq!(saved(json!({ "clean": "preview", "host": agent })), Ok(()));
    }
}
