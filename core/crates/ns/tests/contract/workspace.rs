//! A folder of independent repositories: Setup's verbs offer them and record the ones chosen,
//! Start's preflight reads the choice back and says what is wrong with it, Doctor explains a folder
//! whose choice is open or looks mistaken, and no shift starts across them.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::support::{execute, spelled, symlink, without_worker_marks, Fixture};

fn ns(f: &Fixture, args: &[&str]) -> (String, i32) {
    let home = f.project.join(".home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(args)
        .current_dir(&f.project)
        .env("HOME", &home)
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
    let (out, err, code) = execute(command, None);
    (spelled(&format!("{out}{err}")), code)
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .expect("git runs")
        .success();
    assert!(ok, "git {args:?} in {}", dir.display());
}

fn repository(dir: &Path) {
    fs::create_dir_all(dir).expect("the folder is created");
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["commit", "-q", "--allow-empty", "-m", "first"]);
}

/// Two repositories to work on, an unrelated checkout, and a notes folder under no Git.
fn workspace(name: &str) -> (Fixture, String) {
    let f = Fixture::new(name);
    for dir in ["api", "web app", "unrelated"] {
        repository(&f.project.join(dir));
    }
    fs::create_dir_all(f.project.join("notes")).expect("the notes folder");
    fs::write(f.project.join("notes/private.md"), "mine\n").expect("a note");
    f.file("state-version", "4\n");
    let at = f.project.display().to_string();
    (f, at)
}

fn chosen(f: &Fixture, at: &str) {
    let (said, code) = ns(
        f,
        &[
            "work-target",
            "--project",
            at,
            "--mode",
            "workspace",
            "--repository",
            "api",
            "--repository",
            "web=web app",
        ],
    );
    assert_eq!(code, 0, "{said}");
}

fn preflight(f: &Fixture, at: &str) -> (String, i32) {
    ns(
        f,
        &[
            "start-preflight",
            "--project",
            at,
            "--host",
            "claude",
            "--dry-run",
        ],
    )
}

