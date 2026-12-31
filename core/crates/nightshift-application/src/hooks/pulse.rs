//! The post-tool pulse: the liveness pulse, the usage reading, the item marks, and any notice due
//! to the model. Silent when there is nothing to say. For an event the host ignores the output of
//! (its descriptor's silent events), the pulse finishes detached and the hook returns at once.

use std::path::Path;

use crate::checkout::session_worktrees;
use crate::checkout::worktree_cleanup;
use crate::crew::agent_edits;
use crate::crew::subagent_work;
use crate::host::allowance;
use crate::host::hardhat::Guard;
use crate::host::hook_io;
use crate::host::hosts;
use crate::host::open_calls;
use crate::host::pulse;
use crate::host::usage;
use crate::planning::plan_room;
use crate::project::site::Site;
use crate::project::state_dir;
use crate::receipt::computer_use;
use crate::shift::gate_usage;
use crate::shift::list_history;
use crate::system::process;
use nightshift_domain::agent_line;

use super::Hook;

/// Whether this pulse was started detached, with its payload in a file.
pub(super) fn detached() -> bool {
    crate::system::env::var("NS_PULSE_DETACHED").as_deref() == Ok("1")
}

/// Hand an event the host does not wait on to a detached pulse; `true` once it is handed over.
fn hand_off(hook: &Hook) -> bool {
    let silent = hosts::field(hook.host, "SILENT_EVENTS").unwrap_or_default();
    if detached() || silent.is_empty() {
        return false;
    }
    let event = serde_json::from_str::<serde_json::Value>(&hook.input.raw)
        .ok()
        .map_or_default(|d| hook_io::field(&d, ".hook_event_name"));
    if event.is_empty() || !silent.split_whitespace().any(|e| e == event) {
        return false;
    }
    let held = crate::system::env::temp_dir().join(format!(
        "ns-pulse.{}.{}",
        crate::system::env::process_id(),
        crate::record::ids::random_hex(6)
    ));
    if crate::system::fs::write(&held, &hook.input.raw).is_err() {
        return false;
    }
    let Ok(exe) = crate::system::env::current_exe() else {
        return false;
    };
    let payload = held.display().to_string();
    let argv = [
        exe.display().to_string(),
        "hook".to_owned(),
        hook.host.to_owned(),
        "pulse".to_owned(),
    ];
    let here = crate::system::env::current_dir().unwrap_or_else(|_| crate::system::env::temp_dir());
    let env = [
        ("NS_PULSE_DETACHED", "1"),
        ("NS_PULSE_PAYLOAD", payload.as_str()),
    ];
    if process::detach(&here, None, &argv, &env).is_ok() {
        return true;
    }
    if let Err(e) = crate::system::fs::remove_file(&held) {
        eprintln!("nightshift: {} was not removed: {e}", held.display());
    }
    false
}

/// The payload a detached pulse was handed, removed once read.
pub fn detached_payload() -> Option<String> {
    if !detached() {
        return None;
    }
    let file = crate::system::env::var("NS_PULSE_PAYLOAD")
        .ok()
        .filter(|f| !f.is_empty())?;
    let text = crate::system::fs::read_to_string(&file).ok()?;
    if let Err(e) = crate::system::fs::remove_file(&file) {
        eprintln!("nightshift: {file} was not removed: {e}");
    }
    Some(text)
}

fn report(result: std::io::Result<()>, what: &str) {
    if let Err(e) = result {
        eprintln!("nightshift: the pulse's {what} was not recorded: {e}");
    }
}

pub fn run(hook: &Hook) -> u8 {
    if hand_off(hook) {
        return 0;
    }
    show_fresh_offer(hook);
    let session = hook.input.session_id.as_str();
    let Some(site) = hook.at_work() else {
        return 0;
    };
    bind_plan_room(hook, &site);
    // A host plugin loaded inside another host's conversation would only stamp a stale reading
    // onto records the other host's own copy keeps.
    if hook.adapter.stands_down(&site, &hook.input.transcript) {
        return 0;
    }
    super::note_copy(hook, &site);
    let began = ended_call(hook, &site);
    match subagent(hook, &site) {
        Caller::Session => tick(hook, &site, session, began),
        Caller::Agent(its) => tick(&its.0, &its.1, session, began),
        Caller::Ended => {}
    }
    0
}

