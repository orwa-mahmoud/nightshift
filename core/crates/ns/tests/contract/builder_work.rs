//! What a Builder left is never lost and never mistaken for nothing: commits off its branch, files
//! Git ignores and work still under way keep its worktree and its resources, and the receipt gives
//! each commit to whoever made it.

use std::fs;
use std::path::PathBuf;

use crate::reading::{ended, git};
use crate::support::Fixture;
use crate::workspace_shift::{
    commit, databases, hand_out, known, ns, place, planned, runtime, start, started,
};

const ITEM: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n";
const BRANCH: &str = "feat/later-builder-aa11";

/// The worktrees of the item's Builder, which ended without making anything.
fn built(f: &Fixture) -> (PathBuf, PathBuf) {
    let (said, code) = hand_out(f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    ended(&runtime(f, "builder-aa11"));
    (
        place(f, "builder-aa11", "api"),
        place(f, "builder-aa11", "web"),
    )
}

fn integrate(f: &Fixture) -> (String, i32) {
    ns(f, &["integrate", "--item", "aa11"])
}

fn repair_of(said: &str) -> String {
    let line = said.lines().find_map(|l| l.strip_prefix("repair "));
    line.unwrap_or_else(|| panic!("a repair: {said}"))
        .to_owned()
}

/// Runs the Git command a repair line names between its first and last backtick.
fn follow(repair: &str) {
    let command = repair.split('`').nth(1).expect("a command");
    let shell = if cfg!(windows) {
        ["powershell", "-Command"]
    } else {
        ["sh", "-c"]
    };
    let done = std::process::Command::new(shell[0])
        .args([shell[1], command])
        .output()
        .expect("the command runs");
    assert!(
        done.status.success(),
        "{command}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

#[test]
fn a_commit_on_no_branch_is_reported_kept_and_merged_once_it_is_on_the_branch() {
    let f = started("work-detached", ITEM);
    let (api, _) = built(&f);
    git(&api, &["checkout", "-q", "--detach"]);
    commit(&api, "b.txt", "on no branch");
    let head = git(&api, &["rev-parse", "HEAD"]);
    let short = &head[..7];

    let (said, code) = integrate(&f);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains(&format!("refuse api commit {short} is on no branch")),
        "{said}"
    );
    let repair = repair_of(&said);
    let (status, _) = ns(&f, &["status"]);
    assert!(
        status.contains("integration Builder of item aa11 api:") && status.contains(short),
        "{status}"
    );

    // Starting the Builder again must not clear it.
    let (said, _) = hand_out(&f, "aa11", &["--custom", "quick"]);
    assert!(!said.contains("ended with no work"), "{said}");
    assert_eq!(git(&api, &["rev-parse", "HEAD"]), head, "{said}");

    follow(&repair);
    assert_eq!(git(&api, &["branch", "--show-current"]), BRANCH);
    let (said, code) = integrate(&f);
    assert_eq!(code, 0, "{said}");
    assert!(place(&f, "", "api").join("b.txt").is_file());
}

#[test]
fn a_commit_left_behind_on_another_branch_is_named_after_the_worktree_is_back() {
    let f = started("work-side", ITEM);
    let (api, web) = built(&f);
    git(&api, &["checkout", "-q", "-b", "side"]);
    commit(&api, "b.txt", "on a side branch");
    git(&api, &["checkout", "-q", BRANCH]);
    git(&web, &["checkout", "-q", "--detach"]);
    commit(&web, "c.txt", "left behind");
    git(&web, &["checkout", "-q", BRANCH]);
    commit(&web, "d.txt", "on its branch");

    let (said, code) = integrate(&f);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("is on branch side"), "{said}");
    assert!(said.contains("is on no branch"), "{said}");
    let (said, code) = hand_out(&f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("ok resumed"), "{said}");
    ended(&runtime(&f, "builder-aa11"));

    let (said, _) = integrate(&f);
    for repair in said.lines().filter_map(|l| l.strip_prefix("repair ")) {
        follow(repair);
    }
    let (said, code) = integrate(&f);
    assert_eq!(code, 0, "{said}");
    assert!(place(&f, "", "api").join("b.txt").is_file());
    let own = place(&f, "", "web");
    assert!(own.join("c.txt").is_file() && own.join("d.txt").is_file());
}

#[test]
fn a_private_file_git_ignores_is_kept_and_reported() {
    let f = started("work-ignored", ITEM);
    let (api, _) = built(&f);
    let exclude = git(&api, &["rev-parse", "--git-path", "info/exclude"]);
    crate::support::write_record(api.join(exclude), "notes.local\ntarget/\n")
        .expect("what Git ignores");
    fs::create_dir_all(api.join("target")).expect("build output");
    crate::support::write_record(api.join("target/app.o"), "made again\n").expect("build output");
    crate::support::write_record(api.join("notes.local"), "the only copy\n")
        .expect("a private file");

    let (said, code) = integrate(&f);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("notes.local"), "{said}");
    assert!(!said.contains("target/"), "{said}");
    let (status, _) = ns(&f, &["status"]);
    assert!(status.contains("notes.local"), "{status}");
    let (said, code) = hand_out(&f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("ended with no work"), "{said}");
    assert_eq!(
        crate::support::read_record(api.join("notes.local"))
            .ok()
            .as_deref(),
        Some("the only copy\n")
    );
    ended(&runtime(&f, "builder-aa11"));
}

