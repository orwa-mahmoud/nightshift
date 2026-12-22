//! A workspace a newer release wrote: writing verbs leave it exactly as it is and say to upgrade,
//! reading verbs and the stop-work order still work.

use std::process::Command;

use crate::support::{execute, files_under, Fixture};

const PLAN: &str = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";

fn dispatch(f: &Fixture, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("dispatch")
        .args(args)
        .current_dir(&f.project)
        .env("HOME", &f.project)
        .env("XDG_CONFIG_HOME", f.project.join(".config"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("NIGHTSHIFT_WORKSPACE")
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CURSOR_PROJECT_DIR");
    execute(command, None)
}

fn state(f: &Fixture) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    files_under(&[f.project.join(".nightshift")], &|_| true)
        .into_iter()
        .map(|p| {
            let bytes = std::fs::read(&p).expect("a state file reads");
            (p, bytes)
        })
        .collect()
}

#[test]
fn newer_state_is_read_and_stopped_but_never_written() {
    let f = Fixture::new("newer-state");
    f.file("state-version", "999\n");
    f.file("plans/night-work/punch-list.md", PLAN);
    f.file("shifts/night/punch-list.md", PLAN);
    let before = state(&f);

    for writing in [
        vec!["start-shift", "--plan", "night-work", "--host", "claude"],
        vec!["plan-new", "--name", "Another"],
        vec!["scaffold"],
        vec!["send-message", "--shift", "night", "--text", "hello"],
        vec!["pages"],
    ] {
        let (out, err, code) = dispatch(&f, &writing);
        assert_eq!(code, 2, "{writing:?}: {out}{err}");
        assert!(
            out.contains("refuse state-version") && out.contains("Upgrade Nightshift"),
            "{writing:?}: {out}{err}"
        );
        assert_eq!(state(&f), before, "{writing:?} wrote to newer state");
    }

    let (out, err, code) = dispatch(&f, &["path", "punch-list"]);
    assert_eq!(code, 0, "{out}{err}");

    let (out, err, code) = dispatch(&f, &["stop-shift", "--shift", "night"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        f.project.join(".nightshift/shifts/night/STOP").is_file(),
        "the stop-work order is written: {out}{err}"
    );
}

#[test]
fn current_state_is_written_as_before() {
    let f = Fixture::new("current-state");
    f.file(
        "state-version",
        &format!("{}\n", nightshift_domain::layout::LAYOUT_VERSION),
    );
    let (out, err, code) = dispatch(&f, &["plan-new", "--name", "Another"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("wrote "), "{out}{err}");
}

/// A command run in one project for another names the one it wrote to.
#[test]
fn a_command_names_the_project_it_acts_on() {
    let (f, other) = (Fixture::new("stands-in"), Fixture::new("named"));
    let current = format!("{}\n", nightshift_domain::layout::LAYOUT_VERSION);
    f.file("state-version", &current);
    other.file("state-version", &current);
    let named = other.project.to_string_lossy();

    let (out, err, code) = dispatch(&f, &["plan-new", "--name", "Lamps", "--project", &named]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.lines().next(), Some(&*format!("workspace {named}")));
    assert!(other.project.join(".nightshift/plans/lamps").is_dir());
    assert!(!f.project.join(".nightshift/plans").exists());
}
