//! The clock-out gate answers as the shell's does: release when nothing is armed or the stop is
//! the owner's, hold with the contract while items are open, end the shift on a stop-work order,
//! on done and at quitting time, end a stalled shift only on the owner's `stallMax`, let a turn
//! that ended at its usage limit go, and leave another conversation's stop alone.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_hook, native_hook, set_modified, Fixture, HookCall};

fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}([ T][0-9:]{5,8})?( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>");
    let t = Regex::new(r"\b1[0-9]{9}\b")
        .expect("compiles")
        .replace_all(&t, "<epoch>");
    // A timeline drawn up to this second; its drawing is the receipts index contract's to check.
    let t = Regex::new(r"(?s)<svg .*</svg>")
        .expect("compiles")
        .replace_all(&t, "<svg/>");
    // A session measured up to now: two runs seconds apart record their own elapsed seconds.
    let t = Regex::new(r"(?m)^- <epoch> <epoch> [0-9]+ ")
        .expect("compiles")
        .replace_all(&t, "- <epoch> <epoch> <seconds> ");
    // A span measured up to now may fall either side of a minute.
    Regex::new(r"[0-9]+h [0-9]+m")
        .expect("compiles")
        .replace_all(&t, "<duration>")
        .into_owned()
}

fn claude(project: &Path) -> Vec<(String, String)> {
    vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())]
}

fn codex(project: &Path) -> Vec<(String, String)> {
    vec![("CODEX_PROJECT_DIR".into(), project.display().to_string())]
}

const RULES: &str = r#"{"clockOutMessage":"DO NOT STOP — keep working the punch list at ${punch}.","stallMax":0,"stallWarnEvery":3}"#;

const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n- [ ] **2. Open two.** <!-- id: bb22 -->\n";

/// An armed run owned by conversation `s1`, its ticked item already marked.
fn armed(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file("rules.json", RULES);
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        "1700000000\t\t\tarm\t\n1700000060\t1. Done one.\t\ttick\t\n",
    );
}

fn gate<'a>(
    host: &'a str,
    payload: &'a str,
    env: &'a dyn Fn(&Path) -> Vec<(String, String)>,
) -> HookCall<'a> {
    HookCall {
        host,
        hook: "clock-out-gate",
        payload,
        env,
    }
}

const S1: &str = r#"{"session_id":"s1","stop_hook_active":false}"#;

#[test]
fn the_gate_holds_open_work_and_releases_the_rest() {
    let env = claude;
    compare_hook(
        "gate-unarmed",
        |f| f.file("state-version", "4\n"),
        &gate("claude", S1, &env),
        &normal,
    );
    compare_hook("gate-hold", armed, &gate("claude", S1, &env), &normal);
    let other = r#"{"session_id":"s2"}"#;
    compare_hook(
        "gate-other-session",
        armed,
        &gate("claude", other, &env),
        &normal,
    );
    let bare = |f: &Fixture| {
        armed(f);
        f.file("rules.json", "{}\n");
    };
    compare_hook(
        "gate-hold-no-message",
        bare,
        &gate("claude", S1, &env),
        &normal,
    );
    let x = codex;
    let codex_site = |f: &Fixture| {
        armed(f);
        f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\ncodex\n");
    };
    compare_hook(
        "gate-hold-codex",
        codex_site,
        &gate("codex", S1, &x),
        &normal,
    );
}

#[test]
fn the_gate_ends_the_shift() {
    let env = claude;
    let stopped = |f: &Fixture| {
        armed(f);
        f.file("shifts/night/STOP", "owner\n");
    };
    compare_hook("gate-stop", stopped, &gate("claude", S1, &env), &normal);
    let done = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n",
        );
    };
    compare_hook("gate-done", done, &gate("claude", S1, &env), &normal);
    let late = |f: &Fixture| {
        armed(f);
        f.file("shifts/night/runtime/deadline", "1700000000\n");
    };
    compare_hook("gate-deadline", late, &gate("claude", S1, &env), &normal);
    let stalled = |f: &Fixture| {
        armed(f);
        f.file(
            "rules.json",
            r#"{"clockOutMessage":"DO NOT STOP.","stallMax":2,"stallWarnEvery":3}"#,
        );
        f.file("shifts/night/runtime/.stall", "x\n1\n");
    };
    compare_hook(
        "gate-stall-new",
        stalled,
        &gate("claude", S1, &env),
        &normal,
    );
}

#[test]
fn a_turn_at_its_usage_limit_is_let_go() {
    let env = claude;
    let limited = |f: &Fixture| {
        armed(f);
        // The conversation as binding records it: its transcript named, so the record reads the
        // same whether or not a host process runs above the tests.
        f.file(
            "shifts/night/runtime/.shift-session",
            &format!(
                "s1\n{}\n\n\nclaude\n",
                f.project.join(".nightshift/t.jsonl").display()
            ),
        );
        f.file(
            "t.jsonl",
            "{\"type\":\"user\",\"message\":{\"content\":\"go\"}}\n{\"type\":\"user\",\"isMeta\":true,\"message\":{\"content\":\"Usage limit reached; a short grace allowance remains\"}}\n",
        );
    };
    let p = r#"{"session_id":"s1","transcript_path":"<project>/.nightshift/t.jsonl"}"#;
    compare_hook(
        "gate-usage-limit",
        limited,
        &gate("claude", p, &env),
        &normal,
    );
}