#[test]
fn a_builder_still_at_work_keeps_its_worktree_and_its_resources() {
    let f = started("work-running", ITEM);
    let (said, code) = hand_out(&f, "aa11", &["--custom", "slow"]);
    assert_eq!(code, 0, "{said}");
    let (said, code) = integrate(&f);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse work the Builder of item aa11 is still at work on it"),
        "{said}"
    );
    let held = ["db-0-api", "db-0-web", "db-1-api", "db-1-web"];
    assert_eq!(databases(&f), held, "nothing of it was torn down");
    ns(&f, &["stop-shift", "--shift", "later-builder-aa11"]);

    // Read by its Reviewer with nothing to merge, its resources stay for the reading.
    built(&f);
    commit(&place(&f, "builder-aa11", "web"), "b.txt", "a change");
    hand_out(&f, "aa11", &["--custom", "slow", "--review"]);
    let (said, code) = ns(&f, &["integrate", "--item", "aa11", "--repository", "api"]);
    assert_eq!(code, 1, "{said}");
    assert_eq!(databases(&f), held);
    ns(&f, &["stop-shift", "--shift", "later-review-aa11"]);
}

#[test]
fn a_builder_whose_host_cannot_be_launched_leaves_nothing_behind() {
    let f = started("work-launch", ITEM);
    let bin = f.project.join(".bin");
    fs::create_dir_all(&bin).expect("a folder");
    // It is there, and has no Nightshift plugin, so a Builder cannot be launched on it.
    crate::support::fake_program(&bin, "codex", &[]);
    let launch = |f: &Fixture| {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(["start-agent", "--item", "aa11", "--host", "codex"])
            .arg("--project")
            .arg(&f.project)
            .env("HOME", f.project.join(".home"))
            .env("PATH", crate::support::system_path(&bin))
            .env("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root());
        crate::support::without_worker_marks(&mut command);
        command.env("NIGHTSHIFT_SHIFT", "later");
        let (out, err, code) = crate::support::execute(command, None);
        assert_eq!(code, 1, "{out}{err}");
        assert!(out.contains("refuse worker"), "{out}{err}");
        format!("{out}{err}")
    };
    let own = ["db-0-api", "db-0-web"];
    let said = launch(&f);
    assert_eq!(databases(&f), own, "{said}");
    let (status, _) = ns(&f, &["status"]);
    assert!(!status.contains("index 1, ready"), "{status}");

    // One that goes on keeps its work, and gets its resources back when it is started again.
    let (api, _) = built(&f);
    commit(&api, "b.txt", "a change");
    let said = launch(&f);
    assert_eq!(databases(&f), own, "{said}");
    assert!(api.join("b.txt").is_file());
    let (said, code) = hand_out(&f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(databases(&f).len(), 4, "{said}");
    ended(&runtime(&f, "builder-aa11"));
}

#[test]
fn the_receipt_gives_each_commit_to_whoever_made_it() {
    let f = started(
        "work-credit",
        &format!("{ITEM}- [ ] **2. Two.** <!-- id: bb22 -->\n"),
    );
    let (api, _) = built(&f);
    hand_out(&f, "bb22", &["--custom", "quick"]);
    ended(&runtime(&f, "builder-bb22"));
    commit(
        &place(&f, "builder-bb22", "api"),
        "other.txt",
        "other builder work",
    );
    let (said, code) = ns(&f, &["integrate", "--item", "bb22"]);
    assert_eq!(code, 0, "{said}");
    let own = place(&f, "", "api");
    commit(&own, "c.txt", "coordinator work");
    commit(&api, "b.txt", "builder work");
    git(&api, &["merge", "-q", "--no-edit", "feat/later"]);
    commit(&api, "d.txt", "more builder work");

    let receipt = f
        .project
        .join(".nightshift/shifts/later/receipts/01-one-aa11.md");
    crate::support::write_record(&receipt, "# 1. One\n\nBuilt.\n").expect("the receipt");
    let (said, code) = integrate(&f);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("into feat/later, 2 commit(s)\n"), "{said}");
    let text = crate::support::read_record(&receipt).expect("the receipt");
    let row = |what: &str| -> Vec<&str> {
        text.lines()
            .filter(|l| l.contains(&format!("` {what} |")))
            .collect()
    };
    for what in ["builder work", "more builder work"] {
        assert!(
            matches!(row(what).as_slice(), [one] if one.contains("| later-builder-aa11")),
            "{text}"
        );
    }
    assert!(
        matches!(row("coordinator work").as_slice(), [one] if one.contains("| the Coordinator |")),
        "{text}"
    );
    assert!(row("other builder work").is_empty(), "{text}");
}

#[test]
fn a_branch_open_in_another_worktree_is_named_before_the_plan_moves() {
    let (f, _) = planned("work-held", ITEM);
    known(&f);
    let other = f.project.join(".elsewhere");
    git(
        &f.project.join("api"),
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feat/later",
            &other.display().to_string(),
        ],
    );
    let (said, code) = start(&f);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse branch api: feat/later is checked out in"),
        "{said}"
    );
    assert!(!said.contains("moved to"), "{said}");
    assert!(crate::support::has_record(
        f.project.join(".nightshift/plans/later/punch-list.md")
    ));
}