#[test]
fn setup_offers_every_repository_and_records_only_the_chosen_ones() {
    let (f, at) = workspace("workspace-setup");
    fs::remove_dir_all(f.project.join(".nightshift")).expect("no state yet");
    let (offer, code) = ns(&f, &["work-mode", "--project", &at]);
    assert_eq!(
        (offer.as_str(), code),
        (
            "workspace\nrepository=api api\nrepository=unrelated unrelated\nrepository=web-app web app\n",
            0
        )
    );
    // With no choice nothing is written, and the owner is told what there is to choose from.
    let (said, code) = ns(&f, &["setup-project", "--project", &at]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("api, unrelated, web app"), "{said}");
    assert!(!f.project.join(".nightshift").exists());

    let (said, code) = ns(
        &f,
        &[
            "setup-project",
            "--project",
            &at,
            "--repository",
            "api",
            "--repository",
            "web=web app",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let (status, _) = ns(&f, &["status", "--project", &at]);
    assert!(status.contains("work mode workspace\n"), "{status}");
    assert!(status.contains("\nrepositories api, web\n"), "{status}");
    let (doctor, _) = ns(&f, &["doctor", "--project", &at]);
    assert!(doctor.contains("repositories api, web\n"), "{doctor}");
    // Neither the notes nor any checkout is touched by being chosen or left out.
    for dir in ["api", "web app", "unrelated"] {
        let left = fs::read_dir(f.project.join(dir)).expect("read").count();
        assert_eq!(left, 1, "{dir} holds only .git");
    }
}

#[test]
fn a_choice_that_cannot_be_worked_on_is_refused_and_the_recorded_one_stays() {
    let (f, at) = workspace("workspace-refused");
    chosen(&f, &at);
    let outside = Fixture::new("workspace-outside");
    repository(&outside.project.join("code"));
    symlink(&outside.project.join("code"), &f.project.join("linked"));
    let copy = f.project.join("api-copy").display().to_string();
    git(
        &f.project.join("api"),
        &["worktree", "add", "-q", "-b", "side", &copy],
    );
    let record = f.project.join(".nightshift").join("runtime/work-target");
    let before = fs::read_to_string(&record).expect("the record");
    for (given, why) in [
        (&["gone"][..], "is not there"),
        (&["notes"], "is not the top folder of a Git repository"),
        (&["linked"], "leads out of the workspace"),
        (&["x=api", "X=unrelated"], "are both named"),
        (&["api", "api-copy"], "are the same repository"),
        (&["api", "again=api"], "are the same repository"),
        (&[], "no repository is chosen"),
    ] {
        let mut args = vec!["work-target", "--project", &at, "--mode", "workspace"];
        args.extend(given.iter().flat_map(|one| ["--repository", one]));
        let (said, code) = ns(&f, &args);
        assert_eq!(code, 1, "{given:?}: {said}");
        assert!(said.contains(why), "{given:?}: {said}");
    }
    assert_eq!(fs::read_to_string(&record).expect("the record"), before);
    // A linked worktree of a repository is not offered beside it.
    let (offer, _) = ns(&f, &["work-mode", "--project", &at]);
    assert!(!offer.contains("api-copy"), "{offer}");
}

#[test]
fn preflight_reads_the_choice_back_and_no_shift_starts_across_it() {
    let (f, at) = workspace("workspace-preflight");
    chosen(&f, &at);
    let list = |line: &str| {
        format!("# Punch List — Both\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Verify: look.\n{line}")
    };
    f.file(
        "shifts/both/punch-list.md",
        &list("  - Repositories: web\n"),
    );
    let refusals = |said: &str| -> Vec<String> {
        said.lines()
            .filter(|l| l.starts_with("refuse "))
            .map(str::to_owned)
            .collect()
    };
    let (said, code) = preflight(&f, &at);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("ok repositories api, web\n"), "{said}");
    // The choice is sound, so the one thing in the way is that such a shift does not start.
    assert_eq!(refusals(&said).len(), 1, "{said}");

    f.file(
        "shifts/both/punch-list.md",
        &list("  - Repositories: shop\n"),
    );
    let (said, _) = preflight(&f, &at);
    assert!(said.contains("refuse repositories item 1: "), "{said}");
    assert!(said.contains("shop"), "{said}");

    fs::rename(f.project.join("web app"), f.project.join("site")).expect("moved");
    let (said, _) = preflight(&f, &at);
    assert!(said.contains("refuse repositories web: "), "{said}");
    let (doctor, _) = ns(&f, &["doctor", "--project", &at]);
    assert!(doctor.contains("web: "), "{doctor}");
    fs::rename(f.project.join("site"), f.project.join("web app")).expect("back");

    // Started from a plan, it is refused before the plan moves.
    f.file(
        "plans/later/punch-list.md",
        &list("").replace("Both", "Later"),
    );
    let (said, code) = ns(
        &f,
        &[
            "start-shift",
            "--project",
            &at,
            "--plan",
            "later",
            "--host",
            "claude",
        ],
    );
    assert_eq!(code, 1, "{said}");
    assert_eq!(said.trim_end().lines().count(), 1, "{said}");
    assert!(said.starts_with("refuse work-mode workspace"), "{said}");
    let state = f.project.join(".nightshift");
    assert!(state.join("plans/later/punch-list.md").is_file());
    assert!(!state.join("shifts/later").exists());
}

#[test]
fn a_workspace_moved_whole_keeps_its_choice() {
    let (f, at) = workspace("workspace-moved");
    chosen(&f, &at);
    let holder = Fixture::new("workspace-new-home");
    let moved = holder.project.join("moved");
    fs::rename(&f.project, &moved).expect("moved");
    let (doctor, _) = ns(&holder, &["doctor", "--project", &moved.to_string_lossy()]);
    assert!(doctor.contains("repositories api, web\n"), "{doctor}");
}

#[test]
fn doctor_explains_an_open_choice_and_an_artifact_folder_of_repositories() {
    let (f, at) = workspace("workspace-doctor");
    f.file("runtime/work-mode", "repository\n");
    let (said, _) = ns(&f, &["doctor", "--project", &at]);
    assert!(said.contains("work target is ambiguous"), "{said}");
    assert!(said.contains("api, unrelated, web app"), "{said}");

    let (said, code) = ns(
        &f,
        &[
            "work-target",
            "--project",
            &at,
            "--path",
            &at,
            "--mode",
            "artifact",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let (said, _) = ns(&f, &["doctor", "--project", &at]);
    assert!(
        said.contains("work mode is artifact and this folder holds"),
        "{said}"
    );
    let mode = fs::read_to_string(f.project.join(".nightshift/runtime/work-mode")).expect("mode");
    assert_eq!(mode, "artifact\n");

    // A folder of files chosen inside it is the owner's plain choice, and is not questioned.
    let notes = f.project.join("notes").display().to_string();
    ns(
        &f,
        &[
            "work-target",
            "--project",
            &at,
            "--path",
            &notes,
            "--mode",
            "artifact",
        ],
    );
    let (said, _) = ns(&f, &["doctor", "--project", &at]);
    assert!(!said.contains("work mode is artifact and"), "{said}");
}
