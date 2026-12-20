//! The commands of the guides in a plain terminal: no agent is around, and no variable says which
//! agent installed the copy.

#![cfg(unix)]

use std::process::Command;

use crate::app_start::{Person, CLAUDE_COPY};

/// What `ns <args>` of the copy Claude Code installed says, and its exit status.
fn ns(p: &Person, around: Option<(&str, &str)>, args: &[&str]) -> (String, i32) {
    let out = Command::new(p.home.join(CLAUDE_COPY).join("runtime/ns"))
        .args(args)
        .env_clear()
        .env("PATH", crate::support::system_path(&p.home.join("cli")))
        .env("HOME", &p.home)
        .env("XDG_CONFIG_HOME", p.home.join("config"))
        .envs(around)
        .current_dir(&p.f.project)
        .output()
        .expect("ns runs");
    (
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn the_guides_commands_run_as_written_with_no_agent_around() {
    let p = Person::new("terminal", &[CLAUDE_COPY]);
    for args in [
        &["migrate-state"][..],
        &["start-shift", "--plan", "Night Work", "--host", "claude"],
        &["start-shift", "--shift", "night-work", "--host", "claude"],
        &["status"],
        &["stop-shift"],
    ] {
        let (said, code) = ns(&p, None, args);
        assert_eq!(code, 0, "{args:?}: {said}");
    }
    // These have nothing to do here, and say that.
    for args in [
        &["extend", "--hours", "2"][..],
        &["archive-receipts", "--shift", "night-work"],
    ] {
        let (said, _) = ns(&p, None, args);
        assert!(!said.contains("refuse ownership"), "{args:?}: {said}");
    }
    let (said, code) = ns(&p, Some(("CODEX_THREAD_ID", "t1")), &["stop-shift"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("refuse ownership"), "{said}");
}
