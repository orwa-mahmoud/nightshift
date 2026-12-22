//! What a shift uses of the computer: on a shift no watchman watches, its own tool calls have it
//! recorded beside the work, and `ns computer-use` and `ns status` tell it.

use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::support::{native_hook, run, Fixture, HookCall};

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

#[test]
fn a_tool_call_has_what_the_shift_uses_recorded_when_no_watchman_does() {
    let f = Fixture::new("computer-use");
    let session = std::process::id().to_string();
    f.file("state-version", "4\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!(
            "s1\n\n{session}\n{}\nclaude\n",
            nightshift_infra::process::start_time(&session)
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

    let from = Instant::now();
    let used = loop {
        let told = ns(&f, &["computer-use", "--json"]);
        let used: Value = serde_json::from_str(&told).expect("the answer is JSON");
        if used["now"].is_object() {
            break used;
        }
        assert!(from.elapsed() < SOON, "no sample came: {used}");
        std::thread::sleep(Duration::from_millis(250));
    };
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