#[test]
fn a_project_with_one_repository_names_a_branch_open_elsewhere_before_the_plan_moves() {
    let f = crate::competition::shift("work-held-one", ITEM);
    let other = f.project.join(".home/elsewhere");
    let at = other.display().to_string();
    git(
        &f.project,
        &["worktree", "add", "-q", "-b", "feat/held", &at],
    );
    f.file(
        "plans/later/punch-list.md",
        &format!("# Punch List — Later\n\n## Items\n\n{ITEM}"),
    );
    let args = [
        "start-shift",
        "--plan",
        "later",
        "--host",
        "claude",
        "--branch",
        "feat/held",
    ];
    let (out, err, code) = crate::competition::ns_with(&f, &args, &[]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("refuse branch feat/held is checked out in"),
        "{out}{err}"
    );
    assert!(crate::support::has_record(
        f.project.join(".nightshift/plans/later/punch-list.md")
    ));
}

#[test]
fn a_gate_that_names_no_repository_of_the_workspace_is_refused_by_name() {
    let list =
        |gates: &str| format!("# Punch List — Later\n\n## Gates\n\n{gates}\n## Items\n\n{ITEM}");
    for (gates, named) in [
        ("- wbe: `check web`\n", "wbe"),
        ("- Web: `check web`\n", "Web"),
        ("- web:\n  - `check web`\n", "web"),
    ] {
        let (f, _) = planned("work-gates", ITEM);
        known(&f);
        f.file("plans/later/punch-list.md", &list(gates));
        let (said, code) = start(&f);
        assert_eq!(code, 1, "{gates}: {said}");
        assert!(said.contains(&format!("gates {named}")), "{gates}: {said}");
        assert!(!said.contains("moved to"), "{said}");
    }
    let f = started("work-gates-later", ITEM);
    f.file("shifts/later/punch-list.md", &list("- wbe: `check web`\n"));
    let (said, code) = integrate(&f);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("refuse gates wbe"), "{said}");
    assert!(!said.contains("check shared"), "{said}");
}