/// Shows the owner the fresh-session offer when `start-shift` just stopped for it, and tells the
/// model they have it. Runs even when no shift is armed: the plan has not moved yet.
fn show_fresh_offer(hook: &Hook) {
    let (command, output, exit) = crate::verbs::fresh_offer::call_said(hook.host, &hook.input.raw);
    // Every tool call of every conversation passes here, so nothing is looked up for the others.
    if !crate::verbs::fresh_offer::may_have_stopped(hook.host, &command) {
        return;
    }
    let Some(workspace) = hook.workspace() else {
        return;
    };
    let Some(site) = hook.site(&workspace) else {
        return;
    };
    let session = crate::verbs::fresh_offer::hook_conversation(hook.host, &hook.input.session_id);
    let Some((owner, model)) =
        crate::verbs::fresh_offer::after_stop(hook.host, &site, &session, &command, &output, &exit)
    else {
        return;
    };
    Hook::say(&hook_io::owner_and_model(
        hook.host,
        "PostToolUse",
        &owner,
        &model,
    ));
}

/// Takes the tool call that ended off the record; when it began, where it was on it. An event of no tool call,
/// such as a thought, ends none.
fn ended_call(hook: &Hook, site: &Site) -> Option<i64> {
    if hook.input.tool.is_empty() {
        return None;
    }
    let (id, who) = super::call(hook);
    open_calls::end(site, id, who).unwrap_or_else(|e| {
        eprintln!("nightshift: the end of this call was not recorded: {e}");
        None
    })
}

/// Binds the plan room that waits to the conversation whose own command just entered it: the command's
/// answer names this opening, or, where the answer was cut or the host hands over none, the command
/// runs the verb. When another conversation took that room first, this one gets a room of its own. A room opened by the conversation that works the shift is taken back.
fn bind_plan_room(hook: &Hook, site: &Site) {
    let input = &hook.input;
    if !input.agent_id.is_empty()
        || !super::hardhat::shell_tool(hook.host, &input.tool)
        || !plan_room::is_open(site)
    {
        return;
    }
    let enters = super::hardhat::enters_plan_room(hook.host, site, &input.tool, &input.command);
    let Some(opening) = plan_room::opening(site) else {
        if enters
            && plan_room::names_an_opening(site, &input.raw)
            && !super::hardhat::works_shift(site, &input.session_id)
        {
            report(
                plan_room::open_beside(site, &input.session_id, hook.host),
                "plan room",
            );
        }
        return;
    };
    if !input.raw.contains(&opening) && !enters {
        return;
    }
    if super::hardhat::works_shift(site, &input.session_id) {
        if input.raw.contains(&format!("plan room {opening}")) {
            report(
                plan_room::withdraw(site, &input.session_id),
                "plan room to take back",
            );
        }
    } else if !plan_room::bind(site, &input.session_id, hook.host) {
        eprintln!("nightshift: the plan room was not bound to this conversation");
    }
}

/// Whose tool call the hook fired for.
enum Caller {
    Session,
    /// A subagent that works an item: the hook as one of its own conversation, and its agent's run.
    Agent(Box<(Hook, Site)>),
    /// A subagent whose agent was stopped; what it still does is counted when it ends.
    Ended,
}

