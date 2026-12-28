//! The loop guard through the real hooks: identical failures in a row bring one warning and no
//! refusal under the shipped rules, a set stopping threshold refuses the next identical request
//! once, and nothing else a shift does is ever counted.

use std::path::Path;
use std::process::Command;

use crate::support::{execute, Fixture};

const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n- [ ] **2. Open two.** <!-- id: bb22 -->\n";
const WARNING: &str = "has now failed the same way";
const SECRET: &str = "cargo test --token hunter2secret";

fn armed(f: &Fixture, rules: &str) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        "1700000000\t\t\tarm\t\n1700000060\t1. Done one.\t\ttick\t\n",
    );
    f.file("rules.json", rules);
}

fn hook(f: &Fixture, name: &str, payload: &str) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["hook", "claude", name])
        .current_dir(&f.project)
        .env("HOME", &f.project)
        .env("XDG_CONFIG_HOME", f.project.join(".config"))
        .env_remove("XDG_DATA_HOME")
        .env("CLAUDE_PROJECT_DIR", &f.project)
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("NIGHTSHIFT_REVIVAL")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CURSOR_PROJECT_DIR");
    let (out, err, code) = execute(command, Some(payload.as_bytes()));
    assert_eq!(code, 0, "{out}{err}");
    out
}

/// A shell command that failed, as the host reports it: `n` names the call.
fn failed(f: &Fixture, session: &str, n: usize, command: &str, output: &str) -> String {
    hook(
        f,
        "pulse",
        &format!(
            r#"{{"session_id":"{session}","hook_event_name":"PostToolUseFailure","tool_name":"Bash","tool_input":{{"command":"{command}"}},"cwd":"{}","tool_use_id":"{session}-{n}","error":"Exit code 101\n{output}","is_interrupt":false}}"#,
            crate::support::json_path(&f.project)
        ),
    )
}

/// Any other tool call that ended well.
fn done(f: &Fixture, session: &str, n: usize, tool: &str, input: &str) -> String {
    hook(
        f,
        "pulse",
        &format!(
            r#"{{"session_id":"{session}","hook_event_name":"PostToolUse","tool_name":"{tool}","tool_input":{input},"cwd":"{}","tool_use_id":"{session}-{n}","tool_response":{{"stdout":"ok","stderr":"","interrupted":false}}}}"#,
            crate::support::json_path(&f.project)
        ),
    )
}

/// The pre-tool hook's answer to a shell request: empty when it goes through.
fn asked(f: &Fixture, command: &str) -> String {
    hook(
        f,
        "hardhat",
        &format!(
            r#"{{"session_id":"s1","hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{{"command":"{command}"}},"cwd":"{}"}}"#,
            crate::support::json_path(&f.project)
        ),
    )
}

fn warnings(replies: &[String]) -> usize {
    replies.iter().filter(|r| r.contains(WARNING)).count()
}

