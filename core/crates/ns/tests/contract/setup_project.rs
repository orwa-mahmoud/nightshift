//! `ns setup-project` sets a project up with every default in one step, by the same verbs Setup
//! runs, and `ns experience` keeps how the person wants to use Nightshift, asked once.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::support::{execute, spelled, without_worker_marks, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn ns(home: &Path, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(args)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("APPDATA", home.join(".config"))
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    without_worker_marks(&mut command);
    execute(command, None)
}

/// A folder that is a Git repository and holds no Nightshift state.
fn repository(name: &str) -> Fixture {
    let f = Fixture::new(name);
    fs::remove_dir_all(f.project.join(".nightshift")).expect("no state yet");
    let ok = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(&f.project)
        .status()
        .expect("git")
        .success();
    assert!(ok);
    f
}

fn rules(f: &Fixture) -> serde_json::Value {
    let text =
        fs::read_to_string(f.project.join(".nightshift/rules.json")).expect("the rules file");
    serde_json::from_str(&text).expect("the rules file is JSON")
}

#[test]
fn a_project_is_set_up_with_every_default_and_a_second_run_keeps_what_is_there() {
    let f = repository("setup-defaults");
    let home = f.project.join(".home");
    let at = f.project.display().to_string();
    let (out, err, code) = ns(&home, &["setup-project", "--project", &at]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("wrote rules.json"), "{out}");
    assert!(
        spelled(out.trim_end()).ends_with(&format!("ok setup {}", spelled(&at))),
        "{out}"
    );
    let state = f.project.join(".nightshift");
    assert!(state.join("state-version").is_file());
    // The rules file is the shipped template, with the composition defaults stored in it.
    let kept = rules(&f);
    let shipped: serde_json::Value = serde_json::from_str(TEMPLATE).expect("the template");
    assert_eq!(kept["watchMinutes"], shipped["watchMinutes"]);
    assert_eq!(kept["shift"]["isolation"], "none");
    assert_eq!(kept["shift"]["verificationProfile"], "fast");
    assert_eq!(kept["shift"]["execution"], "run-direct");
    assert_eq!(kept["shift"]["toolingPolicy"], "auto-add");
    // The project is one Doctor reads, on the person's list, with its work recorded as a repository.
    let (doctor, _, _) = ns(&home, &["doctor", "--project", &at]);
    assert!(doctor.contains("work mode repository"), "{doctor}");
    assert!(doctor.contains("rules.json is a JSON object"), "{doctor}");
    let listed =
        fs::read_to_string(home.join(".config/nightshift/projects.md")).expect("the project list");
    assert!(listed.contains(&at), "{listed}");

    // The owner's own edit survives a second run, which stores the choices named.
    let edited = fs::read_to_string(state.join("rules.json"))
        .expect("the rules")
        .replace("\"watchMinutes\": 10", "\"watchMinutes\": 3");
    fs::write(state.join("rules.json"), edited).expect("an edit");
    let (again, err, code) = ns(
        &home,
        &[
            "setup-project",
            "--project",
            &at,
            "--execution",
            "review-first",
            "--hours",
            "6",
        ],
    );
    assert_eq!(code, 0, "{again}{err}");
    assert!(again.contains("kept rules.json"), "{again}");
    let now = rules(&f);
    assert_eq!(
        (
            &now["watchMinutes"],
            &now["shift"]["execution"],
            &now["shift"]["hours"]
        ),
        (
            &serde_json::json!(3),
            &serde_json::json!("review-first"),
            &serde_json::json!(6)
        )
    );
}

#[test]
fn merged_worktrees_are_kept_when_setup_is_told_so() {
    let f = repository("setup-keeps-worktrees");
    let at = f.project.display().to_string();
    let choose = |value| {
        ns(
            &f.project,
            &[
                "setup-project",
                "--project",
                &at,
                "--autoRemoveMergedWorktrees",
                value,
            ],
        )
    };
    let (out, err, code) = choose("no");
    assert_eq!(code, 0, "{out}{err}");
    let site = nightshift_application::project::site::Site::open(&f.project, None)
        .expect("the site opens");
    assert_eq!(
        nightshift_application::checkout::worktree_cleanup::enabled(&site),
        Ok(false)
    );
    let (_, err, code) = choose("maybe");
    assert_eq!(code, 1, "{err}");
}

#[test]
fn a_shift_worktree_is_turned_on_at_setup_and_a_notes_folder_keeps_its_own_tools() {
    let f = repository("setup-worktree");
    let home = f.project.join(".home");
    let at = f.project.display().to_string();
    let (out, err, code) = ns(
        &home,
        &[
            "setup-project",
            "--project",
            &at,
            "--worktree",
            "yes",
            "--verificationProfile",
            "strict",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let kept = rules(&f);
    assert_eq!(
        (
            &kept["shift"]["isolation"],
            &kept["shift"]["verificationProfile"]
        ),
        (&serde_json::json!("worktree"), &serde_json::json!("strict"))
    );

    // A folder that holds notes and no repository is set up for files, with nothing to install.
    let notes = Fixture::new("setup-notes");
    fs::remove_dir_all(notes.project.join(".nightshift")).expect("no state yet");
    let at = notes.project.display().to_string();
    let (out, err, code) = ns(
        &home,
        &[
            "setup-project",
            "--project",
            &at,
            "--toolingPolicy",
            "auto-add",
            "--verificationProfile",
            "strict",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let kept = rules(&notes);
    assert_eq!(
        (
            &kept["shift"]["toolingPolicy"],
            &kept["shift"]["verificationProfile"]
        ),
        (
            &serde_json::json!("existing-tools"),
            &serde_json::json!("fast")
        )
    );
    let (doctor, _, _) = ns(&home, &["doctor", "--project", &at]);
    assert!(doctor.contains("work mode artifact"), "{doctor}");

    let (_, err, code) = ns(
        &home,
        &["setup-project", "--project", &at, "--worktree", "maybe"],
    );
    assert_eq!(code, 1, "{err}");
}

#[test]
fn the_way_to_use_nightshift_is_asked_once_and_changed_any_time() {
    let f = Fixture::new("experience");
    let home = f.project.join(".home");
    assert_eq!(ns(&home, &["experience"]).0, "experience unset\n");
    for choice in ["later", "plugin", "app"] {
        let (out, err, code) = ns(&home, &["experience", choice]);
        assert_eq!(
            (out.as_str(), code),
            (format!("experience {choice}\n").as_str(), 0),
            "{err}"
        );
        assert_eq!(
            ns(&home, &["experience"]).0,
            format!("experience {choice}\n")
        );
    }
    // It is the person's, not a project's: the same answer from anywhere.
    let (out, _, code) = ns(
        &home,
        &["experience", "--project", &f.project.display().to_string()],
    );
    assert_eq!((out.as_str(), code), ("experience app\n", 0));
    let (_, err, code) = ns(&home, &["experience", "sometimes"]);
    assert_eq!(code, 1, "{err}");
    assert_eq!(ns(&home, &["experience"]).0, "experience app\n");
}
