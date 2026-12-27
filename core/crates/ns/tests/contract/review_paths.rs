//! A review holds the same however the work came into the shift: merged by hand, through a side
//! branch or inside a merge commit. It is not undone by commits for other items, what it asks for is
//! read in the forms people write, and every command a refusal prints runs as it is printed.

use std::fs;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;

use crate::reading::{ended, git};
#[cfg(unix)]
use crate::support::without_worker_marks;
use crate::support::Fixture;
use crate::workspace_shift::{commit, hand_out, ns, place, runtime, started};

/// Two items reviewed by the stand-in agent `quick`, as the plan names it.
const TWO: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n  - Repositories: web\n  - Review: quick\n- [ ] **2. Two.** <!-- id: bb22 -->\n  - Repositories: web\n  - Review: quick\n";

fn integrate(f: &Fixture, rest: &[&str]) -> (String, i32) {
    let mut args = vec!["integrate", "--item", "aa11"];
    args.extend(rest);
    ns(f, &args)
}

fn refused(f: &Fixture, rest: &[&str], why: &str) -> String {
    let (said, code) = integrate(f, rest);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(why), "{why}: {said}");
    assert!(
        !said.contains("ok item aa11 has no Builder's work"),
        "{said}"
    );
    said
}

fn passes(f: &Fixture, rest: &[&str]) -> String {
    let (said, code) = integrate(f, rest);
    assert_eq!(code, 0, "{said}");
    said
}

/// Start review `number` of `item`, and let its Reviewer end.
fn read(f: &Fixture, item: &str, number: &str) {
    let (said, code) = hand_out(f, item, &["--review"]);
    assert_eq!(code, 0, "{said}");
    ended(&runtime(f, &format!("review{number}-{item}")));
}

fn finish(f: &Fixture, item: &str) -> (String, i32) {
    ns(f, &["review", "finish", "--item", item])
}

fn approved(f: &Fixture, item: &str) {
    let (said, code) = finish(f, item);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains(": approved"), "{said}");
}

