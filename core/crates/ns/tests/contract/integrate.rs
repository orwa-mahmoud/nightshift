//! `ns integrate` merges a Builder's work into the shift repository by repository: only work nobody
//! touches or reads any more, exactly as its review read it, once, and it says what is left.

use nightshift_application::project::paths::shown;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_application::checkout::worktree_contents::Occupants;
use nightshift_application::checkout::worktree_release::{decide, BuilderWorktree, Decision};
use nightshift_application::crew::integration;
use nightshift_application::project::site::Site;
use nightshift_domain::worktree_keep::{Keep, Pending};

use crate::reading::{ended, git};
use crate::support::Fixture;
use crate::workspace_shift::{commit, databases, hand_out, ns, place, runtime, started};

const ITEM: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n";
const REVIEWED: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n  - Review: claude model opus\n";

fn built(f: &Fixture) -> (PathBuf, PathBuf) {
    let (said, code) = hand_out(f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    ended(&runtime(f, "builder-aa11"));
    (
        place(f, "builder-aa11", "api"),
        place(f, "builder-aa11", "web"),
    )
}

fn review(f: &Fixture, number: &str) {
    let (said, code) = hand_out(f, "aa11", &["--custom", "quick", "--review"]);
    assert_eq!(code, 0, "{said}");
    ended(&runtime(f, &format!("review{number}-aa11")));
    let (said, code) = ns(f, &["review", "finish", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains(": approved"), "{said}");
}

fn integrate(f: &Fixture, rest: &[&str]) -> (String, i32) {
    let mut args = vec!["integrate", "--item", "aa11"];
    args.extend(rest);
    ns(f, &args)
}

fn merges(wt: &Path) -> usize {
    git(wt, &["log", "--merges", "--format=%h"]).lines().count()
}

/// The gates of both repositories and of the whole shift, written into the shift's punch list.
fn gates(f: &Fixture) {
    let list = f.project.join(".nightshift/shifts/later/punch-list.md");
    let text = crate::support::read_record(&list).expect("the list");
    let block = "## Gates\n\n- `check all`\n- api: `check api`\n- web: `check web`\n\n## Items";
    crate::support::write_record(&list, text.replace("## Items", block)).expect("the gates");
}

#[test]
fn reviewed_work_is_merged_once_and_only_as_it_was_read() {
    let f = started("integrate-reviewed", REVIEWED);
    gates(&f);
    let (_, web) = built(&f);
    commit(&web, "b.txt", "a change");
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("refuse web was not reviewed yet"), "{said}");

    review(&f, "");
    // The reviewer's findings go back to a replacement on the same branch and worktrees.
    let page = fs::read_dir(f.project.join(".nightshift/shifts/later/receipts"))
        .expect("the receipts")
        .map(|e| e.expect("an entry").path().join("reviews/review-1.md"))
        .find(|p| p.is_file())
        .expect("the review's page");
    let (said, code) = hand_out(
        &f,
        "aa11",
        &["--custom", "quick", "--follow-up", "Name the file better."],
    );
    assert_eq!(code, 0, "{said}");
    ended(&runtime(&f, "builder-aa11"));
    let told = crate::support::read_record(runtime(&f, "builder-aa11").join("worker-output.log"))
        .expect("what it was told");
    assert!(
        told.contains("Now do this: Name the file better."),
        "{told}"
    );
    assert!(told.replace('\\', "/").contains(&shown(&page)), "{told}");
    commit(&web, "c.txt", "the fix");
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse web changed since the Reviewer of item aa11 read it"),
        "{said}"
    );
    let own = place(&f, "", "web");
    assert_eq!(merges(&own), 0, "nothing was merged");

    review(&f, "2");
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("ok api nothing to merge\n"), "{said}");
    assert!(
        said.contains("ok web merged feat/later-builder-aa11 into feat/later, 2 commit(s)\n"),
        "{said}"
    );
    assert!(own.join("c.txt").is_file());
    // The shared check, and that of the one repository that changed.
    let folder = own.parent().expect("a folder");
    assert!(
        said.contains(&format!(
            "ok check shared, in {}: check all\n",
            shown(folder)
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!("ok check web, in {}: check web\n", shown(&own))),
        "{said}"
    );
    assert!(!said.contains("check api"), "{said}");
    assert_eq!(
        databases(&f),
        ["db-0-api", "db-0-web"],
        "its resources are gone"
    );

    let (again, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{again}");
    assert!(
        again.contains("ok web already merged into feat/later\n"),
        "{again}"
    );
    assert_eq!(merges(&own), 1);
}

#[test]
fn a_conflict_stays_in_its_repository_and_the_others_are_merged() {
    let f = started("integrate-conflict", ITEM);
    let (api, web) = built(&f);
    commit(&api, "a.txt", "theirs");
    commit(&web, "b.txt", "a change");
    let own = place(&f, "", "api");
    commit(&own, "a.txt", "ours");
    crate::support::write_record(own.join("unsaved.txt"), "mine\n")
        .expect("unfinished work of the shift");

    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse api conflicts with the shift in a.txt\n"),
        "{said}"
    );
    assert!(said.contains("ok web merged "), "{said}");
    assert!(said.contains("warn still to merge: api\n"), "{said}");
    let (status, _) = ns(&f, &["status"]);
    for (repository, state) in [("api", "to merge into"), ("web", "merged into")] {
        let line = status
            .lines()
            .find(|l| l.starts_with(&format!("integration Builder of item aa11 {repository}:")))
            .unwrap_or_default();
        assert!(line.contains(&format!(", {state} feat/later")), "{status}");
    }
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse api a merge is still open in "),
        "{said}"
    );

    crate::support::write_record(own.join("a.txt"), "both\n").expect("settled");
    git(&own, &["add", "a.txt"]);
    git(&own, &["commit", "-q", "--no-edit"]);
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(merges(&own), 1);
    assert_eq!(merges(&place(&f, "", "web")), 1);
    assert!(own.join("unsaved.txt").is_file());
}

