//! `ns work-mode` offers the same mode as the shell runtime for a repository, a folder holding
//! one, a plain folder and a missing folder.

mod support;

use std::process::Command;

use support::{compare, Fixture};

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