fn built(f: &Fixture, item: &str) -> PathBuf {
    let (said, code) = hand_out(f, item, &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    ended(&runtime(f, &format!("builder-{item}")));
    place(f, &format!("builder-{item}"), "web")
}

fn page(f: &Fixture) -> PathBuf {
    fs::read_dir(f.project.join(".nightshift/shifts/later/receipts"))
        .expect("the receipts")
        .map(|e| e.expect("an entry").path().join("reviews/review-1.md"))
        .find(|p| p.is_file())
        .expect("the review's page")
}

/// The commands `said` prints between backticks that begin with `start`.
#[cfg(unix)]
pub fn printed(said: &str, start: &str) -> Vec<String> {
    said.split('`')
        .skip(1)
        .step_by(2)
        .filter(|c| c.starts_with(start))
        .map(str::to_owned)
        .collect()
}

/// Runs a printed command in a shell in the project, with nothing in the environment that names the
/// shift.
#[cfg(unix)]
pub fn type_in(f: &Fixture, command: &str) -> (String, i32) {
    let mut shell = std::process::Command::new("sh");
    shell
        .arg("-c")
        .arg(format!("ns() {{ \"$NS\" \"$@\"; }}; {command}"))
        .current_dir(&f.project)
        .env("NS", env!("CARGO_BIN_EXE_ns"))
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    without_worker_marks(&mut shell);
    shell.env_remove("NIGHTSHIFT_SHIFT");
    let done = shell.output().expect("the shell runs");
    let said = [done.stdout, done.stderr].concat();
    (
        String::from_utf8_lossy(&said).into_owned(),
        done.status.code().unwrap_or(-1),
    )
}

#[cfg(unix)]
#[test]
fn work_merged_by_hand_still_needs_its_review_and_the_printed_commands_run() {
    let f = started("paths-by-hand", TWO);
    let web = built(&f, "aa11");
    commit(&web, "b.txt", "a change");
    let own = place(&f, "", "web");
    git(
        &own,
        &[
            "merge",
            "-q",
            "--no-ff",
            "--no-edit",
            "feat/later-builder-aa11",
        ],
    );

    let said = refused(&f, &[], "refuse web was not reviewed yet");
    let start = printed(&said, "ns start-agent");
    let (told, code) = type_in(&f, &start[0]);
    assert_eq!(code, 0, "{}: {told}", start[0]);
    ended(&runtime(&f, "review-aa11"));
    ns(
        &f,
        &[
            "review",
            "finding",
            "--item",
            "aa11",
            "--what",
            "It loses a file",
            "--serious",
        ],
    );
    finish(&f, "aa11");
    let said = refused(&f, &[], "refuse finding 1 of review 1 is open, serious");
    let aside = printed(&said, "ns review set-aside");
    let (told, code) = type_in(&f, &aside[0]);
    assert_eq!(code, 0, "{}: {told}", aside[0]);
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{said}");

    // More of it, merged by hand again, was read by nobody; saying why is kept for the next time.
    commit(&web, "c.txt", "more");
    git(
        &own,
        &[
            "merge",
            "-q",
            "--no-ff",
            "--no-edit",
            "feat/later-builder-aa11",
        ],
    );
    let said = refused(&f, &[], "refuse web was not reviewed yet");
    let without = printed(&said, "ns integrate");
    let (told, code) = type_in(&f, &without[0]);
    assert_eq!(code, 0, "{}: {told}", without[0]);
    passes(&f, &[]);
}

#[test]
fn a_candidate_that_was_not_taken_does_not_come_in_unseen() {
    let f = started(
        "paths-candidate",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Repositories: web\n  - Review: quick\n  - Candidates: 2\n    - quick\n    - quick\n  - Judge: coordinator\n",
    );
    for n in ["1", "2"] {
        let (said, code) = hand_out(&f, "aa11", &["--candidate", n]);
        assert_eq!(code, 0, "{said}");
        let name = format!("builder{n}-aa11");
        ended(&runtime(&f, &name));
        commit(&place(&f, &name, "web"), &format!("{n}.txt"), n);
    }
    let judge = [
        "competition",
        "judge",
        "--item",
        "aa11",
        "--candidate",
        "1",
        "--why",
        "Best.",
    ];
    let (said, code) = ns(&f, &judge);
    assert_eq!(code, 0, "{said}");
    let own = place(&f, "", "web");
    git(
        &own,
        &[
            "merge",
            "-q",
            "--no-ff",
            "--no-edit",
            "feat/later-builder2-aa11",
        ],
    );
    read(&f, "aa11", "");
    approved(&f, "aa11");
    let said = refused(
        &f,
        &[],
        "Builder 2 of item aa11 was not taken, and its work is in feat/later",
    );
    assert!(said.contains("ok web merged"), "{said}");
    // A review of the shift as it is now reads both.
    read(&f, "aa11", "2");
    approved(&f, "aa11");
    passes(&f, &[]);
}

#[test]
fn a_review_stands_while_the_coordinator_goes_on_with_the_next_item() {
    let f = started("paths-one-agent", TWO);
    let own = place(&f, "", "web");
    commit(&own, "one.txt", "item one");
    read(&f, "aa11", "");
    commit(&own, "two.txt", "next item begun");
    approved(&f, "aa11");
    let said = passes(&f, &[]);
    assert!(
        said.contains("warn web has commits since its review, in files it did not read: ")
            && said.contains("next item begun"),
        "{said}"
    );
    read(&f, "bb22", "");
    commit(&own, "three.txt", "and the one after");
    approved(&f, "bb22");
    let (said, code) = ns(&f, &["integrate", "--item", "bb22"]);
    assert_eq!(code, 0, "{said}");

    // A file the review read was changed: the item's own, or another's, and only one who knows says.
    commit(&own, "one.txt", "item two needs it so");
    let said = refused(
        &f,
        &[],
        "refuse web changed since the Reviewer of item aa11 read it",
    );
    assert!(said.contains("item two needs it so"), "{said}");
    // Nothing on record says whose the commit is, so no item is named for it.
    let whose = "`ns integrate --item aa11 --commits-of ID --shift later`";
    assert!(said.contains(whose), "{said}");
    assert!(!said.contains("bb22"), "{said}");
    let (said, code) = integrate(&f, &["--commits-of", "zz99"]);
    assert_eq!(code, 1, "{said}");
    passes(&f, &["--commits-of", "bb22"]);
    let log =
        crate::support::read_record(runtime(&f, "").join("shift-log.md")).expect("the shift log");
    assert!(
        log.contains("what changed its files since belongs to item bb22"),
        "{log}"
    );
    refused(&f, &[], "changed since");
}

#[test]
fn a_change_of_reviewed_files_is_seen_whichever_way_it_came_in() {
    let f = started("paths-merges", TWO);
    let own = place(&f, "", "web");
    commit(&own, "one.txt", "item one\nsecond line\nthird line\n");
    read(&f, "aa11", "");
    approved(&f, "aa11");

    // Another item's Builder changes the same file, and Git merges it by itself.
    let theirs = built(&f, "bb22");
    commit(&theirs, "two.txt", "item two");
    git(
        &own,
        &[
            "merge",
            "-q",
            "--no-ff",
            "--no-edit",
            "feat/later-builder-bb22",
        ],
    );
    passes(&f, &[]);

    let before = git(&own, &["rev-parse", "HEAD"]);
    git(&own, &["checkout", "-q", "-b", "side"]);
    commit(&own, "one.txt", "rewritten on the side");
    git(&own, &["checkout", "-q", "feat/later"]);
    git(
        &own,
        &["merge", "-q", "--no-ff", "-m", "bring the side in", "side"],
    );
    let said = refused(
        &f,
        &[],
        "refuse web changed since the Reviewer of item aa11 read it",
    );
    assert!(said.contains("bring the side in"), "{said}");
    git(&own, &["reset", "-q", "--hard", &before]);
    passes(&f, &[]);

    // Inside the merge commit of another Builder's work, which itself leaves the file alone.
    commit(&theirs, "three.txt", "more of item two");
    git(
        &own,
        &[
            "merge",
            "-q",
            "--no-ff",
            "--no-commit",
            "feat/later-builder-bb22",
        ],
    );
    crate::support::write_record(own.join("one.txt"), "rewritten in the merge").expect("a change");
    git(&own, &["commit", "-q", "-a", "-m", "merge item two"]);
    let said = refused(
        &f,
        &[],
        "refuse web changed since the Reviewer of item aa11 read it",
    );
    assert!(said.contains("merge item two"), "{said}");
    // What it brought in was built for the other item, and that is on record.
    let theirs = "`ns integrate --item aa11 --commits-of bb22 --shift later`";
    assert!(said.contains(theirs), "{said}");
}

#[test]
fn a_review_line_of_the_contract_counts_as_a_bullet_too() {
    let items = "- [ ] **1. One.** <!-- id: aa11 -->\n";
    let f = started("paths-bullet", items);
    let web = built(&f, "aa11");
    commit(&web, "b.txt", "a change");
    let list = f.project.join(".nightshift/shifts/later/punch-list.md");
    let text = crate::support::read_record(&list).expect("the list");
    let shift = "## Shift\n\n- Review: claude model opus\n\n## Items";
    crate::support::write_record(&list, text.replace("## Items", shift))
        .expect("the plan's choice");
    refused(&f, &[], "refuse web was not reviewed yet");
}

#[test]
fn a_finding_written_by_hand_counts_and_a_line_nobody_can_read_blocks() {
    let f = started("paths-written", TWO);
    let own = place(&f, "", "web");
    commit(&own, "one.txt", "item one");
    read(&f, "aa11", "");
    let page = page(&f);
    let empty = crate::support::read_record(&page).expect("the page");
    crate::support::write_record(
        &page,
        format!("{empty}\nIt deletes the file when the disk is full.\n"),
    )
    .expect("written");
    let (said, code) = finish(&f, "aa11");
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("It deletes the file when the disk is full."),
        "{said}"
    );

    let written = "- [ ] 1. serious - it loses data\n- **Blocker:** deletes the file\n";
    crate::support::write_record(&page, format!("{empty}\n{written}")).expect("written");
    let (said, code) = finish(&f, "aa11");
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("changes requested, 2 open"), "{said}");
    let said = refused(
        &f,
        &[],
        "finding 1 of review 1 is open, serious: it loses data",
    );
    assert!(
        said.contains("finding 2 of review 1 is open, serious: deletes the file"),
        "{said}"
    );
    for n in ["1", "2"] {
        let args = [
            "review",
            "set-aside",
            "--item",
            "aa11",
            "--finding",
            n,
            "--why",
            "as meant",
        ];
        let (said, code) = ns(&f, &args);
        assert_eq!(code, 0, "{said}");
    }
    passes(&f, &[]);
    // Written there after the verdict, it holds the work all the same.
    let text = crate::support::read_record(&page).expect("the page");
    crate::support::write_record(&page, format!("{text}\nOne more thing: it is slow.\n"))
        .expect("written");
    refused(
        &f,
        &[],
        "holds a line that cannot be read as one: \"One more thing: it is slow.\"",
    );
}