#[test]
fn edits_left_for_the_coordinator_are_merged_as_they_were_reviewed() {
    let f = started("integrate-edits", REVIEWED);
    let list = f.project.join(".nightshift/shifts/later/punch-list.md");
    let text = crate::support::read_record(&list).expect("the list");
    crate::support::write_record(
        &list,
        text.replace("## Items", "## Run\n\n- Commits: coordinator\n\n## Items"),
    )
    .expect("the plan's choice");
    let (api, _) = built(&f);
    let told = crate::support::read_record(runtime(&f, "builder-aa11").join("worker-output.log"))
        .expect("what it was told");
    assert!(told.contains("leave your changes uncommitted"), "{told}");
    crate::support::write_record(api.join("a.txt"), "staged\n").expect("an edit");
    git(&api, &["add", "a.txt"]);
    crate::support::write_record(api.join("a.txt"), "staged, then more\n").expect("an edit");
    crate::support::write_record(api.join("new.txt"), "new\n").expect("a new file");
    let index = git(&api, &["diff", "--cached"]);
    review(&f, "");
    assert_eq!(
        git(&api, &["diff", "--cached"]),
        index,
        "the index is as it was"
    );
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse api holds edits that are not committed"),
        "{said}"
    );

    // Committed without the new file, it is not what was reviewed.
    let by = ["-c", "user.name=The Coordinator", "commit", "-q"];
    git(&api, &[&by[..], &["-am", "without the new file"]].concat());
    fs::remove_file(api.join("new.txt")).expect("left out");
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("refuse api changed since"), "{said}");
    crate::support::write_record(api.join("new.txt"), "new\n").expect("the new file");
    git(&api, &["add", "new.txt"]);
    git(&api, &[&by[..], &["-m", "the new file"]].concat());
    let receipt = f
        .project
        .join(".nightshift/shifts/later/receipts/01-one-aa11.md");
    crate::support::write_record(&receipt, "# 1. One\n\nBuilt.\n").expect("the receipt");
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{said}");
    let text = crate::support::read_record(&receipt).expect("the receipt");
    let row = text
        .lines()
        .find(|l| l.contains("the new file"))
        .unwrap_or_default();
    assert!(
        row.starts_with("| api | `")
            && row.contains("| later-builder-aa11 (quick) |")
            && row.ends_with("| The Coordinator |"),
        "{text}"
    );
}

