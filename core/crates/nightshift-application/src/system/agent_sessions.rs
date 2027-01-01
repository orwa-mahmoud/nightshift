//! The sessions that the agents of the computer keep on its disk.

use nightshift_domain::ports::agent_sessions::AgentSessions;

use super::ports;

/// Each agent's own, in the order they are shown.
#[must_use]
pub fn all() -> &'static [Box<dyn AgentSessions>] {
    &ports().agent_sessions
}