#[cfg(unix)]
#[test]
fn a_copy_of_a_project_changes_nothing_of_the_original() {
    let f = crate::competition::shift("paths-copied", "- [ ] **1. One.** <!-- id: aa11 -->\n");
    let run = |project: &Path, args: &[&str]| {
        let mut all = vec![args[0], "--project"];
        let at = project.display().to_string();
        all.push(&at);
        all.extend(&args[1..]);
        let (out, err, code) = crate::competition::ns_with(&f, &all, &[]);
        (format!("{out}{err}"), code)
    };
    let start = ["start-agent", "--item", "aa11", "--custom", "quick"];
    let (said, code) = run(&f.project, &start);
    assert_eq!(code, 0, "{said}");
    let agent = crate::reading::agent(&f, "builder-aa11");
    ended(&agent);
    let wt = crate::reading::worktree(&agent.join("shift-worktree"));
    commit(&wt, "b.txt", "a change");
    let record = ".nightshift/shifts/night/runtime/shift-worktree";
    let own = crate::reading::worktree(&f.project.join(record));
    let before = git(&own, &["rev-parse", "HEAD"]);

    let copy = f.project.with_file_name("paths-copied-copy");
    let copied = std::process::Command::new("cp")
        .args(["-R".as_ref(), f.project.as_os_str(), copy.as_os_str()])
        .status()
        .expect("copied");
    assert!(copied.success());
    for args in [&["integrate", "--item", "aa11"][..], &start] {
        let (said, code) = run(&copy, args);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("of another place"), "{said}");
    }
    assert_eq!(git(&own, &["rev-parse", "HEAD"]), before);
    let (said, code) = run(&f.project, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    fs::remove_dir_all(&copy).expect("removed");
}

