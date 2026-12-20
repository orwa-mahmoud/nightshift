//! One shift across independent repositories: a worktree and a branch in each one it works in, from
//! that repository's own remote, Builders with worktrees only where their item works, and nothing
//! else in the folder touched.

use std::fs;
use std::path::{Path, PathBuf};

use crate::reading::{ended, git, worktree};
use crate::support::{execute, without_worker_marks, Fixture};
use crate::workspace::{chosen, workspace};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

/// A preparation that fails with 3 while `.refuse` is in the workspace.
const PREPARE: &str = if cfg!(windows) {
    "if (Test-Path ../../../../.refuse) { exit 3 }"
} else {
    "if test -e ../../../../.refuse; then exit 3; fi"
};

/// The items of the plan: the first works in web alone, the second in both repositories.
const ITEMS: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n  - Repositories: web\n- [ ] **2. Two.** <!-- id: bb22 -->\n";

/// Two chosen repositories with a remote each, an unrelated checkout and a notes folder, and the
/// plan `later`. The default branch of web's remote is not known yet.
fn planned(name: &str, items: &str) -> (Fixture, String) {
    let (f, at) = workspace(name);
    chosen(&f, &at);
    let slow = f.project.join(".slow.sh");
    fs::write(&slow, "sleep 30\n").expect("the slow worker");
    f.file(
        "rules.json",
        &TEMPLATE.replacen(
            '{',
            &format!(
                "{{\n  \"agents\": {{\"custom\": {{\"quick\": {{\"command\": \"echo {{prompt}} {{workdir}}\"}}, \"slow\": {{\"command\": \"sh {} {{prompt}} {{workdir}}\"}}}}}},",
                crate::support::json_path(&slow)
            ),
            1,
        )
        .replace("\"prepare\": \"\"", &format!("\"prepare\": \"{PREPARE}\"")),
    );
    f.file(
        "plans/later/punch-list.md",
        &format!("# Punch List — Later\n\n## Items\n\n{items}"),
    );
    for dir in ["api", "web app"] {
        let top = f.project.join(dir);
        let remote = f.project.join(".remotes").join(dir);
        fs::create_dir_all(&remote).expect("the remote");
        git(&remote, &["init", "-q", "--bare", "-b", "trunk"]);
        fs::write(top.join("a.txt"), "theirs\n").expect("a file");
        git(&top, &["add", "a.txt"]);
        git(&top, &["commit", "-q", "-m", "on the remote"]);
        let at = remote.display().to_string();
        git(&top, &["remote", "add", "origin", &at]);
        git(&top, &["push", "-q", "origin", "HEAD:trunk", "HEAD:other"]);
        // The checkout itself is elsewhere, and keeps what its owner left in it.
        git(&top, &["reset", "-q", "--hard", "HEAD~1"]);
        git(&top, &["fetch", "-q"]);
        git(&top, &["remote", "set-head", "origin", "--delete"]);
        fs::write(top.join("mine.txt"), "unsaved\n").expect("the owner's file");
    }
    git(
        &f.project.join("api"),
        &["remote", "set-head", "origin", "trunk"],
    );
    (f, at)
}

fn known(f: &Fixture) {
    git(
        &f.project.join("web app"),
        &["remote", "set-head", "origin", "trunk"],
    );
}

pub fn ns(f: &Fixture, args: &[&str]) -> (String, i32) {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg(args[0])
        .arg("--project")
        .arg(&f.project)
        .args(&args[1..])
        .current_dir(&f.project)
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    without_worker_marks(&mut command);
    command.env_remove("NIGHTSHIFT_SHIFT");
    if args[0] != "start-shift" {
        command.env("NIGHTSHIFT_SHIFT", "later");
    }
    let (out, err, code) = execute(command, None);
    (format!("{out}{err}"), code)
}

fn start(f: &Fixture) -> (String, i32) {
    let args = [
        "start-shift",
        "--plan",
        "later",
        "--host",
        "claude",
        "--branch",
        "feat/later",
    ];
    ns(f, &args)
}

/// The plan started and armed.
pub fn started(name: &str, items: &str) -> Fixture {
    let (f, _) = planned(name, items);
    known(&f);
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    f.file("shifts/later/runtime/.shift-armed", "");
    f
}