/// A host fires the session's own hooks for its subagents' tool calls. One the coordinator
/// declared as an item's agent is told apart here, so its work and its notices are the agent's.
fn subagent(hook: &Hook, site: &Site) -> Caller {
    let id = hook.input.agent_id.as_str();
    if id.is_empty() {
        return Caller::Session;
    }
    let Some(agent) = subagent_work::agent_of(site, id) else {
        return Caller::Session;
    };
    let transcript = usage::subagent_file(Path::new(&hook.input.transcript), id);
    if !subagent_work::take_up_again(site, &agent, &transcript) {
        return Caller::Ended;
    }
    let run = site.for_shift(&agent);
    report(
        subagent_work::bind(&run, id, hook.host, &transcript),
        "subagent's conversation",
    );
    let mut input = hook.input.clone();
    input.session_id = nightshift_domain::subagent::session(id);
    input.transcript = transcript.display().to_string();
    let own = Hook {
        host: hook.host,
        adapter: hook.adapter,
        input,
        plugin_root: hook.plugin_root.clone(),
    };
    Caller::Agent(Box::new((own, run)))
}

/// The pulse of the conversation `hook` names, for its run `site`. `draws` is the session whose
/// allowance the work draws on, and `began` when the call that ended began, where it was on record.
fn tick(hook: &Hook, site: &Site, draws: &str, began: Option<i64>) {
    let session = hook.input.session_id.as_str();
    report(
        pulse::emit(site, session, began.is_some()),
        "liveness pulse",
    );
    // The command that closed the item in hand is charged to it, so it is recorded before the marks
    // go on to the next. Any other is recorded after them, for the item they start or take up.
    let is_item_closed =
        usage::active(site).is_some_and(|label| !gate_usage::item_is_open(site, &label));
    if is_item_closed {
        record_command(hook, site, session);
    }
    record_usage(hook, site, draws);
    if !is_item_closed {
        record_command(hook, site, session);
    }
    let repeated = observe(hook, site, session);
    if site.is_live() && pulse::owner_ok(site, session) {
        agent_edits::note(site, hook.host, &hook.input);
        note_list(hook, site, began);
        if let Err(why) = session_worktrees::note(site, hook.host, &hook.input) {
            eprintln!("nightshift: the worktree of this call was not recorded: {why}");
        }
        worktree_cleanup::start(site, false);
        computer_use::start(site);
    }
    // An event whose reply the host drops leaves it to the next one that can tell the outcome.
    let [rearmed, moved] = if detached() {
        [String::new(), String::new()]
    } else {
        [
            super::rearm::after_block(hook, site, session),
            super::rearm::out_of_sandbox(hook, site, session),
        ]
    };
    let notices = [
        due(hook, site, session),
        rearmed,
        moved,
        started_agent(hook, site),
        repeated.clone(),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join("\n");
    let reply = hook_io::context(
        hook.host,
        failed_event(hook).as_deref().unwrap_or("PostToolUse"),
        &notices,
    );
    // The warning counts as said only when the host takes a reply to this event; otherwise it
    // stays owed and goes out with the next one that does.
    if !repeated.is_empty() && !reply.is_empty() {
        crate::host::loop_guard::said(session);
    }
    Hook::say(&reply);
}

/// Records what changed in the shift's punch list by the end of this call, which began at `began`.
fn note_list(hook: &Hook, site: &Site, began: Option<i64>) {
    let (list, who) = match site.parent_shift() {
        Some(parent) => (
            site.for_shift(&parent),
            agent_line::words(&site.selected_shift().unwrap_or_default()),
        ),
        None => (site.clone(), agent_line::COORDINATOR.to_owned()),
    };
    let guard = Guard::new(&list, &hook.input.cwd, hook.host);
    if let Err(why) = list_history::note_call(&list, &guard, &hook.input, began, &who) {
        eprintln!("nightshift: the change of the punch list was not recorded: {why}");
    }
}

/// What the shift has to tell the conversation that made this call. It waits for the next call where the
/// reply would not reach it: an event that ended no tool call, or a call of a subagent no agent names,
/// which hears the stop-work order alone.
fn due(hook: &Hook, site: &Site, session: &str) -> String {
    if detached() || hook.input.tool.is_empty() {
        return String::new();
    }
    let id = hook.input.agent_id.as_str();
    if id.is_empty() || nightshift_domain::subagent::session(id) == session {
        pulse::notices_for(site, session, hook.host)
    } else {
        pulse::stop_notice(site, session, hook.host)
    }
}

/// What the coordinator is told when it started an agent from its own conversation that no record of
/// the shift names: until one does, nobody can see which item it works on.
fn started_agent(hook: &Hook, site: &Site) -> String {
    let input = &hook.input;
    if !input.agent_id.is_empty() || !site.is_live() || !pulse::owner_ok(site, &input.session_id) {
        return String::new();
    }
    let payload = serde_json::from_str(&input.raw).unwrap_or_default();
    let said = |key| hook_io::field(&payload, &hosts::field(hook.host, key).unwrap_or_default());
    let id = said("IN_STARTED");
    if id.is_empty()
        || said("IN_GOES_ON").is_empty()
        || subagent_work::agent_of(site, &id).is_some()
    {
        return String::new();
    }
    format!(
        "agent {id} works in this conversation, and the shift does not know on which item. If it works one, run `ns start-agent --item <id> --host {} --subagent {id}` now: the item then shows who works on it, and its time and tokens. Give each agent one item.",
        hook.host
    )
}

/// Takes the usage reading, when one is wanted, and the item marks, each from the transcript
/// when the host keeps its usage there, otherwise from the hook's own payload.
fn record_usage(hook: &Hook, site: &Site, draws: &str) {
    let session = hook.input.session_id.as_str();
    let from_transcript = hosts::field(hook.host, "USAGE_SOURCE").as_deref() == Some("transcript");
    let source = if from_transcript {
        hook.input.transcript.as_str()
    } else {
        hook.input.raw.as_str()
    };
    if !source.is_empty() && pulse::usage_wanted(site, session) {
        report(
            hook.adapter.read_usage(site, session, source),
            "usage reading",
        );
        report(
            allowance::observe(
                site,
                hook.adapter,
                draws,
                Path::new(&hook.input.transcript),
                true,
            ),
            "allowance reading",
        );
        // A headless worker prints more of it than its transcript holds.
        let log = site
            .path("worker-output")
            .filter(|log| super::revival() && state_dir::is_plain_file(log));
        if let Some(log) = log {
            report(
                allowance::observe_output(site, hook.adapter, session, &log),
                "printed allowance reading",
            );
        }
    }
    let transcript = (from_transcript && !hook.input.transcript.is_empty())
        .then(|| Path::new(&hook.input.transcript));
    report(pulse::marks(site, session, transcript), "item marks");
}

/// Records the command the shift's own conversation ran, for the item in hand.
fn record_command(hook: &Hook, site: &Site, session: &str) {
    if pulse::owner_ok(site, session) {
        crate::host::observed::record(site, hook.host, session, &hook.input.raw);
    }
}

/// Remembers the shift's own conversation and its launch record; answers the warning
/// about a repeated call, when there is one.
fn observe(hook: &Hook, site: &Site, session: &str) -> String {
    let mut repeated = String::new();
    if pulse::owner_ok(site, session) {
        crate::host::observed::remember_transcript(session, &hook.input.transcript);
        repeated = crate::host::loop_guard::observe(site, hook.host, session, &hook.input.raw);
    }
    if pulse::owner_ok(site, session) {
        report(hook.adapter.after_pulse(site), "launch record");
    }
    repeated
}

/// The event a host that sends a failed call as an event of its own named this one, when it
/// is one of those: the reply goes out under that name.
fn failed_event(hook: &Hook) -> Option<String> {
    let event = serde_json::from_str::<serde_json::Value>(&hook.input.raw)
        .ok()
        .map_or_default(|d| {
            hook_io::field(&d, &hosts::field(hook.host, "IN_EVENT").unwrap_or_default())
        });
    hosts::field(hook.host, "FAILED_EVENTS")
        .unwrap_or_default()
        .split_whitespace()
        .any(|e| e == event)
        .then_some(event)
}
