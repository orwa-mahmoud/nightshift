//! The owner's emergency helpers reach a shift that a recovered worker holds: Stop and Reset
//! through the plugin's own launcher, on this workspace, pass the guard while the recorded
//! conversation's ordinary commands are refused; Purge passes only with its confirmation path; a
//! helper aimed at another workspace, or followed by another command, does not.

use std::process::{Command, Stdio};

use crate::support::{plugin_root, Fixture};

/// A single-shift site whose lease a live recovery process holds, recorded for `shift-session`.
fn recovered() -> Fixture {
    let f = Fixture::new("hardhat-control");
    let me = std::process::id().to_string();
    let start = nightshift_application::system::process::start_time(&me);
    f.file("punch-list.md", "## Items\n- [ ] **1. Open one.**\n");
    f.file(".shift-armed", "");
    f.file(
        ".shift-session",
        &format!("shift-session\n\n{me}\n\nclaude\n"),
    );
    f.file(
        ".shift-lease",
        &format!("shift-session\nclaude\n2\nnonce1\n{me}\n{start}\n"),
    );
    f.file(".watch-reason", "clock-out-failed\n\n");
    f
}

/// Whether the guard refuses `command` from the recorded conversation.
fn refused(f: &Fixture, command: &str) -> bool {
    let payload = serde_json::json!({"session_id": "shift-session", "tool_name": "Bash", "tool_input": {"command": command}}).to_string();
    let mut child = Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(["hook", "claude", "hardhat"])
        .env("CLAUDE_PROJECT_DIR", &f.project)
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env("HOME", f.project.join(".home"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("NIGHTSHIFT_LEASE_NONCE")
        .current_dir(&f.project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the guard runs");
    std::io::Write::write_all(
        &mut child.stdin.take().expect("stdin is piped"),
        payload.as_bytes(),
    )
    .expect("the payload is written");
    let out = child.wait_with_output().expect("the guard ends");
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    out.status.code() == Some(2) || text.contains("BLOCKED") || text.contains("\"deny\"")
}

#[test]
fn the_launcher_runs_the_emergency_helpers_on_this_workspace() {
    let f = recovered();
    let other = Fixture::new("hardhat-control-other");
    let launcher = plugin_root().join("runtime/ns").display().to_string();
    let ws = f.project.display().to_string();
    assert!(
        refused(&f, "echo hi"),
        "the recovered worker holds the shift"
    );
    assert!(
        !refused(&f, &format!("\"{launcher}\" stop-shift")),
        "Stop through the launcher"
    );
    assert!(
        !refused(
            &f,
            &format!("\"{launcher}\" reset-shift --project \"{ws}\"")
        ),
        "Reset on this workspace"
    );
    assert!(
        refused(
            &f,
            &format!("\"{launcher}\" purge-workspace --project \"{ws}\"")
        ),
        "Purge without its confirmation path"
    );
    assert!(
        !refused(
            &f,
            &format!("\"{launcher}\" purge-workspace --project \"{ws}\" --confirm-path \"{ws}\"")
        ),
        "Purge with it"
    );
    assert!(
        refused(
            &f,
            &format!(
                "\"{launcher}\" stop-shift --project \"{}\"",
                other.project.display()
            )
        ),
        "Stop aimed at another workspace"
    );
    assert!(
        refused(&f, &format!("\"{launcher}\" stop-shift; echo hi")),
        "a second command after it"
    );
    assert!(
        !refused(&f, &format!("\"{launcher}\" stop-shift --shift night")),
        "Stop of the shift it names, where the project has several"
    );
    let windows = plugin_root().join("runtime/windows/ns.ps1");
    let windows = windows.display();
    assert!(
        !refused(&f, &format!("& \"{windows}\" stop-shift")),
        "Stop as PowerShell calls the launcher"
    );
    assert!(
        refused(
            &f,
            &format!("& \"{windows}\" stop-shift --reason (Remove-Item notes)")
        ),
        "a command PowerShell runs first"
    );
    assert!(
        refused(&f, &format!("\"{launcher}\" status")),
        "another verb"
    );
}
