//! What projects, conversations and shifts that are over leave behind goes by itself; what a person
//! wrote, and what a shift may still need, stays.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use crate::reading::git;
use crate::support::{run, Fixture};

const DAY: Duration = Duration::from_hours(24);

/// Runs `ns clear-leftovers` as the person whose home is the fixture's: what it says.
fn clear(f: &Fixture) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("clear-leftovers")
        .env_remove("XDG_DATA_HOME")
        .env_remove("LOCALAPPDATA");
    let (out, err, code) = run(command, f, None);
    assert_eq!(code, 0, "{out}{err}");
    out + &err
}

fn put(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().expect("a folder")).expect("the folder is made");
    fs::write(file, text).expect("it is written");
}

/// Says that everything in `folder`, or that file, was last written `ago`.
fn age(path: &Path, ago: Duration) {
    if path.is_dir() {
        for entry in fs::read_dir(path).expect("it is read") {
            age(&entry.expect("an entry").path(), ago);
        }
    }
    fs::File::open(path)
        .and_then(|open| open.set_modified(SystemTime::now() - ago))
        .expect("its time is set");
}

/// Puts the fixture on the person's list.
fn list(f: &Fixture) {
    let project = f.project.display();
    put(
        &f.project.join(".home/.config/nightshift/projects.md"),
        &format!("{project}\n"),
    );
}

fn data(f: &Fixture, rel: &str) -> PathBuf {
    f.project.join(".home/.local/share/nightshift").join(rel)
}

fn index_of(f: &Fixture, project: &Path) -> PathBuf {
    let id = nightshift_domain::project::id(&project.display().to_string());
    data(f, &format!("index/{id}.db"))
}

/// A shift whose only item is ticked or open, with a worktree of its own that was built in `built` ago
/// and holds a change nobody committed.
fn worked(f: &Fixture, shift: &str, mark: char, built: Duration) -> PathBuf {
    let wt = f.project.join(".nightshift/worktrees").join(shift);
    let at = wt.display().to_string();
    git(
        &f.project,
        &["worktree", "add", "-q", "-b", shift, &at, "main"],
    );
    f.file(
        &format!("shifts/{shift}/punch-list.md"),
        &format!(
            "# Punch List — {shift}\n\n## Items\n\n- [{mark}] **1. One.** <!-- id: aa11 -->\n"
        ),
    );
    f.file(
        &format!("shifts/{shift}/runtime/shift-worktree"),
        &format!(
            "path={at}\ncheckout={}\nbranch={shift}\n",
            f.project.display()
        ),
    );
    for file in ["target/debug/app", "target/evidence/shot.png", "draft.txt"] {
        put(&wt.join(file), "text\n");
    }
    age(&wt.join("target"), built);
    wt
}

fn repository(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    list(&f);
    put(&f.project.join("Cargo.toml"), "[package]\nname = \"n\"\n");
    put(
        &f.project.join(".gitignore"),
        "target/\n.nightshift/\n.home/\n",
    );
    git(&f.project, &["init", "-q", "-b", "main"]);
    git(&f.project, &["add", "."]);
    git(&f.project, &["commit", "-q", "-m", "first"]);
    f
}

#[test]
fn the_index_of_a_project_that_is_not_listed_goes_and_a_listed_ones_stays() {
    let f = Fixture::new("leftovers-index");
    list(&f);
    let (own, gone) = (
        index_of(&f, &f.project),
        index_of(&f, Path::new("/no/longer/there")),
    );
    for file in [&own, &gone] {
        put(file, "");
        put(&file.with_extension("lock"), "");
    }
    let said = clear(&f);
    assert!(own.is_file() && own.with_extension("lock").is_file());
    assert!(
        !gone.exists() && !gone.with_extension("lock").exists(),
        "{said}"
    );
    assert!(
        said.contains("ok cleared record indexes nothing uses: 1"),
        "{said}"
    );
}

#[test]
fn a_conversation_is_forgotten_a_week_after_its_transcript_went() {
    let f = Fixture::new("leftovers-sessions");
    let there = f.project.join("there.jsonl");
    put(&there, "{}\n");
    let gone = f.project.join("gone.jsonl");
    for (name, text, days) in [
        ("over", gone.display().to_string(), 8),
        ("just-over", gone.display().to_string(), 6),
        ("kept", there.display().to_string(), 8),
        ("over.streak", "3".to_owned(), 8),
        ("kept.streak", "3".to_owned(), 1),
    ] {
        let file = data(&f, "sessions").join(name);
        put(&file, &text);
        age(&file, DAY * days);
    }
    clear(&f);
    let mut left: Vec<String> = fs::read_dir(data(&f, "sessions"))
        .expect("the folder")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    left.sort();
    assert_eq!(left, ["just-over", "kept", "kept.streak"]);
}

#[test]
fn old_build_output_of_a_shift_that_is_over_goes_and_what_a_person_wrote_stays() {
    let f = repository("leftovers-build");
    let over = worked(&f, "over", 'x', DAY * 2);
    let lately = worked(&f, "lately", 'x', DAY / 2);
    let open = worked(&f, "open", ' ', DAY * 2);
    // Another shift that is not over worked in the same worktree.
    let shared = worked(&f, "shared", 'x', DAY * 2);
    f.file(
        "shifts/open/runtime/session-worktrees/shared",
        &format!(
            "path={}\ncheckout={}\n",
            shared.display(),
            f.project.display()
        ),
    );

    let said = clear(&f);

    assert!(!over.join("target/debug").exists(), "{said}");
    assert!(
        said.contains("ok cleared the build output in ") && said.contains("which gave back"),
        "{said}"
    );
    for wt in [&over, &lately, &open, &shared] {
        assert!(wt.join("draft.txt").is_file(), "{said}");
        assert!(wt.join("target/evidence/shot.png").is_file(), "{said}");
    }
    for wt in [&lately, &open, &shared] {
        assert!(wt.join("target/debug/app").is_file(), "{said}");
    }
}

#[test]
fn nothing_is_cleared_in_worktrees_when_the_owner_keeps_them() {
    let f = repository("leftovers-off");
    f.file(
        "rules.json",
        "{\"schemaVersion\": 1, \"shift\": {\"autoRemoveMergedWorktrees\": false}}\n",
    );
    let over = worked(&f, "over", 'x', DAY * 2);
    let said = clear(&f);
    assert!(over.join("target/debug/app").is_file(), "{said}");
}