#[cfg(unix)]
#[test]
fn work_in_the_middle_of_something_is_not_merged() {
    let f = started(
        "paths-middle",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Repositories: web\n",
    );
    let web = built(&f, "aa11");
    commit(&web, "b.txt", "a change");
    commit(&web, "b.txt", "another");
    // Stopped on a pick that changes nothing, the tree is clean.
    let picked = std::process::Command::new("git")
        .arg("-C")
        .arg(&web)
        .args(["cherry-pick", "HEAD~1", "HEAD"])
        .output()
        .expect("it runs");
    assert!(!picked.status.success());
    git(&web, &["checkout", "-q", "HEAD", "--", "b.txt"]);
    refused(&f, &[], "git cherry-pick is not finished in");
    git(&web, &["cherry-pick", "--abort"]);

    let mut busy = std::process::Command::new("cat")
        .current_dir(&web)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("started");
    // It is nobody's work, so the merge goes on and only the folder waits for it.
    let said = passes(&f, &[]);
    let who = format!("cat (process {})", busy.id());
    assert!(
        said.contains(&format!("ok web its folder stays while {who} is in "))
            && said.contains("ok web merged ")
            && !said.contains("kill"),
        "{said}"
    );
    drop(busy.stdin.take());
    busy.wait().expect("ended");
}

#[test]
fn a_builder_whose_worktree_is_out_of_reach_is_neither_merged_nor_started_again() {
    let f = started(
        "paths-away",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Repositories: web\n",
    );
    let web = built(&f, "aa11");
    crate::support::write_record(web.join("b.txt"), "not committed\n").expect("an edit");
    let away = f.project.join(".away");
    fs::rename(&web, &away).expect("its disk is away");
    refused(&f, &[], "the worktree of its Builder cannot be reached");
    let (status, _) = ns(&f, &["status"]);
    assert!(status.contains("its folder cannot be reached"), "{status}");
    let (said, code) = hand_out(&f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("cannot be reached"), "{said}");
    fs::rename(&away, &web).expect("the disk is back");
    assert_eq!(git(&web, &["status", "--porcelain"]), "?? b.txt");
    refused(&f, &[], "holds edits that are not committed");
}
