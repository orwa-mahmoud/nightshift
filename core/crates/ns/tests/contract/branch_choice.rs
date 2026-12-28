//! The branch a shift works on: the owner's name as written, or the one the Coordinator gives it
//! before the first commit, and the same name afterwards in the records, at a resume and in the app.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use crate::app_start::{App, Person, CLAUDE_COPY};
use crate::support::without_conversation_ids;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=Runner", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A person whose project is a repository with the Night Work plan waiting.
fn person(name: &str) -> Person {
    let p = Person::new(name, &[CLAUDE_COPY]);
    p.f.file("runtime/work-mode", "repository\n");
    let project = &p.f.project;
    crate::support::write_record(project.join(".gitignore"), ".nightshift/\nhome/\n")
        .expect("an ignore");
    git(project, &["init", "-q", "-b", "main"]);
    git(project, &["add", ".gitignore"]);
    git(project, &["commit", "-qm", "base"]);
    p
}

fn ns(p: &Person, args: &[&str]) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(args)
        .arg("--project")
        .arg(&p.f.project)
        .env("HOME", &p.home)
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .current_dir(&p.f.project);
    without_conversation_ids(&mut command);
    let out = command.output().expect("ns runs");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

fn start(p: &Person, more: &[&str]) -> (String, i32) {
    let mut args = vec!["start-shift", "--plan", "Night Work", "--host", "claude"];
    args.extend(more);
    ns(p, &args)
}

/// The shift's worktree, and the branch that is checked out in it.
fn worktree(p: &Person) -> (PathBuf, String) {
    let record = p.text("shifts/night-work/runtime/shift-worktree");
    let field = |name: &str| {
        record
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .expect("a field")
            .to_owned()
    };
    let at = PathBuf::from(field("path="));
    let on = git(&at, &["branch", "--show-current"]);
    assert_eq!(field("branch="), on, "the record names the branch");
    (at, on)
}

