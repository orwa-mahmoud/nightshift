//! Reviewers and Judges read the Builders' worktrees in place: no checkout or branch is made for
//! one, each review has a record of its own and reads the work as it stands, nobody writes while
//! one reads, and one that stops, fails or starts again leaves what it read as it was.

use nightshift_application::project::paths::shown;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::competition::{ns_with, shift};
use crate::support::Fixture;

const ONE: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n";

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn start(f: &Fixture, rest: &[&str]) -> (String, i32) {
    let mut args = vec!["start-agent", "--item", "aa11"];
    args.extend(rest);
    let (out, err, code) = ns_with(f, &args, &[]);
    (format!("{out}{err}"), code)
}

pub fn agent(f: &Fixture, name: &str) -> PathBuf {
    f.project
        .join(".nightshift/shifts/night/agents")
        .join(name)
        .join("runtime")
}

/// Wait until the agent's worker ended and its run is closed.
pub fn ended(runtime: &Path) {
    let deadline = Instant::now() + Duration::from_secs(30);
    let done = || {
        runtime.join(".ended").is_file()
            && crate::support::read_record(runtime.join("worker-result"))
                .is_ok_and(|t| t.lines().any(|l| l.starts_with("exit=")))
    };
    while !done() {
        assert!(Instant::now() < deadline, "{} ended", runtime.display());
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The path a worktree record names.
pub fn worktree(record: &Path) -> PathBuf {
    let text = crate::support::read_record(record).expect("the worktree record");
    let path = text.lines().find_map(|l| l.strip_prefix("path="));
    PathBuf::from(path.expect("a path"))
}

/// Build item aa11 as its Builder and commit `text`.
fn built(f: &Fixture, text: &str) -> PathBuf {
    let (said, code) = start(f, &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    ended(&agent(f, "builder-aa11"));
    let wt = worktree(&agent(f, "builder-aa11").join("shift-worktree"));
    commit(&wt, text);
    wt
}

fn commit(wt: &Path, text: &str) -> String {
    crate::support::write_record(wt.join("a.txt"), text).expect("a change");
    git(wt, &["commit", "-q", "-am", text]);
    git(wt, &["rev-parse", "--short=7", "HEAD"])
}

/// Every worktree and branch the repository has.
fn checkouts(f: &Fixture) -> String {
    git(&f.project, &["worktree", "list", "--porcelain"])
        + &git(&f.project, &["branch", "--list", "-v"])
}

fn told(f: &Fixture, name: &str) -> String {
    crate::support::read_record(agent(f, name).join("worker-output.log")).expect("what it was told")
}

#[test]
fn each_review_reads_the_latest_fix_in_the_builders_worktree() {
    let f = shift("reading-latest", ONE);
    let wt = built(&f, "one");
    // A finished review from when a Reviewer had a checkout of its own, with a file left in it.
    let legacy = f.project.join(".nightshift/worktrees/legacy-review");
    let at = legacy.display().to_string();
    git(
        &f.project,
        &["worktree", "add", "-q", "-b", "legacy", &at, "HEAD"],
    );
    crate::support::write_record(legacy.join("left.txt"), "a note\n").expect("the old file");
    let old = agent(&f, "review-aa11");
    fs::create_dir_all(&old).expect("the old record");
    for (file, text) in [
        ("agent", "parent=night\nitem=aa11\nrole=review\n".to_owned()),
        (
            "shift-worktree",
            format!(
                "path={at}\nbranch=legacy\nbase=HEAD\ncheckout={}\nshift=x\n",
                f.project.display()
            ),
        ),
        (".ended", String::new()),
    ] {
        crate::support::write_record(old.join(file), text).expect("the old record");
    }

    let fix = commit(&wt, "the fix");
    let before = checkouts(&f);
    let (said, code) = start(&f, &["--custom", "quick", "--review"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("ok agent night-review2-aa11: the Reviewer of item aa11 (review 2)\n"),
        "{said}"
    );
    assert_eq!(
        checkouts(&f),
        before,
        "a reader adds no worktree and no branch"
    );
    ended(&agent(&f, "review2-aa11"));
    let text = told(&f, "review2-aa11");
    assert!(
        text.contains(&format!("{} at commit {fix}", wt.display())),
        "{text}"
    );
    assert!(legacy.join("left.txt").is_file() && old.join(".ended").is_file());

    // The review is over, so the next one is new again, whether or not anything was left behind.
    let again = commit(&wt, "another fix");
    let (said, _) = start(&f, &["--custom", "quick", "--review"]);
    assert!(
        said.contains("ok agent night-review3-aa11: the Reviewer of item aa11 (review 3)\n"),
        "{said}"
    );
    ended(&agent(&f, "review3-aa11"));
    assert!(told(&f, "review3-aa11").contains(&again));
    assert_eq!(checkouts(&f).matches("worktree ").count(), 4);
    let pages: Vec<PathBuf> = fs::read_dir(f.project.join(".nightshift/shifts/night/receipts"))
        .expect("the receipts")
        .filter_map(Result::ok)
        .map(|e| e.path().join("reviews"))
        .filter(|d| d.is_dir())
        .collect();
    let [pages] = pages.as_slice() else {
        panic!("one item's reviews: {pages:?}");
    };
    for (page, commit) in [("review-2.md", &fix), ("review-3.md", &again)] {
        let text = crate::support::read_record(pages.join(page)).expect("its page");
        assert!(text.contains(commit.as_str()), "{page}: {text}");
    }
}

#[test]
fn work_the_coordinator_built_or_merged_is_read_in_its_own_checkout() {
    let f = shift("reading-coordinator", ONE);
    let own = worktree(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    );
    let commit_of = commit(&own, "by the coordinator");
    let before = checkouts(&f);
    let (said, code) = start(&f, &["--custom", "quick", "--review"]);
    assert_eq!(code, 0, "{said}");
    ended(&agent(&f, "review-aa11"));
    let place = |wt: &Path, at: &str| format!("{} at commit {at}", shown(wt));
    assert!(told(&f, "review-aa11")
        .replace('\\', "/")
        .contains(&place(&own, &commit_of)));
    assert_eq!(checkouts(&f), before);

    // Edits a Builder left uncommitted are its work too, and are read where they are.
    let wt = built(&f, "by a builder");
    crate::support::write_record(wt.join("new.txt"), "new\n").expect("a new file");
    let (said, _) = start(&f, &["--custom", "quick", "--review"]);
    assert!(said.contains(&shown(&wt)), "{said}");
    ended(&agent(&f, "review2-aa11"));
    fs::remove_file(wt.join("new.txt")).expect("removed");

    // Merged, it is read where it landed, with whatever was fixed there.
    let branch = git(&wt, &["symbolic-ref", "--short", "HEAD"]);
    git(&own, &["merge", "-q", "--no-edit", "-X", "theirs", &branch]);
    let merged = git(&own, &["rev-parse", "--short=7", "HEAD"]);
    let (said, _) = start(&f, &["--custom", "quick", "--review"]);
    assert!(said.contains(&place(&own, &merged)), "{said}");
    ended(&agent(&f, "review3-aa11"));
}

#[test]
fn nobody_writes_while_a_review_reads_and_a_stopped_one_leaves_the_work_alone() {
    let f = shift("reading-stopped", ONE);
    let wt = built(&f, "one");
    crate::support::write_record(wt.join("unfinished.txt"), "half\n").expect("unfinished work");
    let before = checkouts(&f);

    let (said, code) = start(&f, &["--custom", "slow", "--review"]);
    assert_eq!(code, 0, "{said}");
    let (said, code) = start(&f, &["--custom", "quick"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains(
            "the work of the Builder of item aa11 is being read now, by the Reviewer of item aa11"
        ),
        "{said}"
    );
    let (said, code) = start(&f, &["--custom", "quick", "--review"]);
    assert_eq!(code, 1, "one review of an item at a time: {said}");

    let stop = |name: &str| {
        let (out, err, code) = ns_with(&f, &["stop-shift", "--shift", name], &[]);
        assert_eq!(code, 0, "{out}{err}");
    };
    stop("night-review-aa11");
    assert_eq!(checkouts(&f), before);
    let half = || crate::support::read_record(wt.join("unfinished.txt")).expect("still there");
    assert_eq!(half(), "half\n");

    // Cut short and the work unchanged, it goes on in its own record; once it changed, it is new.
    let (said, _) = start(&f, &["--custom", "slow", "--review"]);
    assert!(
        said.contains("ok agent night-review-aa11: the Reviewer of item aa11\n"),
        "{said}"
    );
    stop("night-review-aa11");
    let fix = commit(&wt, "the fix");
    let (said, _) = start(&f, &["--custom", "quick", "--review"]);
    assert!(
        said.contains("ok agent night-review2-aa11: the Reviewer of item aa11 (review 2)\n"),
        "{said}"
    );
    assert!(said.contains(&fix), "{said}");
    ended(&agent(&f, "review2-aa11"));
    assert_eq!(half(), "half\n");

    // A Builder at work is not read.
    let (said, code) = start(&f, &["--custom", "slow"]);
    assert_eq!(code, 0, "{said}");
    let (said, code) = start(&f, &["--custom", "quick", "--review"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("the Builder of item aa11 is still working"),
        "{said}"
    );
    stop("night-builder-aa11");
    assert_eq!(half(), "half\n");
}

#[test]
fn a_reader_whose_cli_fails_at_once_is_cleared_and_the_work_stays() {
    let f = shift("reading-failed", ONE);
    let wt = built(&f, "one");
    crate::support::write_record(wt.join("unfinished.txt"), "half\n").expect("unfinished work");
    let before = checkouts(&f);
    let bin = f.project.join(".bin");
    fs::create_dir_all(&bin).expect("a folder");
    crate::support::fake_program(&bin, "claude", &[]);
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(
        &std::env::var_os("PATH").expect("PATH"),
    )))
    .expect("a path");
    let (out, err, code) = ns_with(
        &f,
        &[
            "start-agent",
            "--item",
            "aa11",
            "--host",
            "claude",
            "--review",
        ],
        &[
            ("PATH", path.to_string_lossy().into_owned()),
            ("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "5".to_owned()),
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(out.contains("CLI exited at once"), "{out}{err}");
    assert!(!agent(&f, "review-aa11").exists(), "nothing is left of it");
    assert_eq!(checkouts(&f), before);
    assert!(wt.join("unfinished.txt").is_file());
}

/// A Builder sent on whose CLI ends at once is told in the words of that launch, not of the one
/// before it, which may have failed for a reason that was put right since.
#[test]
fn a_builder_sent_on_that_ends_at_once_is_told_in_its_own_words() {
    let f = shift("reading-own-words", ONE);
    built(&f, "one");
    let output = agent(&f, "builder-aa11").join("worker-output.log");
    let mut before = crate::support::read_record(&output).expect("its output");
    before.push_str("Invalid API key\n");
    crate::support::write_record(&output, before).expect("the earlier launch's words");
    let bin = f.project.join(".bin");
    fs::create_dir_all(&bin).expect("a folder");
    crate::support::fake_program(&bin, "claude", &[]);
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(
        &std::env::var_os("PATH").expect("PATH"),
    )))
    .expect("a path");
    let (out, err, code) = ns_with(
        &f,
        &[
            "start-agent",
            "--item",
            "aa11",
            "--host",
            "claude",
            "--follow-up",
            "Go on.",
        ],
        &[
            ("PATH", path.to_string_lossy().into_owned()),
            ("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "5".to_owned()),
        ],
    );
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        out.contains("CLI exited at once: it printed nothing"),
        "{out}{err}"
    );
}

#[test]
fn several_judges_read_the_candidates_where_they_are_at_the_same_time() {
    let f = shift(
        "reading-judges",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Candidates: 2\n    - quick\n    - quick\n  - Judge: claude; codex\n",
    );
    let (out, err, code) = ns_with(&f, &["competition", "start", "--item", "aa11"], &[]);
    assert_eq!(code, 0, "{out}{err}");
    let mut places = Vec::new();
    for name in ["builder1-aa11", "builder2-aa11"] {
        ended(&agent(&f, name));
        places.push(worktree(&agent(&f, name).join("shift-worktree")));
    }
    let before = checkouts(&f);
    for judge in ["1", "2"] {
        let (said, code) = start(&f, &["--custom", "slow", "--judge", judge]);
        assert_eq!(code, 0, "{said}");
        for place in &places {
            assert!(said.contains(&shown(place)), "{said}");
        }
    }
    // Both are at work, and no candidate is built on under them.
    let (said, code) = start(&f, &["--custom", "quick", "--candidate", "1"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("being read now, by Judge 1 of item aa11, Judge 2 of item aa11"),
        "{said}"
    );
    for judge in ["night-judge1-aa11", "night-judge2-aa11"] {
        ns_with(&f, &["stop-shift", "--shift", judge], &[]);
    }
    assert_eq!(checkouts(&f), before);
}