fn runtime(f: &Fixture, agent: &str) -> PathBuf {
    let shift = f.project.join(".nightshift/shifts/later");
    if agent.is_empty() {
        shift.join("runtime")
    } else {
        shift.join("agents").join(agent).join("runtime")
    }
}

/// The worktree of the shift, or of `agent`, in `repository`.
pub fn place(f: &Fixture, agent: &str, repository: &str) -> PathBuf {
    worktree(
        &runtime(f, agent)
            .join("repository-worktrees")
            .join(repository),
    )
}

fn repositories(f: &Fixture, agent: &str) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(runtime(f, agent).join("repository-worktrees"))
        .expect("the records")
        .map(|e| {
            e.expect("a record")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    all.sort();
    all
}

fn hand_out(f: &Fixture, item: &str, rest: &[&str]) -> (String, i32) {
    let mut args = vec!["start-agent", "--item", item];
    args.extend(rest);
    ns(f, &args)
}

pub fn commit(wt: &Path, file: &str, text: &str) {
    fs::write(wt.join(file), text).expect("a change");
    git(wt, &["add", file]);
    git(wt, &["commit", "-q", "-m", text]);
}

fn worktrees(top: &Path) -> usize {
    git(top, &["worktree", "list"]).lines().count()
}

#[test]
fn a_base_that_is_not_known_is_named_before_anything_is_made() {
    let (f, _) = planned("shift-bases", ITEMS);
    let (said, code) = start(&f);
    assert_eq!(code, 1, "{said}");
    let refused: Vec<&str> = said.lines().filter(|l| l.starts_with("refuse ")).collect();
    let [only] = refused.as_slice() else {
        panic!("web alone is refused: {said}");
    };
    assert!(
        only.contains("web") && only.contains("other, trunk") && only.contains("set-head"),
        "{said}"
    );
    assert!(f
        .project
        .join(".nightshift/plans/later/punch-list.md")
        .is_file());
    assert_eq!(worktrees(&f.project.join("api")), 1);

    known(&f);
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
}

#[test]
fn the_shift_and_its_builders_work_in_worktrees_of_the_repositories_in_scope() {
    let f = started("shift-worktrees", ITEMS);
    assert_eq!(repositories(&f, ""), ["api", "web"]);
    let (api, web) = (place(&f, "", "api"), place(&f, "", "web"));
    assert_eq!(api.parent(), web.parent(), "side by side");
    for (wt, dir) in [(&api, "api"), (&web, "web app")] {
        let top = f.project.join(dir);
        assert_eq!(git(wt, &["branch", "--show-current"]), "feat/later");
        assert_eq!(
            git(wt, &["rev-parse", "HEAD"]),
            git(&top, &["rev-parse", "origin/trunk"]),
            "{dir} starts from its own remote"
        );
        assert_eq!(git(&top, &["branch", "--show-current"]), "main");
        assert_eq!(
            fs::read_to_string(top.join("mine.txt")).ok().as_deref(),
            Some("unsaved\n")
        );
    }

    let (said, code) = hand_out(&f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    commit(&api, "b.txt", "the coordinator's own");
    let (said, code) = hand_out(&f, "bb22", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    for agent in ["builder-aa11", "builder-bb22"] {
        ended(&runtime(&f, agent));
    }
    assert_eq!(repositories(&f, "builder-aa11"), ["web"]);
    assert_eq!(repositories(&f, "builder-bb22"), ["api", "web"]);
    let theirs = place(&f, "builder-bb22", "api");
    assert_eq!(
        git(&theirs, &["branch", "--show-current"]),
        "feat/later-builder-bb22"
    );
    assert_eq!(
        git(&theirs, &["rev-parse", "HEAD"]),
        git(&api, &["rev-parse", "HEAD"]),
        "from the shift's commit there now"
    );
    let told = fs::read_to_string(runtime(&f, "builder-bb22").join("worker-output.log"))
        .expect("its output");
    let folder = theirs.parent().expect("a folder").display().to_string();
    assert!(told.trim_end().ends_with(&folder), "{told}");

    let (status, _) = ns(&f, &["status"]);
    for line in [
        format!("worktree api {} branch feat/later\n", api.display()),
        format!("worktree web {} branch feat/later\n", web.display()),
    ] {
        assert!(status.contains(&line), "{status}");
    }
    for (dir, files) in [("unrelated", 1), ("notes", 1)] {
        let left = fs::read_dir(f.project.join(dir)).expect("read").count();
        assert_eq!(left, files, "{dir} is as it was");
    }
    assert_eq!(worktrees(&f.project.join("unrelated")), 1);
}

#[test]
fn a_start_cut_short_goes_on_from_the_worktrees_it_made() {
    let f = started("shift-resumed", ITEMS);
    let (api, web) = (place(&f, "", "api"), place(&f, "", "web"));
    commit(&api, "b.txt", "kept");
    fs::write(api.join("half.txt"), "half\n").expect("unfinished work");
    // The second repository's worktree never came to be.
    let top = f.project.join("web app");
    git(
        &top,
        &["worktree", "remove", "--force", &web.display().to_string()],
    );
    git(&top, &["branch", "-D", "feat/later"]);
    let head = git(&api, &["rev-parse", "HEAD"]);
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    assert_eq!(git(&web, &["branch", "--show-current"]), "feat/later");
    assert_eq!(git(&api, &["rev-parse", "HEAD"]), head);
    assert!(api.join("half.txt").is_file());
    // Its folder deleted by hand, the same branch is checked out there again.
    commit(&web, "c.txt", "kept too");
    let head = git(&web, &["rev-parse", "HEAD"]);
    fs::remove_dir_all(&web).expect("removed");
    let (said, code) = start(&f);
    assert_eq!(code, 0, "{said}");
    assert_eq!(git(&web, &["rev-parse", "HEAD"]), head);
    for dir in ["api", "web app"] {
        assert_eq!(worktrees(&f.project.join(dir)), 2, "no second one");
    }
}

#[test]
fn work_in_one_repository_alone_is_progress_of_the_shift() {
    let f = started("shift-progress", ITEMS);
    hand_out(&f, "bb22", &["--custom", "quick"]);
    ended(&runtime(&f, "builder-bb22"));
    let site = nightshift_infra::site::Site::open(&f.project, Some("later".to_owned()))
        .expect("the site opens");
    let mut before = nightshift_infra::progress::read(&site);
    for (agent, repository) in [
        ("", "web"),
        ("builder-bb22", "web"),
        ("builder-bb22", "api"),
    ] {
        commit(&place(&f, agent, repository), "d.txt", "more");
        let now = nightshift_infra::progress::read(&site);
        assert!(now.since(&before.snapshot).moved(), "{agent} {repository}");
        before = now;
    }
    let now = nightshift_infra::progress::read(&site);
    assert!(now.since(&before.snapshot).proven_still());
}

#[test]
fn a_review_reads_every_repository_of_the_item_where_it_was_built() {
    let f = started("shift-review", ITEMS);
    hand_out(&f, "bb22", &["--custom", "quick"]);
    ended(&runtime(&f, "builder-bb22"));
    let web = place(&f, "builder-bb22", "web");
    commit(&web, "d.txt", "more");
    let before = worktrees(&f.project.join("web app"));
    let (said, code) = hand_out(&f, "bb22", &["--custom", "quick", "--review"]);
    assert_eq!(code, 0, "{said}");
    ended(&runtime(&f, "review-bb22"));
    for repository in ["api", "web"] {
        let wt = place(&f, "builder-bb22", repository);
        assert!(
            said.contains(&format!("ok reading {repository}: {}", wt.display())),
            "{said}"
        );
    }
    assert_eq!(worktrees(&f.project.join("web app")), before);
}

#[test]
fn a_builder_that_never_started_leaves_nothing_in_any_repository() {
    let f = started("shift-undone", ITEMS);
    fs::write(f.project.join(".refuse"), "").expect("the preparation fails");
    let (said, code) = hand_out(&f, "bb22", &["--custom", "quick"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("prepare exited 3"), "{said}");
    for dir in ["api", "web app"] {
        let top = f.project.join(dir);
        assert_eq!(worktrees(&top), 2, "{said}");
        assert_eq!(git(&top, &["branch", "--list", "*builder*"]), "");
    }
    assert!(!runtime(&f, "builder-bb22").exists());
}
