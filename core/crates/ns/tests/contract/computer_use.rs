//! What a shift uses of the computer: on a shift no watchman watches, its own tool calls have it
//! recorded beside the work, and `ns computer-use` and `ns status` tell it. A whole project's is
//! its shifts' together, with the disk measured beside the command that asks for it.

use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::support::{git_identity, native_hook, run, Fixture, HookCall};
use crate::workspace::{git, repository};

/// How long a sample may take to come: its processor figure is made of two readings, seconds
/// apart, by a process the call only starts.
const SOON: Duration = Duration::from_secs(60);

/// Runs `ns` in the fixture and gives what it printed.
fn ns(f: &Fixture, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command.args(args);
    let (out, err, code) = run(command, f, None);
    assert_eq!(code, 0, "ns {args:?}: {out}{err}");
    out
}

/// A punch list with one item open.
fn list(title: &str) -> String {
    format!("# Punch List — {title}\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n")
}

/// The project's figures, asked for until its disk was measured.
fn total(f: &Fixture) -> Value {
    let from = Instant::now();
    loop {
        let told = ns(f, &["computer-use", "--project-total", "--json"]);
        let used: Value = serde_json::from_str(&told).expect("the answer is JSON");
        if used["disk"]["bytes"].as_u64().is_some_and(|disk| disk > 0) {
            return used;
        }
        assert!(from.elapsed() < SOON, "no disk came: {used}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[test]
fn a_projects_shifts_at_work_add_up_and_a_filed_one_keeps_its_highest_figures() {
    let f = Fixture::new("computer-use-total");
    f.file("state-version", "5\n");
    let now = nightshift_application::system::clock::epoch_millis();
    let samples = |shift: &str| format!("shifts/{shift}/runtime/computer-use/samples.tsv");
    for (shift, memory) in [("night", 5_000), ("dusk", 7_000)] {
        f.file(&format!("shifts/{shift}/punch-list.md"), &list(shift));
        f.file(&format!("shifts/{shift}/runtime/.shift-armed"), "");
        let sample = format!("{now}\t{memory}\t150\t-\t2\t0\n");
        f.file(&samples(shift), &sample);
    }
    f.file("archive/dawn/punch-list.md", &list("dawn"));
    f.file(
        "archive/dawn/runtime/computer-use/samples.tsv",
        "1000\t9000\t50\t800\t1\t0\n31000\t4000\t250\t900\t3\t0\n",
    );
    f.file("archive/older/punch-list.md", &list("older"));

    let used = total(&f);
    assert_eq!(used["recording"], true);
    assert_eq!(
        used["now"],
        json!({ "memory": 12_000, "processor": 3.0, "agents": 4, "memoryAtMost": true })
    );
    let shifts = used["shifts"].as_array().expect("its shifts");
    assert_eq!(shifts.len(), 3, "one recorded nothing: {used}");
    assert_eq!(
        (&used["unrecorded"], &used["since"]),
        (&json!(1), &json!(1_000))
    );
    let dawn = &shifts[2];
    assert_eq!(
        (&dawn["title"], &dawn["now"], &dawn["lastAt"]),
        (&json!("dawn"), &Value::Null, &json!(31_000))
    );
    assert_eq!(
        dawn["highest"],
        json!({ "memory": 9_000, "processor": 2.5, "disk": 900, "agents": 3 })
    );

    // One of them could not read its memory: the other's alone is not the project's.
    f.file(&samples("dusk"), &format!("{now}\t-\t150\t-\t2\t0\n"));
    assert_eq!(
        total(&f)["now"],
        json!({ "memory": null, "processor": 3.0, "agents": 4, "memoryAtMost": false })
    );

    // A shift that goes on after a long pause does not show what it used before as what it uses now.
    let before = now - 3_600_000;
    f.file(&samples("dusk"), &format!("{before}\t7000\t150\t-\t2\t0\n"));
    let used = total(&f);
    let shifts = used["shifts"].as_array().expect("its shifts");
    let dusk = shifts.iter().find(|shift| shift["shiftId"] == "dusk");
    let dusk = dusk.expect("the shift is listed");
    assert_eq!(
        (&dusk["now"], &dusk["lastAt"]),
        (&Value::Null, &json!(before))
    );
}

#[test]
fn a_project_without_shifts_has_a_disk_and_no_other_figure() {
    let f = Fixture::new("computer-use-no-shifts");
    f.file("state-version", "5\n");
    let used = total(&f);
    assert_eq!((&used["now"], &used["shifts"]), (&Value::Null, &json!([])));
}

/// What the only shift uses, asked for until a sample came.
fn sampled(f: &Fixture) -> Value {
    let from = Instant::now();
    loop {
        let told = ns(f, &["computer-use", "--json"]);
        let used: Value = serde_json::from_str(&told).expect("the answer is JSON");
        if used["now"].is_object() {
            return used;
        }
        assert!(from.elapsed() < SOON, "no sample came: {used}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Has the session `s1` of the only shift end the shell call `command`.
fn ran(f: &Fixture, command: &str) {
    let payload = json!({
        "session_id": "s1", "tool_name": "Bash", "tool_input": { "command": command },
    });
    let (out, err, code) = native_hook(
        f,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: &payload.to_string(),
            env: &|project| vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())],
        },
    );
    assert_eq!(code, 0, "{out}{err}");
}

/// Has the shift `night` of `f` at work without a worktree of Nightshift's.
fn at_work_in_place(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", &list("night"));
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    let policy = json!({ "shift": { "isolation": "none" } }).to_string();
    f.file("shifts/night/runtime/shift-policy.json", &policy);
}

#[test]
fn a_shift_that_made_its_worktree_with_git_has_its_size_and_one_without_only_its_records() {
    const SIZE: usize = 3_000_000;
    let made = Fixture::new("computer-use-own-worktree");
    at_work_in_place(&made);
    git_identity();
    repository(&made.project);
    let add = [
        "worktree",
        "add",
        "-q",
        "-b",
        "own",
        ".nightshift/worktrees/own",
    ];
    git(&made.project, &add);
    made.file("worktrees/own/large.txt", &"x".repeat(SIZE));
    ran(&made, &format!("git {}", add.join(" ")));
    let used = sampled(&made);
    let disk = used["highest"]["disk"].as_u64();
    assert!(disk.is_some_and(|bytes| bytes >= SIZE as u64), "{used}");
    assert_eq!(used["limits"]["recordsOnly"], false);

    let none = Fixture::new("computer-use-no-worktree");
    at_work_in_place(&none);
    ran(&none, "ls");
    assert_eq!(sampled(&none)["limits"]["recordsOnly"], true);
}

#[test]
fn a_tool_call_has_what_the_shift_uses_recorded_when_no_watchman_does() {
    let f = Fixture::new("computer-use");
    let session = std::process::id().to_string();
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", &list("night"));
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!(
            "s1\n\n{session}\n{}\nclaude\n",
            nightshift_application::system::process::start_time(&session)
        ),
    );
    let (out, err, code) = native_hook(
        &f,
        &HookCall {
            host: "claude",
            hook: "pulse",
            payload: r#"{"session_id":"s1","tool_name":"Bash","tool_input":{"command":"ls"}}"#,
            env: &|project| vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())],
        },
    );
    assert_eq!(code, 0, "{out}{err}");

    let used = sampled(&f);
    assert_eq!(used["recording"], true);
    assert!(
        used["highest"]["memory"].as_u64().is_some_and(|m| m > 0),
        "{used}"
    );
    assert!(used["highest"]["processor"].is_number(), "{used}");
    assert!(
        used["highest"]["disk"].as_u64().is_some_and(|d| d > 0),
        "{used}"
    );
    assert!(ns(&f, &["status"]).contains("computer use"));
}
