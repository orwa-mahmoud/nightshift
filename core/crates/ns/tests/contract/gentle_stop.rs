//! A stop lets every running command finish, starts nothing new, and says who still works until the
//! last one has left; `--now` cuts off what runs.

use crate::app_start::until;
use crate::start_again::{Open, Project, SESSION};
use nightshift_application::crew::agents;
use nightshift_application::host::open_calls::{self, Caller};
use nightshift_application::shift::leaving;
use nightshift_application::system::process::{pid_alive, Alive};

const STARTED: [&str; 6] = [
    "start-shift",
    "--plan",
    "night-work",
    "--host",
    "claude",
    "--background",
];
/// The stand-in agent's one long command, as the shift says it.
const COMMAND: &str = "until [ -f";

/// A shift whose Coordinator and whose Builder of the first item work in the background, each in a
/// long command.
fn at_work(name: &str) -> Project {
    let p = Project::new(name);
    let (said, code) = p.ns(&STARTED, None);
    assert_eq!(code, 0, "{said}");
    let (said, code) = p.ns(&["start-agent", "--item", "aa11"], None);
    assert_eq!(code, 0, "{said}");
    until("the agents run no command", || {
        let site = p.site();
        let agent = agents::of(&site, "night-work").first().cloned();
        let builder = agent.map(|agent| site.for_shift(&agent));
        builder.is_some_and(|one| leaving::running(&one).is_some())
            && leaving::running(&site).is_some()
    });
    p
}

fn stop(p: &Project, more: &[&str]) -> String {
    let named = p.named();
    let mut args = vec!["stop-shift", "--project", &named];
    args.extend(more);
    let (said, code) = p.ns(&args, None);
    assert_eq!(code, 0, "{said}");
    said
}

/// What the guard answers to `command`, which the conversation is about to run; empty when it runs.
fn before(p: &Project, command: &str) -> String {
    let call = serde_json::json!({
        "session_id": SESSION, "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_use_id": command, "tool_input": { "command": command },
        "transcript_path": p.transcript(),
    });
    let (said, code) = p.ns(
        &["hook", "claude", "hardhat"],
        Some(call.to_string().as_bytes()),
    );
    assert_eq!(code, 0, "{said}");
    said
}

fn ended(p: &Project) -> bool {
    p.0.project
        .join(".nightshift/shifts/night-work/runtime/.ended")
        .is_file()
}

#[test]
fn a_stop_waits_for_the_running_command_of_every_agent() {
    let p = at_work("gentle-wait");
    let said = stop(&p, &[]);
    assert!(
        said.contains("stopping the Coordinator") && said.contains("stopping the Builder of item"),
        "{said}"
    );
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(p.workers().1.len(), 2, "no command is cut off");
    let staying = leaving::staying(&p.site());
    assert_eq!(staying.len(), 2, "{staying:?}");
    for one in &staying {
        let running = one.running.as_ref().expect("its command is known");
        assert!(running.what.contains(COMMAND), "{staying:?}");
    }
    assert!(!ended(&p), "nobody has clocked the shift out yet");

    crate::support::write_record(p.0.project.join(".home/done"), "").expect("the command may end");
    until("both agents leave once their command is over", || {
        p.workers().1.is_empty()
    });
    until("the shift is clocked out", || ended(&p));
    assert_eq!(leaving::staying(&p.site()), Vec::new());
    let (said, code) = p.start(&[]);
    assert_eq!(code, 0, "it goes on from there: {said}");
}

#[test]
fn a_stop_now_cuts_the_commands_off() {
    let p = at_work("gentle-now");
    stop(&p, &[]);
    assert_eq!(p.workers().1.len(), 2, "the first order waits");
    let running: Vec<String> = p
        .workers()
        .1
        .iter()
        .flat_map(|agent| leaving::commands_of(agent))
        .map(|(command, _)| command)
        .collect();
    assert_eq!(running.len(), 2, "each runs its command");
    stop(&p, &["--now"]);
    assert_eq!(p.workers().1, Vec::<String>::new());
    for command in running {
        assert_eq!(pid_alive(&command), Alive::No, "its command goes with it");
    }
    assert!(ended(&p) && leaving::staying(&p.site()).is_empty());
}

/// The hooks of a plugin up to 0.69.0 record a call without its words. The process that runs says them.
#[test]
fn a_call_recorded_without_its_words_still_names_the_command_that_runs() {
    let p = at_work("gentle-wordless");
    let site = p.site();
    let session = nightshift_application::shift::lease::load(&site)
        .expect("the Coordinator's lease")
        .session;
    let who = Caller {
        session: &session,
        agent: "",
    };
    open_calls::begin(&site, "call", who, "").expect("its command begins");
    let running = leaving::running(&site).expect("its command is known");
    assert!(running.what.contains(COMMAND), "{running:?}");
    stop(&p, &["--now"]);
}

#[test]
fn a_conversation_a_person_opened_goes_on_until_its_command_and_its_turn_end() {
    let p = Project::new("gentle-conversation");
    p.placed();
    let open = Open::new();
    p.converse_in(&open, "{\"type\":\"user\"}");
    let who = Caller {
        session: SESSION,
        agent: "",
    };
    open_calls::begin(&p.site(), "call", who, "make deploy").expect("its command begins");
    for how in [&[][..], &["--now"]] {
        stop(&p, how);
        let staying = leaving::staying(&p.site());
        assert_eq!(staying.len(), 1, "{how:?}: {staying:?}");
        assert_eq!(staying[0].conversation.as_deref(), Some("claude"));
        let running = staying[0].running.as_ref().expect("its command runs");
        assert_eq!(running.what, "make deploy");
    }
}

#[test]
fn a_stopped_conversation_only_wraps_up_and_is_its_owners_again_at_the_next_message() {
    let p = Project::new("gentle-refuses");
    p.placed();
    p.converse();
    let runs = "make deploy";
    assert_eq!(before(&p, runs), "", "a shift at work runs its commands");
    crate::support::write_record(
        p.0.project.join(".nightshift/shifts/night-work/STOP"),
        "stopped by owner\n",
    )
    .expect("the order");
    assert!(before(&p, runs).contains("deny"));
    assert_eq!(before(&p, "git commit -m 'wip: the deploy'"), "");
    p.hook("prompt-submit");
    assert!(ended(&p));
    assert_eq!(before(&p, runs), "");
}
