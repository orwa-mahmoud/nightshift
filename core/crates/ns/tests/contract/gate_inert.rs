//! The clock-out gate holds only the shift it belongs to: a project with no punch list is left
//! alone, and of two projects the one with open work is held while the finished one stops.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::support::Fixture;

fn plugin() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift")
}

/// An armed single-shift project bound to conversation `s1`, with `list` as its punch list.
fn armed(name: &str, list: Option<&str>) -> Fixture {
    let f = Fixture::new(name);
    if let Some(list) = list {
        f.file("punch-list.md", list);
    }
    f.file(".shift-armed", "");
    f.file(".shift-session", "s1\n\n\n\nclaude\n");
    f
}

/// The gate's reply to conversation `s1` stopping in `f`.
fn stop(f: &Fixture) -> String {
    let mut gate = Command::new(env!("CARGO_BIN_EXE_ns"));
    gate.args(["hook", "claude", "clock-out-gate"])
        .env("CLAUDE_PROJECT_DIR", &f.project)
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin())
        .env("HOME", f.project.join(".home"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .current_dir(&f.project);
    crate::support::without_worker_marks(&mut gate);
    let mut child = gate
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the gate runs");
    std::io::Write::write_all(
        &mut child.stdin.take().expect("stdin is piped"),
        br#"{"hook_event_name":"Stop","session_id":"s1","transcript_path":""}"#,
    )
    .expect("the payload is written");
    String::from_utf8_lossy(&child.wait_with_output().expect("the gate ends").stdout).into_owned()
}

#[test]
fn a_project_with_no_punch_list_is_left_alone() {
    assert_eq!(stop(&armed("gate-no-list", None)), "");
}

#[test]
fn two_projects_are_gated_independently() {
    let open = armed("gate-open", Some("## Items\n- [ ] **1. Open.**\n"));
    let done = armed("gate-done", Some("## Items\n- [x] **1. Done.**\n"));
    // Finished: its ticked item's receipt holds what the worker wrote.
    done.file(
        "receipts/1-done.md",
        "# 1. Done.\n\nShipped the one item.\n",
    );
    assert!(
        stop(&open).contains("\"decision\":\"block\""),
        "open work holds the stop"
    );
    let reply = stop(&done);
    assert!(
        !reply.contains("\"decision\":\"block\""),
        "a finished list is released: {reply}"
    );
}