#[test]
fn a_worktree_is_free_to_go_once_its_item_is_merged_everywhere_and_ticked() {
    let f = started("integrate-release", REVIEWED);
    let (api, web) = built(&f);
    commit(&api, "b.txt", "a change");
    commit(&web, "b.txt", "a change");
    let site = || Site::open(&f.project, Some("later".to_owned())).expect("the site opens");
    let stands = || -> Vec<Decision> {
        integration::releases(&site(), "later-builder-aa11")
            .expect("its worktrees")
            .iter()
            .map(|r| {
                decide(
                    &BuilderWorktree {
                        workspace: &f.project,
                        record: &r.record,
                        commit: &r.commit,
                        shift_branch: &r.shift_branch,
                    },
                    &r.standing,
                    &Occupants::default(),
                )
            })
            .collect()
    };
    let waits = |p: Pending| Decision::Keep(Keep::Waiting(p));
    assert_eq!(stands(), [waits(Pending::Review), waits(Pending::Review)]);
    review(&f, "");
    let (said, code) = integrate(&f, &["--repository", "api"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("warn still to merge: web\n"), "{said}");
    assert_eq!(stands()[0], waits(Pending::Merge("web".into())));
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(stands(), [waits(Pending::Tick), waits(Pending::Tick)]);
    let list = f.project.join(".nightshift/shifts/later/punch-list.md");
    let text = crate::support::read_record(&list).expect("the list");
    crate::support::write_record(&list, text.replace("- [ ]", "- [x]")).expect("ticked");
    let free = Decision::Remove {
        build_output: Vec::new(),
    };
    assert_eq!(stands(), [free.clone(), free]);
}

#[test]
fn work_still_being_built_or_read_is_not_merged_and_a_missing_review_is_named() {
    let f = started("integrate-busy", REVIEWED);
    let (api, _) = built(&f);
    commit(&api, "b.txt", "a change");
    hand_out(&f, "aa11", &["--custom", "slow", "--review"]);
    let (said, code) = integrate(&f, &["--without-review", "no reviewer is signed in"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("refuse work the Reviewer of item aa11 is still at work on it")
            && said
                .contains("run `ns wait-agents --shift later` in the background and end the turn"),
        "{said}"
    );
    ns(&f, &["stop-shift", "--shift", "later-review-aa11"]);
    let (said, code) = integrate(&f, &["--without-review", "no reviewer is signed in"]);
    assert_eq!(code, 0, "{said}");
    let log =
        crate::support::read_record(runtime(&f, "").join("shift-log.md")).expect("the shift log");
    assert!(
        log.contains("merging the work of the Builder of item aa11 without its review: no reviewer is signed in"),
        "{log}"
    );
}

#[test]
fn a_project_with_one_repository_merges_the_same_way() {
    let f = crate::competition::shift("integrate-one", ITEM);
    let run = |args: &[&str]| {
        let (out, err, code) = crate::competition::ns_with(&f, args, &[]);
        (format!("{out}{err}"), code)
    };
    let agent = f
        .project
        .join(".nightshift/shifts/night/agents/builder-aa11/runtime");
    run(&["start-agent", "--item", "aa11", "--custom", "quick"]);
    ended(&agent);
    let wt = crate::reading::worktree(&agent.join("shift-worktree"));
    commit(&wt, "b.txt", "a change");
    let (said, code) = run(&["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("ok the work merged "), "{said}");
    let own = crate::reading::worktree(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    );
    assert!(own.join("b.txt").is_file());
}

/// Agents work side by side, so another item is often ticked first after a Builder's commit.
#[test]
fn the_morning_page_credits_a_builders_commit_to_its_own_item() {
    let two = format!("{ITEM}- [ ] **2. Two.** <!-- id: bb22 -->\n");
    let f = crate::competition::shift("integrate-credit", &two);
    let run = |args: &[&str]| {
        let (out, err, code) = crate::competition::ns_with(&f, args, &[]);
        assert_eq!(code, 0, "{out}{err}");
        out
    };
    let agent = f
        .project
        .join(".nightshift/shifts/night/agents/builder-aa11/runtime");
    run(&["start-agent", "--item", "aa11", "--custom", "quick"]);
    ended(&agent);
    commit(
        &crate::reading::worktree(&agent.join("shift-worktree")),
        "b.txt",
        "a change",
    );
    run(&["integrate", "--item", "aa11"]);
    let now = nightshift_application::system::clock::epoch_now();
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        &format!(
            "{}\tarm\t\t\t\n{}\t2. Two.\t\ttick\t\n",
            now - 600,
            now + 600
        ),
    );
    let page = run(&["morning-receipt", "--view", "reviewer"]);
    // The fixture's own first commit is in the range too, and goes to the item marked after it.
    let credited = page
        .lines()
        .any(|l| l.contains("1. One.") && l.contains("1 commit"));
    assert!(credited, "{page}");
}

/// A shift can end while a Builder's work waits, or in the middle of the merge.
#[test]
fn the_morning_page_names_the_work_nobody_merged() {
    let f = crate::competition::shift("integrate-left", ITEM);
    let run = |args: &[&str]| crate::competition::ns_with(&f, args, &[]).0;
    let runtime = f.project.join(".nightshift/shifts/night");
    let agent = runtime.join("agents/builder-aa11/runtime");
    run(&["start-agent", "--item", "aa11", "--custom", "quick"]);
    ended(&agent);
    let theirs = crate::reading::worktree(&agent.join("shift-worktree"));
    let own = crate::reading::worktree(&runtime.join("runtime/shift-worktree"));
    commit(&theirs, "a.txt", "theirs");
    let page = || run(&["morning-receipt"]);
    let waits = "- Builder of item aa11: branch ";
    assert!(page().contains(waits), "{}", page());

    commit(&own, "a.txt", "the shift's");
    run(&["integrate", "--item", "aa11"]);
    let begun = "- git merge not finished in ";
    assert!(page().contains(begun), "{}", page());

    crate::support::write_record(own.join("a.txt"), "both").expect("the settled file");
    git(&own, &["add", "a.txt"]);
    git(&own, &["commit", "-qm", "both"]);
    let settled = page();
    assert!(
        !settled.contains(begun) && !settled.contains(waits),
        "{settled}"
    );
}

/// The branches moved with the folder: only the old place is gone, and Setup would not mend that.
#[test]
fn a_project_renamed_under_a_stopped_shift_says_to_put_it_back() {
    let mut f = crate::competition::shift("integrate-renamed", ITEM);
    let run = |f: &Fixture, args: &[&str]| {
        let (out, err, _) = crate::competition::ns_with(f, args, &[]);
        out + &err
    };
    run(&f, &["start-agent", "--item", "aa11", "--custom", "quick"]);
    ended(
        &f.project
            .join(".nightshift/shifts/night/agents/builder-aa11/runtime"),
    );
    run(&f, &["stop-shift"]);
    let now = f.project.with_extension("renamed");
    // Windows keeps the folder of an agent whose process is still closing.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while let Err(e) = fs::rename(&f.project, &now) {
        assert!(std::time::Instant::now() < deadline, "not renamed: {e}");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    f.project = now;
    let status = run(&f, &["status"]);
    assert!(
        status.contains("its work could not be read: the repository ")
            && !status.contains(" is gone"),
        "{status}"
    );
    let start = run(&f, &["start-shift", "--shift", "night", "--host", "claude"]);
    assert!(
        start.contains("put it back so that ") && !start.contains("run Setup"),
        "{start}"
    );
}
