//! `ns work-mode` offers the same mode as the shell runtime for a repository, a folder holding
//! one, a plain folder and a missing folder.

use std::process::Command;

use crate::support::{compare, execute, Fixture};

#[test]
fn work_mode_matches_the_shell_runtime() {
    let plain = Fixture::new("plain");
    let repo = Fixture::new("repo");
    Command::new("git")
        .args(["init", "-q"])
        .current_dir(&repo.project)
        .status()
        .expect("git runs");
    let holder = Fixture::new("holder");
    let child = holder.project.join("code");
    std::fs::create_dir_all(&child).expect("the child folder is created");
    Command::new("git")
        .args(["init", "-q"])
        .current_dir(&child)
        .status()
        .expect("git runs");

    for fixture in [&plain, &repo, &holder] {
        let dir = fixture.project.to_string_lossy().into_owned();
        let missing = format!("{dir}/no-such-folder");
        for args in [
            vec!["--project", dir.as_str()],
            vec!["--project", missing.as_str()],
            vec!["--project", "/workspace/scratch/x"],
            vec![],
            vec!["--project"],
            vec!["--bogus"],
            vec!["--help"],
        ] {
            compare("work-mode", fixture, None, &args);
        }
    }
}

#[test]
fn a_repository_of_another_user_is_not_taken_for_a_folder_of_notes() {
    let repo = Fixture::new("not-ours");
    let made = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&repo.project)
        .status()
        .expect("git runs");
    assert!(made.success());
    let mut offer = Command::new(env!("CARGO_BIN_EXE_ns"));
    offer
        .args(["work-mode", "--project"])
        .arg(&repo.project)
        // Git's own way to act as if the files were another user's.
        .env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");
    let (out, err, code) = execute(offer, None);
    assert_eq!((out.as_str(), code), ("", 1), "{err}");
    assert!(err.contains("safe.directory"), "{err}");
}
