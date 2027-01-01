//! Which sessions of an agent a process works now.

use std::collections::HashSet;
use std::path::PathBuf;

use nightshift_domain::ports::agent_sessions::{AgentSessions, Places, Session};

use crate::host::seen_processes::Seen;
use crate::system::process::{self, Alive};

/// Which of some sessions are at work, as far as the agent and the system tell.
pub struct AtWork {
    yes: HashSet<String>,
    /// Those of a process that may still be there.
    maybe: HashSet<String>,
    /// Whether the others are known to be at rest.
    tells: bool,
    /// Whether any program of the agent may run; looked at only when nothing else tells.
    agent_runs: bool,
}

/// Whether a program of `agent` runs, or cannot be told not to.
fn may_any_run(agent: &str) -> bool {
    Seen::now(&[]).is_none_or(|seen| seen.own().agents.iter().any(|one| one.host == agent))
}

impl AtWork {
    /// Of `sessions`, which `agent` keeps in `places`.
    pub fn of(agent: &dyn AgentSessions, places: &Places, sessions: &[Session]) -> Self {
        let noted = agent.workers(places);
        let mut tells = noted.is_some();
        let (mut yes, mut maybe) = (HashSet::new(), HashSet::new());
        for one in noted.into_iter().flatten() {
            match process::recorded(&one.pid, &one.start) {
                Alive::Yes => yes.insert(one.session),
                Alive::Unknown => maybe.insert(one.session),
                Alive::No | Alive::Invalid => false,
            };
        }
        let (ids, records): (Vec<&String>, Vec<PathBuf>) = sessions
            .iter()
            .filter_map(|session| Some((&session.id, session.record.clone()?)))
            .unzip();
        if records.is_empty() {
            tells = true;
        } else if let Ok(held) = process::inside_each(&records) {
            tells = true;
            let open = ids.into_iter().zip(held).filter(|(_, by)| !by.is_empty());
            yes.extend(open.map(|(id, _)| id.clone()));
        }
        Self {
            yes,
            maybe,
            tells,
            agent_runs: !tells && may_any_run(agent.agent()),
        }
    }

    /// Whether the session `id` is at work; `None` where that cannot be told.
    pub fn runs(&self, id: &str) -> Option<bool> {
        let is_known = self.yes.contains(id) || self.tells && !self.maybe.contains(id);
        is_known.then(|| self.yes.contains(id))
    }

    /// Whether the session `id` may be at work although that cannot be told.
    pub fn may_run(&self, id: &str) -> bool {
        self.runs(id).is_none() && (self.agent_runs || self.maybe.contains(id))
    }
}
