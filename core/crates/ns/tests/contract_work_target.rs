//! `ns work-target` records the same work target, mode and link as the shell runtime, and refuses
//! the same targets with the same words.

mod support;

use std::path::Path;
use std::process::Command;

use support::{compare_writes, Fixture};

fn git_init(dir: &Path) {
    std::fs::create_dir_all(dir).expect("the folder is created");
    Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir)
        .status()
        .expect("git runs");
}

fn with(project: &Path, rest: &[&str]) -> Vec<String> {
    let mut args = vec![
        "--project".to_owned(),
        project.to_string_lossy().into_owned(),
    ];
    args.extend(rest.iter().map(|s| (*s).to_owned()));
    args
}

#[test]
fn work_target_matches_the_shell_runtime() {
    let repo_in_project = |f: &Fixture| git_init(&f.project);
    let code_child = |f: &Fixture| git_init(&f.project.join("code"));
    let plain = |_: &Fixture| {};

    compare_writes("work-target", "repo", repo_in_project, |p| {
        with(p, &["--path", &p.to_string_lossy()])
    });
    compare_writes("work-target", "child", code_child, |p| {
        with(p, &["--path", &p.join("code").to_string_lossy()])
    });
    compare_writes("work-target", "artifact", plain, |p| {
        with(p, &["--path", &p.to_string_lossy(), "--mode", "artifact"])
    });
    compare_writes("work-target", "not-a-repo", plain, |p| {
        with(p, &["--path", &p.to_string_lossy()])
    });
    compare_writes("work-target", "missing", plain, |p| {
        with(
            p,
            &[
                "--path",
                &p.join("gone").to_string_lossy(),
                "--mode",
                "artifact",
            ],
        )
    });
    compare_writes("work-target", "scratch", plain, |p| {
        with(p, &["--path", "/workspace/scratch/x"])
    });
    compare_writes("work-target", "bad-mode", plain, |p| {
        with(p, &["--path", "x", "--mode", "odd"])
    });
    compare_writes("work-target", "no-path", plain, |p| with(p, &[]));
    compare_writes("work-target", "no-project", plain, |_| {
        vec!["--path".into(), "x".into()]
    });
    compare_writes("work-target", "help", plain, |_| vec!["--help".into()]);
}
