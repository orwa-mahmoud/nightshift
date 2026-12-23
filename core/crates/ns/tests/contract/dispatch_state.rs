//! A workspace a newer release wrote: writing verbs leave it exactly as it is and say to upgrade,
//! reading verbs and the stop-work order still work.

use std::process::Command;

use crate::support::{execute, files_under, spelled, Fixture};

const PLAN: &str = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";

/// A project on the layout this release writes.
fn current(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file(
        "state-version",
        &format!("{}\n", nightshift_domain::layout::LAYOUT_VERSION),
    );
    f
}

fn dispatch(f: &Fixture, args: &[&str]) -> (String, String, i32) {
    dispatch_with(f, args, &[])
}

fn dispatch_with(f: &Fixture, args: &[&str], env: &[(&str, &str)]) -> (String, String, i32) {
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
        .env_remove("CURSOR_PROJECT_DIR")
        .envs(env.iter().copied());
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
    let f = current("current-state");
    let (out, err, code) = dispatch(&f, &["plan-new", "--name", "Another"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("wrote "), "{out}{err}");
}

/// A command run in one project for another names the one it wrote to.
#[test]
fn a_command_names_the_project_it_acts_on() {
    let (f, other) = (current("stands-in"), current("named"));
    let named = other.project.to_string_lossy();

    let (out, err, code) = dispatch(&f, &["plan-new", "--name", "Lamps", "--project", &named]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        out.lines().next(),
        Some(&*spelled(&format!("workspace {named}")))
    );
    assert!(other.project.join(".nightshift/plans/lamps").is_dir());
    assert!(!f.project.join(".nightshift/plans").exists());
}

/// A start where nothing can be written in the temporary folder says so, and blames no rule.
#[cfg(unix)]
#[test]
fn a_start_with_no_temporary_folder_names_the_folder() {
    let f = current("no-temp");
    let template =
        include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
    f.file("rules.json", template);
    f.file("runtime/work-mode", "artifact\n");
    let start = ["start-preflight", "--host", "claude"];

    let (out, _, _) = dispatch(&f, &start);
    assert!(out.contains("ok rules readable"), "{out}");
    let (out, _, _) = dispatch_with(&f, &start, &[("TMPDIR", "/nonexistent")]);
    assert!(
        out.contains("nothing can be written in /nonexistent"),
        "{out}"
    );
    assert!(!out.contains("accepted shape"), "{out}");
}
