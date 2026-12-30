//! A shift limits the conversation that works it and no other: whatever state the shift or its
//! records are in, another conversation of the project runs every call and ends every turn. A shift
//! nobody is at work on is off once it is stopped.

use std::path::Path;

use nightshift_application::project::workspace::LINK_FILE;
use serde_json::{json, Value};

use crate::support::{native_hook, Fixture, HookCall};

const OPEN: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. Open one.** <!-- id: aa11 -->\n";

/// A shift that conversation `s1` works.
fn shift(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("rules.json", r#"{"forbiddenCommands":"git .*push"}"#);
    f.file("shifts/night/punch-list.md", OPEN);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f
}

fn claude(project: &Path) -> Vec<(String, String)> {
    vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())]
}

fn hook(f: &Fixture, name: &str, payload: &Value) -> String {
    let call = HookCall {
        host: "claude",
        hook: name,
        payload: &payload.to_string(),
        env: &claude,
    };
    native_hook(f, &call).0
}

/// Whether the guard refuses `session` the shell command `command`.
fn refused(f: &Fixture, session: &str, command: &str) -> bool {
    let call = json!({"session_id": session, "cwd": f.project, "tool_name": "Bash", "tool_input": {"command": command}});
    hook(f, "hardhat", &call).contains("BLOCKED")
}

/// Whether the end of a turn of `session` is held.
fn held(f: &Fixture, session: &str) -> bool {
    hook(f, "clock-out-gate", &json!({"session_id": session})).contains("DO NOT STOP")
}

fn is_there(f: &Fixture, rel: &str) -> bool {
    f.project.join(".nightshift").join(rel).exists()
}

const ARMED: &str = "shifts/night/runtime/.shift-armed";

fn stop(f: &Fixture) -> String {
    let (said, code) = crate::workspace_shift::ns(f, &["stop-shift", "--shift", "night"]);
    assert_eq!(code, 0, "{said}");
    said
}

#[test]
fn only_the_shifts_own_conversation_is_kept_from_its_records_and_rules() {
    let f = shift("others-records");
    for command in [
        "cat .nightshift/shifts/night/runtime/*",
        "cat .nightshift/shifts/night/runtime/.shift-lease",
        "git push origin main",
    ] {
        assert!(refused(&f, "s1", command), "{command}");
        assert!(!refused(&f, "s2", command), "{command}");
    }
    assert!(held(&f, "s1"));
    assert!(!held(&f, "s2"));
}

#[test]
fn records_of_a_newer_nightshift_limit_only_the_shifts_own_conversation() {
    let f = shift("others-newer");
    f.file("state-version", "99\n");
    assert!(refused(&f, "s1", "true"));
    assert!(held(&f, "s1"));
    assert!(!refused(&f, "s2", "true"));
    assert!(!held(&f, "s2"));
}

#[test]
fn a_records_link_that_names_no_folder_limits_nobody() {
    let f = shift("others-link");
    crate::support::write_record(f.project.join(LINK_FILE), "").expect("the link is written");
    assert!(!refused(&f, "s2", "true"));
    assert!(!held(&f, "s2"));
}

#[test]
fn the_shifts_own_conversation_reads_the_records_of_another_project() {
    let f = shift("others-project");
    let other = Fixture::new("others-project-beside");
    other.file("shifts/day/punch-list.md", OPEN);
    let there = other.project.display();
    let own = f.project.display();
    assert!(!refused(&f, "s1", &format!("cat {there}/.nightshift/*")));
    assert!(!refused(
        &f,
        "s1",
        &format!("cat {there}/.nightshift/shifts/day/runtime/*; ls")
    ));
    for command in [
        format!("cat {own}/.nightshift/*"),
        format!("cat {there}/.nightshift/* {own}/.nightshift/*"),
        format!("cat {there}/.nightshift/../../{own}/.nightshift/*"),
    ] {
        assert!(refused(&f, "s1", &command), "{command}");
    }
}

#[test]
fn filing_that_is_due_is_asked_of_the_conversation_that_worked_the_shift() {
    let done = || {
        let f = shift("others-filing");
        f.file("rules.json", r#"{"archive":{"automatic":true}}"#);
        f.file(
            "shifts/night/punch-list.md",
            &OPEN.replace("- [ ]", "- [x]"),
        );
        f.file("shifts/night/STOP", "");
        f.file("shifts/night/runtime/.turn-end", "9999999999 s1\n");
        f
    };
    let f = done();
    assert!(held(&f, "s1"));
    assert!(!held(&f, "s1"), "it is asked once");

    let f = done();
    assert!(!held(&f, "s2"));
    assert!(!is_there(&f, ARMED), "nobody was at work on it");
}

#[test]
fn a_stopped_shift_nobody_is_at_work_on_is_off_at_once() {
    let f = shift("others-stop");
    f.file("shifts/night/runtime/.turn-end", "9999999999 s1\n");
    let said = stop(&f);
    assert!(said.contains("clocked out"), "{said}");
    assert!(!is_there(&f, ARMED));
    assert!(is_there(&f, "shifts/night/contract.md"));
    assert!(!refused(&f, "s2", "cat .nightshift/shifts/night/runtime/*"));
    assert!(!refused(&f, "s1", "cat .nightshift/shifts/night/runtime/*"));
}

#[test]
fn a_stopped_shift_in_a_turn_is_clocked_out_by_its_own_conversation() {
    let f = shift("others-stop-turn");
    let probe = json!({"session_id": "s1", "cwd": f.project, "tool_name": "Bash", "tool_input": {"command": "true"}});
    hook(&f, "hardhat", &probe);
    hook(&f, "pulse", &probe);
    let said = stop(&f);
    assert!(!said.contains("clocked out"), "{said}");
    assert!(is_there(&f, ARMED));
    assert!(!held(&f, "s2"));
    assert!(is_there(&f, ARMED), "another conversation ended it");
    held(&f, "s1");
    assert!(!is_there(&f, ARMED));
}

/// The conversation went without a word: the next turn that ends in the project clocks the stopped
/// shift out, also beside another shift, which goes on.
#[test]
fn a_stopped_shift_whose_conversation_is_gone_is_clocked_out_beside_another() {
    let f = shift("others-stop-gone");
    f.file("shifts/night/STOP", "");
    f.file("shifts/day/punch-list.md", OPEN);
    f.file("shifts/day/runtime/.shift-armed", "");
    f.file("shifts/day/runtime/.shift-session", "s3\n\n\n\nclaude\n");
    f.file("shifts/night/runtime/.turn-end", "9999999999 s1\n");
    assert!(!held(&f, "s2"));
    assert!(!is_there(&f, ARMED));
    assert!(is_there(&f, "shifts/day/runtime/.shift-armed"));
    assert!(held(&f, "s3"));
}

/// One conversation plans: a shift starts beside it, and its room stays.
#[test]
fn a_shift_starts_while_another_conversation_plans() {
    const ROOM: &str = "s1\nclaude\n1797000000\n";
    let (f, _) = crate::workspace_shift::planned("others-room-start", "- [ ] **1. Build.**\n");
    crate::workspace_shift::known(&f);
    f.file("runtime/plan-room", ROOM);
    let (said, code) = crate::workspace_shift::start(&f);
    assert_eq!(code, 0, "{said}");
    let room = f.project.join(".nightshift/runtime/plan-room");
    assert_eq!(
        crate::support::read_record(room).expect("the room is kept"),
        ROOM
    );
}