/// An armed run whose conversation's transcript has one subagent beside it, its last line `last`.
fn coordinating(f: &Fixture, last: &str) {
    armed(f);
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!(
            "s1\n{}\n\n\nclaude\n",
            f.project.join(".nightshift/t.jsonl").display()
        ),
    );
    f.file(
        "t.jsonl",
        "{\"type\":\"user\",\"message\":{\"content\":\"go\"}}\n",
    );
    f.file(
        "t/subagents/agent-a1.jsonl",
        &format!("{{\"type\":\"user\",\"isSidechain\":true,\"message\":{{\"content\":\"build it\"}}}}\n{last}\n"),
    );
}

const WORKING: &str = r#"{"type":"assistant","isSidechain":true,"message":{"stop_reason":"tool_use","content":[{"type":"tool_use","name":"Bash"}]}}"#;
const FINISHED: &str = r#"{"type":"assistant","isSidechain":true,"message":{"stop_reason":"end_turn","content":[{"type":"text","text":"Built."}]}}"#;
const TRANSCRIPT: &str = r#"{"session_id":"s1","transcript_path":"<project>/.nightshift/t.jsonl","stop_hook_active":true}"#;

fn held(f: &Fixture) -> bool {
    let (out, err, code) = native_hook(f, &gate("claude", TRANSCRIPT, &claude));
    assert_eq!(code, 0, "{err}");
    out.contains("DO NOT STOP")
}

#[test]
fn a_headless_coordinator_waits_for_its_helper_and_goes_on_once_it_ended() {
    let f = Fixture::new("gate-helper-working");
    armed(&f);
    let me = std::process::id();
    f.file(
        "shifts/night/runtime/.shift-lease",
        &format!("s1\nclaude\n1\nn1\n{me}\n\n"),
    );
    f.file(
        "shifts/night-builder-bb22/runtime/helper",
        "parent=night\nitem=bb22\n",
    );
    f.file(
        "shifts/night-builder-bb22/runtime/.shift-lease",
        &format!("h\ncodex\n1\nn2\n{me}\n\n"),
    );
    let worker = |project: &Path| {
        let mut env = claude(project);
        env.push(("NIGHTSHIFT_LEASE_NONCE".into(), "n1".into()));
        env.push(("NIGHTSHIFT_LEASE_GENERATION".into(), "1".into()));
        env
    };
    let holds = || native_hook(&f, &gate("claude", S1, &worker)).0;
    for _ in 0..4 {
        assert!(!holds().contains("DO NOT STOP"));
    }
    let log = std::fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default();
    assert!(
        log.contains("waiting on 1 helper") && !log.contains("blocked worker"),
        "{log}"
    );
    f.file("shifts/night-builder-bb22/runtime/.ended", "shiftId=x\n");
    assert!(holds().contains("DO NOT STOP"));
}

#[test]
fn a_coordinator_waiting_on_its_own_subagents_is_let_go() {
    let f = Fixture::new("gate-subagent-working");
    coordinating(&f, WORKING);
    assert!(
        !held(&f),
        "a subagent still at work lets the coordinator's turn end"
    );
    let log = std::fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default();
    assert!(log.contains("waiting on 1 subagent"), "{log}");
    assert!(
        f.project
            .join(".nightshift/shifts/night/runtime/.shift-armed")
            .is_file(),
        "the shift stays armed"
    );
}

#[test]
fn a_finished_or_silent_subagent_does_not_hold_the_coordinator_off_work() {
    let done = Fixture::new("gate-subagent-finished");
    coordinating(&done, FINISHED);
    assert!(
        held(&done),
        "a subagent that replied leaves the coordinator held"
    );

    let hung = Fixture::new("gate-subagent-silent");
    coordinating(&hung, WORKING);
    set_modified(
        &hung.project.join(".nightshift/t/subagents/agent-a1.jsonl"),
        std::time::SystemTime::now() - std::time::Duration::from_hours(2),
    );
    assert!(
        held(&hung),
        "a subagent silent past the idle window no longer counts"
    );
}

#[test]
fn a_helper_that_waits_for_its_own_command_goes_on_and_ends_when_it_has_stopped() {
    let f = Fixture::new("gate-helper-waits");
    armed(&f);
    let run = "shifts/night-builder-bb22/runtime";
    f.file(&format!("{run}/helper"), "parent=night\nitem=bb22\n");
    f.file(&format!("{run}/.shift-armed"), "");
    f.file(&format!("{run}/.shift-session"), "a1\n\n\n\nantigravity\n");
    let env = |project: &Path| {
        vec![
            (
                "NIGHTSHIFT_PROJECT_DIR".into(),
                project.display().to_string(),
            ),
            ("NIGHTSHIFT_RUN".into(), "night-builder-bb22".into()),
        ]
    };
    let stop = |idle: bool| {
        let payload = format!(
            r#"{{"continuationActive":false,"conversationId":"a1","cwd":"{}","error":"","executionNum":0,"fullyIdle":{idle},"hookEventName":"Stop","terminationReason":"NO_TOOL_CALL"}}"#,
            crate::support::json_path(&f.project)
        );
        native_hook(&f, &gate("antigravity", &payload, &env));
        f.project
            .join(".nightshift")
            .join(run)
            .join(".ended")
            .is_file()
    };
    assert!(
        !stop(false),
        "a turn that waits on its command has not ended"
    );
    assert!(stop(true), "the real stop ends the helper");
}
