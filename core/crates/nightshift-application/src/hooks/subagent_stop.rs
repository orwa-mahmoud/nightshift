//! The subagent-stop hook. A subagent of the coordinator's own session that the coordinator
//! declared as an item's agent ends that agent when it stops: what it spent is read from its own
//! transcript, and one whose turn ended on an API error leaves its item, as an agent's own worker
//! would. A subagent no agent names only leaves no call under way.

use std::path::Path;

use nightshift_infra::open_calls::Over;
use nightshift_infra::subagent_work;

use super::Hook;

pub fn run(hook: &Hook) -> u8 {
    let agent = hook.input.agent_id.as_str();
    if agent.is_empty() {
        return 0;
    }
    let Some(workspace) = hook.workspace() else {
        return 0;
    };
    if !super::live_or_planning(&workspace) {
        return 0;
    }
    let Some(site) = hook.site(&workspace) else {
        return 0;
    };
    super::cut_calls(hook, &site, Over::Agent(agent));
    let Some(agent) = subagent_work::agent_of(&site, agent) else {
        return 0;
    };
    let named = Some(Path::new(&hook.input.agent_transcript)).filter(|t| !t.as_os_str().is_empty());
    subagent_work::stopped(&site, &agent, named);
    0
}