#[test]
fn twenty_identical_failures_warn_once_and_refuse_nothing() {
    let f = Fixture::new("loop-defaults");
    armed(&f, "{}\n");
    let replies: Vec<String> = (1..=20)
        .map(|n| failed(&f, "s1", n, SECRET, "error: linking failed, took 0.4s"))
        .collect();
    assert_eq!(warnings(&replies), 1, "{replies:#?}");
    assert!(
        replies[5].contains("The same Bash call has now failed the same way 6 times in a row"),
        "{}",
        replies[5]
    );
    assert_eq!(asked(&f, SECRET), "", "the shipped rules never refuse");
    // What was kept and what was said hold nothing of the command.
    let log = crate::support::read_record(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default();
    assert!(log.contains("loop guard: the same Bash call failed the same way 6 times in a row during 2. Open two."), "{log}");
    let streak =
        crate::support::read_record(f.project.join(".local/share/nightshift/sessions/s1.streak"))
            .expect("the streak is kept");
    for text in [&log, &streak, &replies.concat()] {
        assert!(
            !text.contains("hunter2secret") && !text.contains("linking failed"),
            "{text}"
        );
    }
    assert!(streak.contains("\t20\t"), "{streak}");
}

#[test]
fn a_set_threshold_refuses_the_identical_request_once_and_lets_a_different_one_through() {
    let f = Fixture::new("loop-stop");
    armed(&f, "{\"loopGuard\": {\"stopAt\": 12}}\n");
    for n in 1..=11 {
        failed(&f, "s1", n, SECRET, "error: linking failed");
        assert_eq!(asked(&f, SECRET), "", "request {} goes through", n + 1);
    }
    failed(&f, "s1", 12, SECRET, "error: linking failed");
    // A different thirteenth request proceeds, and does not spend the refusal.
    assert_eq!(asked(&f, "cargo build"), "");
    let refused = asked(&f, SECRET);
    assert!(
        refused.contains(
            "BLOCKED once: this exact Bash call has failed the same way 12 times in a row"
        ),
        "{refused}"
    );
    assert!(!refused.contains("hunter2secret"));
    assert_eq!(
        asked(&f, SECRET),
        "",
        "the same request runs when it is sent again"
    );
    let log = crate::support::read_record(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default();
    assert!(log.contains("loop guard: refused one Bash request after 12 identical failures in a row during 2. Open two. (loopGuard.stopAt 12)"), "{log}");
}

/// A project whose loop guard warns, and stops a request that goes on.
fn ordinary(name: &str) -> Fixture {
    let f = Fixture::new(name);
    armed(&f, "{\"loopGuard\": {\"stopAt\": 3}}\n");
    f
}

#[test]
fn a_failing_test_run_again_after_each_edit_is_never_counted() {
    let f = ordinary("loop-edits");
    let mut replies = Vec::new();
    let mut n = 0;
    let mut next = || {
        n += 1;
        n
    };
    // Twenty rounds of the same failing test, each after an edit.
    for _ in 0..20 {
        replies.push(failed(&f, "s1", next(), "cargo test", "2 failed"));
        replies.push(done(
            &f,
            "s1",
            next(),
            "Edit",
            r#"{"file_path":"src/a.rs"}"#,
        ));
        assert_eq!(asked(&f, "cargo test"), "");
    }
    assert_eq!(warnings(&replies), 0, "{replies:#?}");
}

#[test]
fn a_changing_result_a_poll_and_a_planned_retry_are_never_counted() {
    let f = ordinary("loop-changing");
    let mut replies = Vec::new();
    let mut n = 0;
    let mut next = || {
        n += 1;
        n
    };
    // A result that changes, a poll that waits, a planned retry after a pause.
    for round in 0..20 {
        replies.push(failed(
            &f,
            "s1",
            next(),
            "cargo test",
            &format!("{round} failed"),
        ));
        replies.push(failed(
            &f,
            "s1",
            next(),
            "sleep 30 && gh run view 7",
            "still running",
        ));
        replies.push(failed(
            &f,
            "s1",
            next(),
            "make deploy",
            "connection refused",
        ));
        replies.push(done(&f, "s1", next(), "Bash", r#"{"command":"sleep 10"}"#));
        assert_eq!(asked(&f, "make deploy"), "");
    }
    assert_eq!(warnings(&replies), 0, "{replies:#?}");
}

#[test]
fn repeated_reads_and_unreported_results_are_never_counted() {
    let f = ordinary("loop-reads");
    let mut replies = Vec::new();
    let mut n = 0;
    let mut next = || {
        n += 1;
        n
    };
    // Repeated reads, failing or not.
    for _ in 0..20 {
        replies.push(done(
            &f,
            "s1",
            next(),
            "Read",
            r#"{"file_path":"src/a.rs"}"#,
        ));
    }
    // A call whose result the host did not report.
    for _ in 0..20 {
        let payload = format!(
            r#"{{"session_id":"s1","tool_name":"Bash","tool_input":{{"command":"make"}},"cwd":"{}"}}"#,
            crate::support::json_path(&f.project)
        );
        replies.push(hook(&f, "pulse", &payload));
    }
    assert_eq!(warnings(&replies), 0, "{replies:#?}");
}

#[test]
fn a_duplicate_event_and_another_session_never_inflate_a_streak() {
    let f = Fixture::new("loop-apart");
    armed(&f, "{}\n");
    let mut replies = Vec::new();
    // Five failures, each reported twice.
    for n in 1..=5 {
        replies.push(failed(&f, "s1", n, "cargo test", "2 failed"));
        replies.push(failed(&f, "s1", n, "cargo test", "2 failed"));
    }
    assert_eq!(
        warnings(&replies),
        0,
        "ten events, five calls: {replies:#?}"
    );
    // Another conversation's failures are its own.
    for n in 1..=20 {
        replies.push(failed(&f, "s2", n, "cargo test", "2 failed"));
    }
    assert_eq!(warnings(&replies), 0);
    // Reads in between do not hide the sixth.
    replies.push(done(&f, "s1", 50, "Read", r#"{"file_path":"src/a.rs"}"#));
    replies.push(failed(&f, "s1", 6, "cargo test", "2 failed"));
    assert_eq!(warnings(&replies), 1);
    // The next item starts its own count.
    f.file("shifts/night/punch-list.md", &PUNCH.replace("- [ ] **2.", "- [x] **2.").replace("\n- [x] **2. Open two.** <!-- id: bb22 -->\n", "\n- [x] **2. Open two.** <!-- id: bb22 -->\n- [ ] **3. Open three.** <!-- id: cc33 -->\n"));
    let moved: Vec<String> = (7..=11)
        .map(|n| failed(&f, "s1", n, "cargo test", "2 failed"))
        .collect();
    assert_eq!(warnings(&moved), 0, "{moved:#?}");
}

#[test]
fn an_item_that_lists_done_criteria_is_told_to_answer_each() {
    let f = Fixture::new("criteria-notice");
    armed(&f, "{}\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n- [ ] **2. Open two.** <!-- id: bb22 -->\n  - Done when:\n    1. The export keeps its heading.\n    2. The old file still opens.\n- [ ] **3. Open three.** <!-- id: cc33 -->\n",
    );
    let started = done(&f, "s1", 1, "Read", r#"{"file_path":"a"}"#);
    assert!(started.contains("item 2. Open two. started"), "{started}");
    assert!(
        started.contains("this item lists 2 done criteria: answer each by its number in a Done criteria section placed first in the receipt, as met, not met or not checked"),
        "{started}"
    );
}

fn doctor(f: &Fixture) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["doctor", "--project"])
        .arg(&f.project)
        .current_dir(&f.project)
        .env("HOME", &f.project)
        .env("XDG_CONFIG_HOME", f.project.join(".config"))
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("NIGHTSHIFT_SHIFT");
    execute(command, None).0
}

#[test]
fn doctor_names_what_the_guard_cannot_see_on_the_host_that_runs_the_shift() {
    let f = Fixture::new("loop-doctor");
    armed(&f, "{}\n");
    assert!(
        !doctor(&f).contains("loopGuard"),
        "Claude Code reports all it needs, under the shipped thresholds"
    );
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\ncodex\n");
    f.file(
        "rules.json",
        "{\"loopGuard\": {\"warnAt\": 0, \"stopAt\": 12}}\n",
    );
    let report = doctor(&f);
    assert!(
        report.contains("loopGuard warns off, refuses once at 12"),
        "{report}"
    );
    assert!(report.contains("loopGuard (Codex): the host sends no event for a failed call, so a failure is counted only where the payload carries an exit status"), "{report}");
    assert!(
        report.contains("loopGuard (Codex): the host does not say how long a call took"),
        "{report}"
    );
    f.file(
        "shifts/night/runtime/.shift-session",
        "s1\n\n\n\nantigravity\n",
    );
    assert!(doctor(&f).contains(
        "the host reports no result for a tool call, so repeated failures are not counted"
    ));
}
