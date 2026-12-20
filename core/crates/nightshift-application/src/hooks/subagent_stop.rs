//! The subagent-stop hook. A subagent of the coordinator's own session that the coordinator
//! declared as an item's agent ends that agent when it stops: its end is recorded at the moment
//! it stopped, and a subagent whose last API error names a usage limit leaves its item out of
//! usage, as an agent's own worker would. A subagent no agent names is no one's business here.

use std::path::Path;

use nightshift_domain::leaving::Why;
use nightshift_infra::{agents, limits, shift_end, worker};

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
    let parent = site.selected_shift().unwrap_or_default();
    let Some(agent) = agents::by_subagent(&site, &parent, agent) else {
        return 0;
    };
    let run = site.for_shift(&agent);
    let transcript = Some(hook.input.agent_transcript.as_str())
        .filter(|t| !t.is_empty())
        .map(|t| Path::new(t).to_path_buf())
        .or_else(|| agents::subagent_transcript(&site, &agent));
    // Only the API's own error is read for a limit: the subagent's last reply may well talk
    // about limits of the code it worked on.
    let left = transcript
        .as_deref()
        .and_then(limits::claude_last_api_error)
        .map(|words| agents::leaving(1, &words))
        .filter(|(why, _)| matches!(why, Why::OutOfUsage | Why::SignedOut));
    let spent = left.is_some();
    if let Some((why, said)) = left {
        agents::left(&run, why, said);
    }
    if let Some(result) = run.path("worker-result") {
        if let Err(e) = worker::record_end(&result, i32::from(spent)) {
            eprintln!(
                "nightshift: the end of subagent {agent} was not recorded in {}: {e}",
                result.display()
            );
        }
    }
    let summary = if spent {
        "its subagent stopped"
    } else {
        "its subagent finished"
    };
    if !shift_end::end(&run, summary) {
        eprintln!(
            "nightshift: the agent worked by subagent {agent} was not clocked out when it stopped"
        );
    }
    0
}