#[test]
fn the_coordinator_names_the_branch_before_the_first_commit_and_a_resume_keeps_it() {
    let p = person("branch-agent");
    let (said, code) = start(
        &p,
        &["--branch-instruction", "name it after the main\nfeature"],
    );
    assert_eq!(code, 0, "{said}");
    let (at, own) = worktree(&p);
    assert!(own.starts_with("shift/"), "{own}");
    assert!(
        said.contains("\"name it after the main feature\""),
        "{said}"
    );

    let (refused, code) = ns(&p, &["name-branch", "--name", "my new branch"]);
    assert_eq!(code, 1);
    assert!(refused.contains("it has spaces"), "{refused}");
    let (refused, code) = ns(&p, &["name-branch", "--name", "main"]);
    assert_eq!(code, 1, "{refused}");
    assert_eq!(worktree(&p).1, own, "a refused name changes nothing");

    let (named, code) = ns(&p, &["name-branch", "--name", "feat/export"]);
    assert_eq!(code, 0, "{named}");
    assert_eq!(worktree(&p), (at.clone(), "feat/export".to_owned()));
    let branches = git(&p.f.project, &["branch", "--format=%(refname:short)"]);
    assert!(!branches.contains(&own), "{branches}");

    git(&at, &["commit", "-q", "--allow-empty", "-m", "work"]);
    let (kept, code) = ns(&p, &["name-branch", "--name", "feat/other"]);
    assert_eq!(code, 1);
    assert!(kept.contains("commits on feat/export"), "{kept}");
    let (again, code) = start(&p, &[]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(worktree(&p), (at, "feat/export".to_owned()));
    assert!(!again.contains("name-branch"), "{again}");
}

#[test]
fn a_branch_left_unnamed_keeps_the_shifts_own_name_and_the_owners_is_used_as_written() {
    let p = person("branch-default");
    assert_eq!(start(&p, &["--branch", ""]).1, 0);
    let (at, own) = worktree(&p);
    git(&at, &["commit", "-q", "--allow-empty", "-m", "work"]);
    assert_eq!(start(&p, &[]).1, 0);
    assert_eq!(worktree(&p), (at, own));

    let p = person("branch-owner");
    let (said, code) = start(&p, &["--branch", "Feature/Night_1.2"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(worktree(&p).1, "Feature/Night_1.2");
    assert!(!said.contains("name-branch"), "{said}");
    let (kept, code) = ns(&p, &["name-branch", "--name", "feat/other"]);
    assert_eq!(code, 1);
    assert!(kept.contains("the owner named it"), "{kept}");
}

#[test]
fn a_branch_that_cannot_be_used_is_refused_before_anything_starts() {
    let p = person("branch-refused");
    git(&p.f.project, &["branch", "topic/one"]);
    for (name, why) in [
        ("my new branch", "it has spaces"),
        ("a..b", "two dots in a row"),
        ("topic", "another branch has that name as a part of its own"),
        (
            "main/x",
            "another branch has that name as a part of its own",
        ),
    ] {
        let (said, code) = start(&p, &["--branch", name]);
        assert_eq!(code, 1, "{name}: {said}");
        assert!(said.contains(why), "{name}: {said}");
        assert!(crate::support::has_record(
            p.state("plans/night-work/punch-list.md")
        ));
        assert!(!p.state("shifts/night-work").exists());
    }
    let both = ["--branch", "x", "--branch-instruction", "y"];
    assert_eq!(start(&p, &both).1, 2);
}

#[test]
fn the_app_checks_a_branch_refuses_a_bad_one_in_words_and_shows_the_one_in_use() {
    let p = person("branch-app");
    let app = App::opened_from(&p, CLAUDE_COPY);
    let shifts = app.shifts();
    let check = shifts.replace("/shifts", "/branch-name");
    let problem = |name: &str| {
        let (status, said) = app.call("GET", &format!("{check}?name={name}"), &Value::Null);
        assert_eq!(status, 200);
        said["problem"].clone()
    };
    assert_eq!(problem("my%20new%20branch")["kind"], "spaces");
    assert_eq!(problem("main%2Fx")["kind"], "clash");
    assert_eq!(problem("feat%2Fexport"), Value::Null);
    assert_eq!(problem(""), Value::Null);

    let ask = |more: Value| {
        let mut body = json!({ "plan": "night-work", "host": "claude", "background": true });
        body.as_object_mut()
            .expect("a body")
            .extend(more.as_object().expect("fields").clone());
        app.call("POST", &shifts, &body)
    };
    let (status, said) = ask(json!({ "branch": "my new branch" }));
    assert_eq!((status, &said["error"]), (400, &json!("invalid-branch")));
    let words = said.to_string();
    assert!(words.contains("it has spaces"), "{words}");
    let (status, said) = ask(json!({ "branch": "x", "branchInstruction": "y" }));
    assert_eq!(
        (status, &said["error"]),
        (400, &json!("invalid-shift-action"))
    );
    assert!(crate::support::has_record(
        p.state("plans/night-work/punch-list.md")
    ));

    let (status, said) =
        ask(json!({ "branch": "", "branchInstruction": "name it after the main feature" }));
    assert_eq!(status, 200, "{said}");
    let shown = || {
        app.call("GET", &format!("{shifts}/night-work"), &Value::Null)
            .1["branch"]
            .clone()
    };
    let own = worktree(&p).1;
    assert_eq!(
        shown(),
        json!({ "name": own, "namedBy": "default", "instruction": "name it after the main feature" })
    );
    let (said, code) = ns(&p, &["name-branch", "--name", "feat/export"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(shown()["name"], "feat/export");
    assert_eq!(shown()["namedBy"], "coordinator");
    let (_, diff) = app.call("GET", &format!("{shifts}/night-work/diff"), &Value::Null);
    assert_eq!(diff["diff"]["branch"], "feat/export", "{diff}");
}

#[test]
fn the_app_shows_the_changes_whatever_a_persons_git_does_to_its_diffs() {
    let p = person("branch-diff");
    let app = App::opened_from(&p, CLAUDE_COPY);
    let (said, code) = start(&p, &[]);
    assert_eq!(code, 0, "{said}");
    let own = worktree(&p).0;
    crate::support::write_record(own.join("تصدير.csv"), "one\n").expect("a file");
    git(&own, &["add", "-A"]);
    git(&own, &["commit", "-qm", "export"]);
    for (setting, value) in [
        ("diff.external", "echo another tool"),
        ("diff.noprefix", "true"),
        ("color.ui", "always"),
    ] {
        git(&own, &["config", setting, value]);
    }
    let at = format!("{}/night-work/diff", app.shifts());
    let (_, said) = app.call("GET", &at, &Value::Null);
    let patch = said["diff"]["patch"].as_str().expect("a patch");
    assert!(patch.contains("\n+++ b/تصدير.csv\n"), "{patch}");
    assert!(patch.ends_with("\n+one\n"), "{patch}");
}

/// Whether the disk the project is on takes `A` and `a` for one name.
fn ignores_case(p: &Person) -> bool {
    p.f.project.join(".git/hEAD").exists()
}

#[test]
fn a_name_that_is_a_branch_in_other_letters_is_that_branch_and_never_checked_out_twice() {
    let p = person("branch-case");
    git(&p.f.project, &["branch", "spare"]);
    git(&p.f.project, &["branch", "free"]);
    // Packed, they are lines of one file, so no file's name answers for them.
    git(&p.f.project, &["pack-refs", "--all"]);
    let side = p.home.join("side");
    git(
        &p.f.project,
        &[
            "worktree",
            "add",
            "-q",
            side.to_str().expect("a path"),
            "spare",
        ],
    );
    let before = git(&p.f.project, &["rev-parse", "main"]);
    if ignores_case(&p) {
        for name in ["Main", "SPARE"] {
            let (said, code) = start(&p, &["--branch", name]);
            assert_eq!(code, 1, "{name}: {said}");
            assert!(said.contains("is checked out in"), "{name}: {said}");
            assert!(crate::support::has_record(
                p.state("plans/night-work/punch-list.md")
            ));
        }
        assert_eq!(start(&p, &["--branch", "main/x"]).1, 1);
        assert_eq!(start(&p, &["--branch", "MAIN/x"]).1, 1);
    }
    let (said, code) = start(&p, &["--branch", "Free"]);
    assert_eq!(code, 0, "{said}");
    let (at, on) = worktree(&p);
    assert_eq!(on, if ignores_case(&p) { "free" } else { "Free" });
    git(&at, &["commit", "-q", "--allow-empty", "-m", "work"]);
    assert_eq!(git(&p.f.project, &["rev-parse", "main"]), before);
    assert_eq!(git(&p.f.project, &["status", "--porcelain"]), "");
}

#[cfg(target_os = "macos")]
#[test]
fn a_name_with_its_accent_written_the_other_way_is_the_same_branch() {
    let p = person("branch-form");
    git(&p.f.project, &["config", "core.precomposeunicode", "false"]);
    git(&p.f.project, &["checkout", "-q", "-b", "caf\u{e9}"]);
    git(&p.f.project, &["pack-refs", "--all"]);
    let (said, code) = start(&p, &["--branch", "cafe\u{301}"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("is checked out in"), "{said}");
}

#[test]
fn a_shift_gets_another_name_by_itself_when_its_own_cannot_stand() {
    let p = person("branch-shift");
    git(&p.f.project, &["branch", "shift"]);
    let (said, code) = start(&p, &[]);
    assert_eq!(code, 0, "{said}");
    let own = worktree(&p).1;
    assert!(
        own.starts_with("shift-") && own.ends_with("-night-work"),
        "{own}"
    );
}

#[test]
fn a_repository_without_a_commit_keeps_the_plan_where_it_waits() {
    let p = Person::new("branch-nothing", &[CLAUDE_COPY]);
    p.f.file("runtime/work-mode", "repository\n");
    git(&p.f.project, &["init", "-q", "-b", "main"]);
    let (said, code) = start(&p, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("has no commit yet"), "{said}");
    assert!(crate::support::has_record(
        p.state("plans/night-work/punch-list.md")
    ));
}

#[test]
fn another_branch_asked_for_on_a_paused_shift_is_taken_or_refused_in_words() {
    let p = person("branch-again");
    assert_eq!(start(&p, &[]).1, 0);
    let (at, own) = worktree(&p);
    let again = |name: &str| {
        ns(
            &p,
            &[
                "start-shift",
                "--shift",
                "night-work",
                "--host",
                "claude",
                "--branch",
                name,
            ],
        )
    };
    let (said, code) = again("main");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(&format!("goes on on {own}")), "{said}");
    let (said, code) = again("feat/mine");
    assert_eq!(code, 0, "{said}");
    assert_eq!(worktree(&p), (at.clone(), "feat/mine".to_owned()));
    let (said, code) = again("feat/mine");
    assert_eq!(code, 0, "{said}");
    let (said, code) = again("feat/other");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("the owner named it feat/mine"), "{said}");
    assert_eq!(worktree(&p), (at, "feat/mine".to_owned()));
    let kept = p.text("shifts/night-work/runtime/branch");
    assert_eq!(kept, "feat/mine\n");
}

#[test]
fn a_branch_renamed_with_git_is_followed_by_the_app_a_resume_and_name_branch() {
    let p = person("branch-by-git");
    let app = App::opened_from(&p, CLAUDE_COPY);
    assert_eq!(start(&p, &[]).1, 0);
    let (at, _) = worktree(&p);
    git(&at, &["branch", "-m", "feat/own"]);
    git(&at, &["commit", "-q", "--allow-empty", "-m", "work"]);
    let shift = format!("{}/night-work", app.shifts());
    let (_, shown) = app.call("GET", &shift, &Value::Null);
    assert_eq!(shown["branch"]["name"], "feat/own");
    let (_, diff) = app.call("GET", &format!("{shift}/diff"), &Value::Null);
    assert_eq!(diff["diff"]["branch"], "feat/own", "{diff}");
    let (said, code) = ns(&p, &["name-branch", "--name", "feat/own"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(worktree(&p), (at.clone(), "feat/own".to_owned()));

    git(&at, &["branch", "-m", "feat/later"]);
    let (said, code) = start(&p, &[]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("branch feat/later"), "{said}");
    assert_eq!(worktree(&p), (at.clone(), "feat/later".to_owned()));

    // Its folder is gone too: only its commits say which branch it is.
    git(&at, &["branch", "-m", "feat/last"]);
    git(
        &p.f.project,
        &[
            "worktree",
            "remove",
            "--force",
            at.to_str().expect("a path"),
        ],
    );
    let (said, code) = start(&p, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("ns name-branch --name"), "{said}");
    let (said, code) = ns(&p, &["name-branch", "--name", "feat/last"]);
    assert_eq!(code, 0, "{said}");
    let (said, code) = start(&p, &[]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(worktree(&p), (at, "feat/last".to_owned()));
}

#[test]
fn a_shift_composed_by_hand_leaves_its_branch_to_the_coordinator_too() {
    let p = person("branch-composed");
    let alone = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .args(args)
            .arg("--project")
            .arg(&p.f.project)
            .env("HOME", &p.home)
            .env("NIGHTSHIFT_SHIFT", "lint")
            .env_remove("CLAUDE_PROJECT_DIR")
            .output()
            .expect("ns runs");
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{args:?}: {said}");
        said
    };
    alone(&["scaffold"]);
    p.f.file(
        "shifts/lint/punch-list.md",
        "# Punch List — Lint\n\n## Items\n\n- [ ] **1. One.** <!-- id: ab12 -->\n",
    );
    p.f.file(
        "shifts/lint/rules.json",
        "{ \"shift\": { \"isolation\": \"worktree\" } }\n",
    );
    alone(&["start-preflight", "--host", "claude", "--phase", "snapshot"]);
    let said = alone(&["start-preflight", "--host", "claude", "--phase", "worktree"]);
    assert!(said.contains("ok branch-name "), "{said}");
    alone(&["name-branch", "--name", "fix/lint"]);
    let said = alone(&["start-preflight", "--host", "claude", "--phase", "worktree"]);
    assert!(said.contains("branch fix/lint"), "{said}");
    assert!(!said.contains("ok branch-name "), "{said}");
}
