//! A Builder's worktree goes by itself once its item is ticked and its work is reviewed, merged in
//! every repository and checked, with nobody in it; anything else keeps it and says why. Branches,
//! commits and records stay, a refused or interrupted cleanup costs the merge nothing, and a
//! cleanup never reads as progress.

use nightshift_application::project::paths::shown;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nightshift_application::checkout::worktree_cleanup;
use nightshift_application::project::site::Site;
use nightshift_application::shift::events;
use nightshift_application::shift::progress;
use nightshift_domain::events::Kind;
use nightshift_domain::observed::{Observation, Outcome};

use crate::competition::{ns_with, shift};
use crate::reading::{agent, ended, git, worktree};
use crate::support::{dated, native_hook, Fixture, HookCall};
use crate::workspace_shift::{commit, databases, hand_out, ns, place, runtime, started, worktrees};

pub const ONE: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n";
const TWO: &str =
    "- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n  - Repositories: web\n";
const BRANCH: &str = "feat/later-builder-aa11";

pub fn night(f: &Fixture, args: &[&str]) -> (String, i32) {
    let (out, err, code) = ns_with(f, args, &[]);
    (format!("{out}{err}"), code)
}

pub fn site(f: &Fixture, shift: &str) -> Site {
    Site::open(&f.project, Some(shift.to_owned())).expect("the site opens")
}

pub fn edit(file: &Path, from: &str, to: &str) {
    let text = crate::support::read_record(file).expect("the file");
    assert!(text.contains(from), "{from} in {}", file.display());
    crate::support::write_record(file, text.replace(from, to)).expect("the change");
}

/// Tick the item `id` in the list of `shift`.
pub fn tick(f: &Fixture, shift: &str, id: &str) {
    let list = f
        .project
        .join(format!(".nightshift/shifts/{shift}/punch-list.md"));
    let text = crate::support::read_record(&list).expect("the list");
    let ticked: Vec<String> = text
        .lines()
        .map(|l| {
            if l.contains(&format!("id: {id} ")) {
                l.replace("- [ ]", "- [x]")
            } else {
                l.to_owned()
            }
        })
        .collect();
    crate::support::write_record(&list, ticked.join("\n") + "\n").expect("the tick");
}

/// Open item aa11 of the shift `night` again, for more work on it.
fn reopen(f: &Fixture) {
    let list = f.project.join(".nightshift/shifts/night/punch-list.md");
    edit(&list, "- [x] **1.", "- [ ] **1.");
}

/// Build item aa11 of the shift `night` with a commit of its own: the Builder's worktree.
pub fn built(f: &Fixture) -> PathBuf {
    let (said, code) = night(f, &["start-agent", "--item", "aa11", "--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    ended(&agent(f, "builder-aa11"));
    let wt = worktree(&agent(f, "builder-aa11").join("shift-worktree"));
    commit(&wt, "b.txt", "a change");
    wt
}

pub fn merged(f: &Fixture) {
    let (said, code) = night(f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
}

/// The Builder of item aa11 was started before workers were told that their worktree goes whole.
fn never_told(f: &Fixture) {
    let record = agent(f, "builder-aa11").join("shift-worktree");
    let text = crate::support::read_record(&record).expect("its record");
    let (had, rest): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| l.starts_with("keep="));
    assert_eq!(had.len(), 1, "{text}");
    crate::support::write_record(&record, rest.join("\n") + "\n").expect("the older record");
}

/// What a cleanup of the shift `night` says, the Builder's worktree staying in place.
pub fn kept(f: &Fixture, wt: &Path) -> String {
    let (said, code) = night(f, &["release-worktrees"]);
    assert_eq!(code, 0, "{said}");
    assert!(wt.join("b.txt").is_file(), "{said}");
    assert!(
        said.contains("kept the worktree of the Builder of item aa11"),
        "{said}"
    );
    said
}

pub fn log(f: &Fixture, shift: &str) -> String {
    let file = format!(".nightshift/shifts/{shift}/runtime/shift-log.md");
    crate::support::read_record(f.project.join(file)).unwrap_or_default()
}

#[test]
fn a_ticked_and_merged_items_worktree_goes_and_its_history_stays() {
    let f = shift("cleanup-one", ONE);
    let wt = built(&f);
    let branch = git(&wt, &["branch", "--show-current"]);
    let reviewed = git(&wt, &["rev-parse", "HEAD"]);
    merged(&f);
    assert_eq!(
        worktrees(&f.project),
        3,
        "the owner's, the shift's, the Builder's"
    );
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(
        said.contains("ok no Builder's worktree"),
        "not ticked: {said}"
    );
    tick(&f, "night", "aa11");
    let (said, code) = night(&f, &["release-worktrees", "--check"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("ok would have removed the worktree of"),
        "{said}"
    );
    assert_eq!(worktrees(&f.project), 3, "a check changes nothing");

    let (said, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("ok removed the worktree of the Builder of item aa11, "),
        "{said}"
    );
    assert!(!wt.exists());
    assert_eq!(worktrees(&f.project), 2, "{said}");
    assert_eq!(git(&f.project, &["rev-parse", &branch]), reviewed);
    let own = worktree(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    );
    assert_eq!(
        git(&own, &["log", "-1", "--format=%H", "--", "b.txt"]),
        reviewed,
        "the shift's history reaches the commit"
    );
    assert_eq!(
        log(&f, "night").matches("removed the worktree of").count(),
        1
    );
    let (status, _) = night(&f, &["status"]);
    assert!(
        status.contains(&dated(&format!(", branch {branch} stays")))
            && status.contains("1 commit(s), merged into"),
        "{status}"
    );
    let (again, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 0);
    assert!(again.contains("ok no Builder's worktree"), "{again}");
    assert_eq!(
        log(&f, "night").matches("removed the worktree of").count(),
        1
    );

    // The item is open again: a Builder sent back gets its branch checked out again, and still counts from where it began.
    reopen(&f);
    let args = [
        "start-agent",
        "--item",
        "aa11",
        "--custom",
        "quick",
        "--follow-up",
        "More.",
    ];
    let (said, code) = night(&f, &args);
    assert_eq!(code, 0, "{said}");
    ended(&agent(&f, "builder-aa11"));
    assert!(wt.join("b.txt").is_file(), "{said}");
    let (status, _) = night(&f, &["status"]);
    assert!(status.contains("1 commit(s), merged into"), "{status}");
}

#[test]
fn every_repository_is_merged_before_any_worktree_goes() {
    let f = started("cleanup-several", TWO);
    let (said, code) = hand_out(&f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    ended(&runtime(&f, "builder-aa11"));
    let (api, web) = (
        place(&f, "builder-aa11", "api"),
        place(&f, "builder-aa11", "web"),
    );
    commit(&api, "b.txt", "a change");
    commit(&web, "b.txt", "a change");
    tick(&f, "later", "aa11");
    let (said, code) = ns(&f, &["integrate", "--item", "aa11", "--repository", "api"]);
    assert_eq!(code, 0, "{said}");
    assert!(api.is_dir() && web.is_dir(), "{said}");
    assert!(said.contains("its work in web is not merged yet"), "{said}");

    let (said, code) = ns(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    for repository in ["api", "web"] {
        let line = format!("ok removed the worktree of the Builder of item aa11 in {repository}, ");
        assert!(said.contains(&line), "{said}");
        let top = f.project.join(if repository == "web" {
            "web app"
        } else {
            "api"
        });
        assert_eq!(worktrees(&top), 2, "{said}");
        assert!(git(&top, &["branch", "--list", BRANCH]).contains(BRANCH));
        assert!(git(&top, &["log", "--format=%s", "feat/later"]).contains("a change"));
    }
    let folder = api.parent().expect("a folder");
    assert!(!folder.exists(), "the folder that held them goes too");
    assert_eq!(databases(&f), ["db-0-api", "db-0-web"]);
}

#[test]
fn with_the_setting_off_they_stay_at_archive_too_and_resources_still_go() {
    let f = started("cleanup-off", ONE);
    edit(
        &f.project.join(".nightshift/rules.json"),
        "\"autoRemoveMergedWorktrees\": true",
        "\"autoRemoveMergedWorktrees\": false",
    );
    // A shift that began before there was such a setting has none in its policy.
    let policy = runtime(&f, "").join("shift-policy.json");
    let text = crate::support::read_record(&policy).expect("the policy");
    let mut held: serde_json::Value = serde_json::from_str(&text).expect("it reads");
    let id = held["shiftId"].as_str().expect("an id").to_owned();
    let block = held["shift"].as_object_mut().expect("the shift's block");
    assert!(block.remove("autoRemoveMergedWorktrees").is_some());
    crate::support::write_record(&policy, held.to_string()).expect("the older policy");

    hand_out(&f, "aa11", &["--custom", "quick"]);
    ended(&runtime(&f, "builder-aa11"));
    let api = place(&f, "builder-aa11", "api");
    commit(&api, "b.txt", "a change");
    tick(&f, "later", "aa11");
    let (said, code) = ns(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("shift.autoRemoveMergedWorktrees is off"),
        "{said}"
    );
    assert_eq!(databases(&f), ["db-0-api", "db-0-web"], "torn down");
    fs::remove_file(runtime(&f, "").join(".shift-armed")).expect("disarmed");
    f.file("shifts/later/runtime/.ended", &format!("shiftId={id}\n"));
    let (said, code) = ns(&f, &["archive-receipts"]);
    assert_eq!(code, 0, "{said}");
    for repository in ["api", "web"] {
        let line = format!("kept the worktree of the Builder of item aa11 in {repository}, ");
        assert!(said.contains(&line), "{said}");
    }
    assert!(api.join("b.txt").is_file());
    assert_eq!(databases(&f), Vec::<String>::new(), "{said}");
}

/// The shift's choice outlives the policy that froze it: the ending records it too.
#[test]
fn an_ended_shift_keeps_the_choice_it_was_worked_with() {
    let f = shift("cleanup-ended", ONE);
    let on = || worktree_cleanup::enabled(&site(&f, "night"));
    assert_eq!(on(), Ok(true), "absent or true");
    let rules = f.project.join(".nightshift/rules.json");
    edit(
        &rules,
        "\"autoRemoveMergedWorktrees\": true",
        "\"autoRemoveMergedWorktrees\": false",
    );
    assert_eq!(on(), Ok(true), "the shift froze its own");
    let (said, code) = night(
        &f,
        &[
            "set-rule",
            "shift.autoRemoveMergedWorktrees",
            "false",
            "--scope",
            "shift",
        ],
    );
    assert_ne!(code, 0, "an armed shift asks its owner: {said}");
    let policy = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-policy.json");
    edit(
        &policy,
        "\"autoRemoveMergedWorktrees\": true",
        "\"autoRemoveMergedWorktrees\": false",
    );
    edit(
        &rules,
        "\"autoRemoveMergedWorktrees\": false",
        "\"autoRemoveMergedWorktrees\": true",
    );
    assert_eq!(on(), Ok(false));
    tick(&f, "night", "aa11");
    assert!(nightshift_application::shift::shift_end::end(
        &site(&f, "night"),
        "done"
    ));
    fs::remove_file(&policy).unwrap_or_default();
    assert_eq!(on(), Ok(false), "read from the ending");
    crate::support::write_record(&policy, "{").expect("a broken policy");
    assert!(on().is_err(), "an unreadable choice removes nothing");
}

#[test]
fn unsaved_locked_unmerged_and_busy_worktrees_stay_and_say_why() {
    let f = shift("cleanup-kept", ONE);
    let wt = built(&f);
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(said.contains(" is not in shift/"), "unmerged: {said}");
    merged_by_hand(&f, &wt);

    crate::support::write_record(wt.join("new.txt"), "mine\n").expect("unsaved work");
    let said = kept(&f, &wt);
    assert!(
        said.contains("it holds changes that are not committed: new.txt"),
        "{said}"
    );
    fs::remove_file(wt.join("new.txt")).expect("saved elsewhere");
    let path = wt.display().to_string();
    git(
        &f.project,
        &["worktree", "lock", "--reason", "on loan", &path],
    );
    let said = kept(&f, &wt);
    assert!(said.contains("it is locked in Git: on loan"), "{said}");
    assert_eq!(log(&f, "night").matches("on loan").count(), 1);
    kept(&f, &wt);
    assert_eq!(log(&f, "night").matches("on loan").count(), 1, "said once");
    let (status, _) = night(&f, &["status"]);
    assert!(
        status.contains("kept, it is locked in Git: on loan: "),
        "{status}"
    );
    git(&f.project, &["worktree", "unlock", &path]);

    // Its Builder is sent back to it, and is at work as the item is ticked.
    reopen(&f);
    let args = [
        "start-agent",
        "--item",
        "aa11",
        "--custom",
        "slow",
        "--follow-up",
        "More.",
    ];
    let (said, code) = night(&f, &args);
    assert_eq!(code, 0, "{said}");
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(
        said.contains("still used by the Builder of item aa11"),
        "{said}"
    );
    night(&f, &["stop-shift", "--shift", "night-builder-aa11"]);
    let (said, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
}

/// `ns review` on item aa11 of the shift `night`.
fn review(f: &Fixture, rest: &[&str]) {
    let mut args = vec!["review", rest[0], "--shift", "night", "--item", "aa11"];
    args.extend(&rest[1..]);
    let (said, code) = night(f, &args);
    assert_eq!(code, 0, "{said}");
}

/// Merge the Builder's branch with Git alone, as a person would.
fn merged_by_hand(f: &Fixture, wt: &Path) {
    let branch = git(wt, &["branch", "--show-current"]);
    let own = worktree(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    );
    git(&own, &["merge", "-q", "--no-ff", "--no-edit", &branch]);
}

#[test]
fn the_owner_takes_one_away_though_the_setting_is_off_and_never_one_not_merged() {
    let f = shift("cleanup-chosen", ONE);
    // The choice the shift froze as it began.
    edit(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-policy.json"),
        "\"autoRemoveMergedWorktrees\": true",
        "\"autoRemoveMergedWorktrees\": false",
    );
    let wt = built(&f);
    let path = wt.display().to_string();
    let chosen = ["release-worktrees", "--worktree", &path];
    let (said, code) = night(&f, &chosen);
    assert_eq!(code, 1, "{said}");
    assert!(wt.is_dir(), "its work is not merged: {said}");
    tick(&f, "night", "aa11");
    merged(&f);
    assert!(kept(&f, &wt).contains("autoRemoveMergedWorktrees is off"));
    let (said, code) = night(&f, &["release-worktrees", "--worktree", &path, "--check"]);
    assert_ne!(code, 0, "{said}");
    assert!(Path::new(&path).is_dir(), "a look removes nothing");
    let (said, code) = night(&f, &chosen);
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
}

#[test]
fn the_owner_clears_build_output_of_a_shift_at_rest_and_evidence_beside_it_stays() {
    let f = shift("cleanup-build", ONE);
    let wt = built(&f);
    ignore(&f, "target/\n");
    let put = |path: &str| {
        let file = wt.join(path);
        fs::create_dir_all(file.parent().expect("a folder")).expect("made");
        crate::support::write_record(&file, "x").expect("written");
        file
    };
    let own = put("unsaved.rs");
    let object = put("target/debug/app.o");
    let shot = put("target/evidence/login.png");
    let result = put("target/run-results.json");
    let path = wt.display().to_string();
    let clear = ["release-worktrees", "--worktree", &path, "--build"];

    let (said, code) = night(&f, &clear);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("which is at work"), "{said}");
    assert!(object.exists(), "a shift at work lost its build: {said}");

    let (said, code) = night(&f, &["stop-shift", "--shift", "night"]);
    assert_eq!(code, 0, "{said}");
    let (said, code) = night(&f, &clear);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("ok cleared "), "{said}");
    assert!(said.contains("ok kept target/evidence/login.png"), "{said}");
    assert!(!wt.join("target/debug").exists(), "{said}");
    for file in [own, shot, result] {
        assert!(file.exists(), "{} went: {said}", file.display());
    }
}

#[test]
fn a_review_to_come_and_a_check_that_failed_keep_it() {
    let f = shift(
        "cleanup-checks",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Review: claude model opus\n",
    );
    let list = f.project.join(".nightshift/shifts/night/punch-list.md");
    edit(&list, "## Items", "## Gates\n\n- `check all`\n\n## Items");
    let wt = built(&f);
    merged_by_hand(&f, &wt);
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(said.contains("a review is still pending"), "{said}");
    // It reads the shift's own checkout, where the work is now.
    reopen(&f);
    let (said, code) = night(
        &f,
        &[
            "start-agent",
            "--item",
            "aa11",
            "--custom",
            "quick",
            "--review",
        ],
    );
    assert_eq!(code, 0, "{said}");
    ended(&agent(&f, "review-aa11"));
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(
        said.contains("a review is still pending"),
        "no verdict: {said}"
    );
    review(&f, &["finding", "--what", "It loses a file"]);
    review(&f, &["finish"]);
    let said = kept(&f, &wt);
    assert!(
        said.contains("a review is still pending"),
        "a finding: {said}"
    );
    review(&f, &["set-aside", "--finding", "1", "--why", "as meant"]);

    let ran = |at: i64, outcome: Outcome| {
        let seen = Observation {
            at,
            tool: "Bash".into(),
            shown: "check all".into(),
            scope: String::new(),
            outcome,
            exit: None,
            result: String::new(),
            call: format!("c{at}"),
            session: "s1".into(),
            failed_tests: None,
            bytes: 0,
            looks: false,
        };
        let mut note = events::note(Kind::Command, "s1", "1. One.", "check all");
        note.data = seen.data();
        events::append(&site(&f, "night"), &events::writer("session-s1"), note)
            .expect("the event is recorded");
        std::thread::sleep(Duration::from_millis(1100));
    };
    ran(1, Outcome::Failed);
    let said = kept(&f, &wt);
    assert!(
        said.contains("the check `check all` failed the last time it ran for this item"),
        "{said}"
    );
    ran(2, Outcome::Passed);
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(!wt.exists(), "{said}");
}

#[test]
fn work_merged_without_its_review_is_not_waited_for() {
    let f = shift(
        "cleanup-unreviewed",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Review: claude model opus\n",
    );
    let wt = built(&f);
    tick(&f, "night", "aa11");
    let (said, code) = night(
        &f,
        &[
            "integrate",
            "--item",
            "aa11",
            "--without-review",
            "nobody is signed in",
        ],
    );
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
}

#[test]
fn a_merge_without_a_review_covers_only_the_commit_it_was_said_of() {
    let f = shift(
        "cleanup-waived",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Review: claude model opus\n",
    );
    let wt = built(&f);
    let waived = ["integrate", "--item", "aa11", "--without-review", "nobody"];
    let (said, code) = night(&f, &waived);
    assert_eq!(code, 0, "{said}");
    commit(&wt, "c.txt", "more");
    merged_by_hand(&f, &wt);
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(said.contains("a review is still pending"), "{said}");
}

#[test]
fn the_candidate_taken_goes_and_the_one_not_merged_stays() {
    let f = shift(
        "cleanup-candidates",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Candidates: 2\n    - quick\n    - quick\n",
    );
    let (said, code) = night(&f, &["competition", "start", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    let both = ["builder1-aa11", "builder2-aa11"].map(|name| {
        ended(&agent(&f, name));
        let wt = worktree(&agent(&f, name).join("shift-worktree"));
        commit(&wt, "b.txt", name);
        wt
    });
    merged_by_hand(&f, &both[1]);
    tick(&f, "night", "aa11");
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(said.contains("a decision is still pending"), "{said}");
    assert!(both.iter().all(|wt| wt.is_dir()), "{said}");
    let line = |n: &str| {
        let (status, _) = night(&f, &["status"]);
        let of = format!("integration Builder {n} of item aa11:");
        let line = status.lines().find(|l| l.starts_with(&of));
        line.unwrap_or_else(|| panic!("{status}")).to_owned()
    };
    assert!(line("1").contains(", waits for the verdict of its competition"));
    let judge = [
        "competition",
        "judge",
        "--item",
        "aa11",
        "--candidate",
        "2",
        "--why",
        "Best.",
    ];
    let (said, code) = night(&f, &judge);
    assert_eq!(code, 0, "{said}");
    let (said, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        both[0].join("b.txt").is_file() && !both[1].exists(),
        "{said}"
    );
    // It is nobody's to merge any more, and nothing has to be done about it.
    let lost = "the competition took the work of Builder 2 of item aa11 and not this one";
    assert!(
        said.contains("ok kept the worktree of Builder 1 of item aa11")
            && said.contains(lost)
            && !said.contains("ns integrate"),
        "{said}"
    );
    assert!(
        line("1").contains(", not taken: ") && !line("1").contains("merge"),
        "{}",
        line("1")
    );
    assert!(line("2").contains(", merged into "), "{}", line("2"));
    let (said, code) = night(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(lost) && !said.contains("ns integrate"),
        "{said}"
    );
    // The competition still shows what the one that went had made.
    let (shown, _) = night(&f, &["competition", "show", "--item", "aa11"]);
    assert!(
        shown.contains("candidate 2") && shown.contains("1 commit"),
        "{shown}"
    );
}

#[test]
fn files_copied_in_go_unless_they_were_changed_there() {
    let f = shift("cleanup-copies", ONE);
    crate::support::write_record(f.project.join(".env"), "KEY=1\n").expect("the owner's file");
    crate::support::write_record(f.project.join(".git/info/exclude"), ".env\n").expect("ignored");
    // Git does not ignore this one, and nobody has to commit it for the work to be merged.
    crate::support::write_record(f.project.join("local.txt"), "mine\n").expect("the owner's file");
    let policy = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-policy.json");
    edit(
        &policy,
        "\"copyIn\": []",
        "\"copyIn\": [\".env\", \"local.txt\"]",
    );
    let wt = built(&f);
    never_told(&f);
    assert_eq!(
        crate::support::read_record(wt.join(".env")).expect("the copy"),
        "KEY=1\n"
    );
    merged(&f);
    tick(&f, "night", "aa11");
    crate::support::write_record(wt.join(".env"), "KEY=2\n").expect("changed there");
    let said = kept(&f, &wt);
    assert!(
        said.contains("it holds copied files that differ from those in your checkout: .env"),
        "{said}"
    );
    crate::support::write_record(wt.join(".env"), "KEY=1\n").expect("as it was");
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(!wt.exists(), "{said}");
    assert_eq!(
        crate::support::read_record(f.project.join(".env")).expect("the owner's own"),
        "KEY=1\n"
    );
}

#[test]
fn an_interrupted_cleanup_is_finished_and_a_refused_one_leaves_the_merge() {
    let f = shift("cleanup-again", ONE);
    let wt = built(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    let own = worktree(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    );
    let before = git(&own, &["rev-parse", "HEAD"]);
    // Git refuses a worktree whose own folder still holds a submodule's.
    let modules = PathBuf::from(git(&wt, &["rev-parse", "--git-path", "modules"]));
    fs::create_dir_all(modules.join("old")).expect("what one left");
    let (said, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("it could not be removed: "), "{said}");
    assert_eq!(git(&own, &["rev-parse", "HEAD"]), before);
    fs::remove_dir_all(&modules).expect("put right");
    // A folder somebody deleted may as well be one whose disk is away.
    fs::remove_dir_all(&wt).expect("deleted by hand");
    let (said, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("its folder cannot be reached: "), "{said}");
    assert_eq!(worktrees(&f.project), 3, "Git's record stays");
    let path = shown(&wt);
    assert!(
        said.contains(&format!("worktree remove \"{path}\"`")),
        "{said}"
    );
    git(&f.project, &["worktree", "remove", &path]);
    let (said, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("ok already gone: "), "{said}");
    assert_eq!(worktrees(&f.project), 2);
}

/// Each thing that keeps a worktree is settled by the commands its line prints, run as printed.
#[cfg(unix)]
#[test]
fn the_commands_a_kept_worktree_prints_move_it_on() {
    use crate::review_paths::{printed, type_in};
    let f = shift("cleanup-next", ONE);
    crate::support::write_record(f.project.join(".env"), "KEY=1\n").expect("the owner's file");
    crate::support::write_record(f.project.join(".git/info/exclude"), ".env\nbuild/\n")
        .expect("ignored");
    let policy = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-policy.json");
    edit(&policy, "\"copyIn\": []", "\"copyIn\": [\".env\"]");
    let wt = built(&f);
    never_told(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    let path = wt.display().to_string();
    let branch = git(&wt, &["branch", "--show-current"]);
    let follow = |why: &str| {
        let said = kept(&f, &wt);
        assert!(said.contains(why), "{why}: {said}");
        let commands: Vec<String> = printed(&said, "")
            .into_iter()
            .filter(|c| !c.contains("worktree remove"))
            .collect();
        assert!(!commands.is_empty(), "{said}");
        for command in commands {
            // The tests see every date as one day.
            let command = command.replace(&dated(&branch), &branch);
            let (told, code) = type_in(&f, &command);
            assert_eq!(code, 0, "{command}: {told}");
        }
    };
    git(&f.project, &["worktree", "lock", &path]);
    follow("it is locked in Git");
    git(&wt, &["checkout", "-q", "-b", "mine"]);
    follow("it is on branch mine");
    git(&wt, &["update-index", "--skip-worktree", "b.txt"]);
    follow("told not to check");
    crate::support::write_record(wt.join(".env"), "KEY=2\n").expect("changed there");
    follow("differ from those in your checkout");
    git(&wt, &["checkout", "-q", "--detach"]);
    commit(&wt, "stray.txt", "on no branch");
    let stray = git(&wt, &["rev-parse", "--short=7", "HEAD"]);
    git(&wt, &["checkout", "-q", &branch]);
    let said = kept(&f, &wt);
    assert!(
        said.contains(&format!("commit {stray} is on no branch")),
        "{said}"
    );
    let (said, code) = night(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 1, "{said}");
    let (told, code) = type_in(&f, &printed(&said, "git ")[0]);
    assert_eq!(code, 0, "{told}");
    let said = kept(&f, &wt);
    let (told, code) = type_in(&f, &printed(&said, "ns integrate")[0]);
    assert_eq!(code, 0, "{said}: {told}");
    assert!(!wt.exists(), "{told}");
}

#[cfg(unix)]
#[test]
fn a_file_kept_in_build_output_is_named_and_the_last_command_removes_the_rest() {
    use crate::review_paths::{printed, type_in};
    let f = shift("cleanup-inside", ONE);
    crate::support::write_record(f.project.join(".git/info/exclude"), "build/\n").expect("ignored");
    let start = ["start-agent", "--item", "aa11", "--custom", "quick"];
    let (said, code) = night(&f, &start);
    assert_eq!(code, 0, "{said}");
    ended(&agent(&f, "builder-aa11"));
    let wt = worktree(&agent(&f, "builder-aa11").join("shift-worktree"));
    fs::create_dir_all(wt.join("build/out")).expect("made");
    crate::support::write_record(wt.join("build/out/app.o"), "built").expect("written");
    crate::support::write_record(wt.join("build/notes.md"), "mine").expect("written");
    // A Builder without a commit is not started anew over it either.
    let (said, code) = night(&f, &start);
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("ended with no work"), "{said}");
    ended(&agent(&f, "builder-aa11"));
    assert!(wt.join("build/notes.md").is_file());

    commit(&wt, "b.txt", "a change");
    never_told(&f);
    let (said, code) = night(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("keeps files Git ignores in") && said.contains("build/notes.md"),
        "{said}"
    );
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(
        said.contains("exist nowhere else: build/notes.md"),
        "{said}"
    );
    let (told, code) = type_in(&f, &printed(&said, "git ")[0]);
    assert_eq!(code, 0, "{told}");
    assert!(!wt.exists());
}

/// Keep `patterns` out of what Git sees in the project's repository.
pub fn ignore(f: &Fixture, patterns: &str) {
    crate::support::write_record(f.project.join(".git/info/exclude"), patterns).expect("ignored");
}

#[test]
fn sources_in_an_ignored_folder_are_named_before_the_merge_and_never_go_with_the_worktree() {
    let f = shift("cleanup-sources", ONE);
    ignore(&f, "build/\ncoverage/\n");
    let wt = built(&f);
    never_told(&f);
    for file in [
        "src/build/plan.ts",
        "src/build/theme.scss",
        "src/build/main.c",
        "src/coverage/Report.tsx",
        "build/app.o",
    ] {
        let file = wt.join(file);
        fs::create_dir_all(file.parent().expect("a folder")).expect("made");
        crate::support::write_record(file, "x\n").expect("written");
    }
    commit(&wt, "src/index.ts", "it uses them");
    let (status, _) = night(&f, &["status"]);
    assert!(
        status.contains("files Git ignores: src/build/, src/coverage/"),
        "{status}"
    );
    let (said, code) = night(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    let add = format!("`git -C \"{}\" add -f \"src/build/\"`", shown(&wt));
    let named = said.find(": src/build/, src/coverage/; ");
    assert!(
        named < said.find("ok the work merged") && named.is_some() && said.contains(&add),
        "{said}"
    );
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(
        said.contains("exist nowhere else: src/build/, src/coverage/"),
        "{said}"
    );

    git(&wt, &["add", "-f", "src"]);
    git(
        &wt,
        &[
            "-c",
            "user.name=B",
            "-c",
            "user.email=b@example.com",
            "commit",
            "-qm",
            "the rest",
        ],
    );
    let (said, code) = night(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
    let own = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-worktree");
    assert!(worktree(&own).join("src/build/plan.ts").is_file());
}

#[test]
fn a_file_the_agent_wrote_into_build_output_is_its_own_and_no_secret_is_offered_to_git() {
    let f = shift("cleanup-wrote", ONE);
    ignore(&f, "build/\n.env\ndata.json\n");
    let wt = built(&f);
    never_told(&f);
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    fs::create_dir_all(wt.join("build")).expect("made");
    for file in ["build/plan.js", "build/app.js"] {
        crate::support::write_record(wt.join(file), "x\n").expect("written");
    }
    let payload = serde_json::json!({
        "session_id": "s1", "hook_event_name": "PostToolUse", "tool_name": "Write",
        "cwd": wt, "tool_input": { "file_path": wt.join("build/plan.js"), "content": "x\n" },
    })
    .to_string();
    let call = HookCall {
        host: "claude",
        hook: "pulse",
        payload: &payload,
        env: &|project| vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())],
    };
    let (_, err, code) = native_hook(&f, &call);
    assert_eq!(code, 0, "{err}");
    crate::support::write_record(wt.join(".env"), "KEY=1\n").expect("a key");
    let (said, code) = night(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(": build/plan.js, .env; ") && said.contains("add -f \"build/plan.js\"`"),
        "{said}"
    );
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(
        said.contains("build/plan.js") && !said.contains("app.js"),
        "{said}"
    );
    // With nothing but a key there, no command adds it.
    fs::remove_file(wt.join("build/plan.js")).expect("removed");
    let (said, code) = night(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(": .env\n") && !said.contains("add -f"),
        "{said}"
    );
}

#[test]
fn another_cleanup_at_work_is_no_error() {
    let f = shift("cleanup-twice", ONE);
    let wt = built(&f);
    tick(&f, "night", "aa11");
    let lock = site(&f, "night").path("worktree-cleanup").expect("a lock");
    let held = nightshift_application::system::lock::PidLock::acquire(&lock, 1).expect("held");
    let (said, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("ok another cleanup of this shift's worktrees is at work"),
        "{said}"
    );
    let (said, code) = night(&f, &["integrate", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("ok another cleanup") && !said.contains("warn"),
        "{said}"
    );
    drop(held);
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(!wt.exists(), "{said}");
}

#[test]
fn the_pulse_after_a_tick_starts_it_and_it_is_no_progress() {
    let f = shift(
        "cleanup-pulse",
        "- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n",
    );
    let wt = built(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    let before = progress::read(&site(&f, "night")).snapshot;
    let call = HookCall {
        host: "claude",
        hook: "pulse",
        payload: r#"{"session_id":"s1","hook_event_name":"PostToolUse","tool_name":"Read","tool_input":{}}"#,
        env: &|project| vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())],
    };
    let (_, err, code) = native_hook(&f, &call);
    assert_eq!(code, 0, "{err}");
    let deadline = Instant::now() + Duration::from_secs(30);
    let gone = || log(&f, "night").contains("removed the worktree of the Builder of item aa11");
    while !gone() {
        assert!(Instant::now() < deadline, "{err}{}", log(&f, "night"));
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!wt.exists());
    let now = progress::read(&site(&f, "night"));
    assert!(now.snapshot.unread.is_empty(), "{:?}", now.snapshot.unread);
    assert!(
        now.since(&before).proven_still(),
        "{:?}",
        now.since(&before)
    );
}

#[test]
fn archive_tries_again_and_names_what_stays() {
    let f = started("cleanup-archive", TWO);
    for item in ["aa11", "bb22"] {
        hand_out(&f, item, &["--custom", "quick"]);
        ended(&runtime(&f, &format!("builder-{item}")));
    }
    let (api, web) = (
        place(&f, "builder-aa11", "api"),
        place(&f, "builder-aa11", "web"),
    );
    let second = place(&f, "builder-bb22", "web");
    commit(&api, "b.txt", "a change");
    commit(&second, "c.txt", "never merged");
    crate::support::write_record(web.join("notes.txt"), "mine\n").expect("unsaved");
    tick(&f, "later", "aa11");
    tick(&f, "later", "bb22");
    let (said, _) = ns(&f, &["integrate", "--item", "aa11", "--repository", "api"]);
    assert!(api.is_dir() && web.is_dir(), "{said}");
    let policy =
        crate::support::read_record(runtime(&f, "").join("shift-policy.json")).expect("the policy");
    let policy: serde_json::Value = serde_json::from_str(&policy).expect("it reads");
    let id = policy["shiftId"].as_str().expect("an id").to_owned();
    fs::remove_file(web.join("notes.txt")).expect("moved away");
    fs::remove_file(runtime(&f, "").join(".shift-armed")).expect("disarmed");
    f.file("shifts/later/runtime/.ended", &format!("shiftId={id}\n"));
    let (said, code) = ns(&f, &["archive-receipts"]);
    assert_eq!(code, 0, "{said}");
    assert!(!api.exists() && !web.exists(), "{said}");
    assert!(second.join("c.txt").is_file(), "{said}");
    assert!(
        said.contains("kept the worktree of the Builder of item bb22 in web, ")
            && said.contains(" is not in feat/later"),
        "{said}"
    );
    for top in ["api", "web app"] {
        let top = f.project.join(top);
        assert!(git(&top, &["branch", "--list", BRANCH]).contains(BRANCH));
    }
    let filed = f
        .project
        .join(".nightshift/archive/later/agents/builder-aa11/runtime/repository-worktrees/api");
    let record = crate::support::read_record(&filed).expect("its record is filed");
    assert!(record.contains(&format!("branch={BRANCH}\n")), "{record}");
}

/// The branch stays when the owner removes the worktree, and the edits do not.
#[test]
fn archive_names_edits_nobody_committed_and_the_draft_says_where_the_work_is() {
    let f = shift("cleanup-edits", ONE);
    let wt = built(&f);
    crate::support::write_record(wt.join("left.txt"), "half\n").expect("an edit");
    f.file("shifts/night/STOP", "");
    let (said, code) = night(&f, &["archive-receipts", "--carry-forward"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("left.txt") && said.contains("commit or take away each one"),
        "{said}"
    );
    assert!(wt.join("left.txt").is_file());
    let drafts = fs::read_dir(f.project.join(".nightshift/staging/drafts")).expect("the drafts");
    let draft = drafts
        .map(|e| crate::support::read_record(e.expect("an entry").path()).expect("a draft"))
        .find(|text| text.contains("# One"))
        .expect("the item's draft");
    let branch = git(&wt, &["branch", "--show-current"]);
    assert!(
        draft.contains("- Built and not merged: ") && draft.contains(branch.trim()),
        "{draft}"
    );
}

#[test]
fn a_commit_the_branch_does_not_hold_keeps_a_merged_worktree() {
    let f = shift("cleanup-stray", ONE);
    let wt = built(&f);
    let branch = git(&wt, &["branch", "--show-current"]);
    // Taken back and committed again with the same files, nothing is lost.
    commit(&wt, "c.txt", "a first try");
    git(&wt, &["reset", "-q", "--soft", "HEAD~1"]);
    git(&wt, &["commit", "-q", "-m", "said better"]);
    merged(&f);
    tick(&f, "night", "aa11");

    let stray = |how: &[&str], back: &[&str]| {
        git(&wt, how);
        commit(&wt, "stray.txt", how.last().expect("a word"));
        let made = git(&wt, &["rev-parse", "--short=7", "HEAD"]);
        git(&wt, back);
        let said = kept(&f, &wt);
        assert!(said.contains(&format!("commit {made} is on ")), "{said}");
        made
    };
    let lost = stray(
        &["checkout", "-q", "--detach"],
        &["checkout", "-q", &branch],
    );
    git(&wt, &["branch", "kept", &lost]);
    let said = kept(&f, &wt);
    assert!(said.contains("is on branch kept"), "{said}");
    stray(&["checkout", "-q"], &["reset", "-q", "--hard", "HEAD~1"]);
    let (status, _) = night(&f, &["status"]);
    assert!(status.contains("(taken back)"), "{status}");
}

#[test]
fn a_private_ignored_file_keeps_it_and_nightshifts_own_link_does_not() {
    let f = shift("cleanup-private", ONE);
    crate::support::write_record(
        f.project.join(".git/info/exclude"),
        "notes.local\n.nightshift-link\n",
    )
    .expect("ignored");
    let wt = built(&f);
    never_told(&f);
    merged(&f);
    tick(&f, "night", "aa11");
    let home = f.project.display().to_string();
    crate::support::write_record(wt.join(".nightshift-link"), format!("{home}\n"))
        .expect("the link");
    crate::support::write_record(wt.join("notes.local"), "the only copy\n")
        .expect("a private file");
    let said = kept(&f, &wt);
    assert!(said.contains("exist nowhere else: notes.local"), "{said}");
    fs::remove_file(wt.join("notes.local")).expect("moved away");
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(!wt.exists(), "{said}");
}

#[test]
fn a_copied_in_file_is_the_builders_work_only_once_it_changed_there() {
    let f = shift("cleanup-copied-again", ONE);
    crate::support::write_record(f.project.join(".env"), "KEY=1\n").expect("the owner's file");
    crate::support::write_record(f.project.join(".git/info/exclude"), ".env\n").expect("ignored");
    crate::support::write_record(f.project.join("local.txt"), "mine\n").expect("the owner's file");
    let policy = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-policy.json");
    let copies = "\"copyIn\": [\".env\", \"local.txt\"]";
    edit(&policy, "\"copyIn\": []", copies);
    let again = || {
        let (said, code) = night(&f, &["start-agent", "--item", "aa11", "--custom", "quick"]);
        assert_eq!(code, 0, "{said}");
        ended(&agent(&f, "builder-aa11"));
        said
    };
    again();
    let read = agent(&f, "builder-aa11").join("events/allowance-m1.jsonl");
    crate::support::write_record(&read, "{}\n").expect("what its host said is left");
    let said = again();
    assert!(said.contains("it had ended with no work"), "{said}");
    assert!(read.is_file(), "what its host said outlives its folder");
    let wt = worktree(&agent(&f, "builder-aa11").join("shift-worktree"));
    for (file, was) in [(".env", "KEY=1\n"), ("local.txt", "mine\n")] {
        crate::support::write_record(wt.join(file), "changed\n").expect("changed there");
        let said = again();
        assert!(!said.contains("ended with no work"), "{file}: {said}");
        let text = crate::support::read_record(wt.join(file)).expect("still there");
        assert_eq!(text, "changed\n", "{file}");
        let (status, _) = night(&f, &["status"]);
        assert!(status.contains("integration Builder"), "{status}");
        crate::support::write_record(wt.join(file), was).expect("as it was");
    }
}

#[test]
fn a_worktree_being_read_stays_and_one_goes_without_the_shifts_own() {
    let f = shift("cleanup-read", ONE);
    let wt = built(&f);
    let start = [
        "start-agent",
        "--item",
        "aa11",
        "--custom",
        "slow",
        "--review",
    ];
    let (said, code) = night(&f, &start);
    assert_eq!(code, 0, "{said}");
    merged_by_hand(&f, &wt);
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(
        said.contains("still used by the Reviewer of item aa11"),
        "{said}"
    );
    night(&f, &["stop-shift", "--shift", "night-review-aa11"]);

    // Every answer is read from the repository once the shift's own worktree is gone.
    let own = worktree(
        &f.project
            .join(".nightshift/shifts/night/runtime/shift-worktree"),
    );
    git(&own, &["checkout", "-q", "--detach"]);
    commit(&wt, "more.txt", "not merged");
    git(
        &f.project,
        &["worktree", "remove", "--force", &own.display().to_string()],
    );
    let said = kept(&f, &wt);
    assert!(said.contains(" is not in shift/"), "{said}");
    let branch = git(&wt, &["branch", "--show-current"]);
    let into = branch.trim_end_matches("-builder-aa11");
    git(&f.project, &["branch", "-f", into, &branch]);
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(!wt.exists(), "{said}");
}

#[test]
fn a_judges_reading_frees_no_candidate_and_a_verdict_on_the_merged_work_does() {
    let f = shift(
        "cleanup-judged",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Review: claude model opus\n  - Candidates: 2\n    - quick\n    - quick\n  - Judge: coordinator\n",
    );
    let both = ["1", "2"].map(|n| {
        let args = [
            "start-agent",
            "--item",
            "aa11",
            "--custom",
            "quick",
            "--candidate",
            n,
        ];
        let (said, code) = night(&f, &args);
        assert_eq!(code, 0, "{said}");
        let of = agent(&f, &format!("builder{n}-aa11"));
        ended(&of);
        let wt = worktree(&of.join("shift-worktree"));
        commit(&wt, "b.txt", n);
        wt
    });
    let judge = [
        "start-agent",
        "--item",
        "aa11",
        "--custom",
        "quick",
        "--judge",
        "1",
    ];
    night(&f, &judge);
    ended(&agent(&f, "judge1-aa11"));
    let verdict = ["competition", "judge", "--item", "aa11", "--candidate", "1"];
    let (said, code) = night(&f, &[&verdict[..], &["--why", "Best."]].concat());
    assert_eq!(code, 0, "{said}");
    merged_by_hand(&f, &both[0]);
    tick(&f, "night", "aa11");
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(both[0].is_dir() && both[1].is_dir(), "{said}");
    assert!(said.contains("a review is still pending"), "{said}");
    reopen(&f);
    let (said, code) = night(
        &f,
        &[
            "start-agent",
            "--item",
            "aa11",
            "--custom",
            "quick",
            "--review",
        ],
    );
    assert_eq!(code, 0, "{said}");
    ended(&agent(&f, "review-aa11"));
    review(&f, &["finish"]);
    tick(&f, "night", "aa11");
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(!both[0].exists() && both[1].is_dir(), "{said}");
}

/// Set `disk.<name>` in the project's rules.
fn disk(f: &Fixture, name: &str, from: &str, to: &str) {
    edit(
        &f.project.join(".nightshift/rules.json"),
        &format!("\"{name}\": {from}"),
        &format!("\"{name}\": {to}"),
    );
}

/// Archive the shift `night`, which nobody works on any more.
pub fn archived(f: &Fixture) -> String {
    f.file("shifts/night/STOP", "");
    let (said, code) = night(f, &["archive-receipts", "--carry-forward"]);
    assert_eq!(code, 0, "{said}");
    said
}

/// What `ns release-worktrees --worktree` says of `path`, with `more`, and how it ends.
pub fn chosen(f: &Fixture, path: &Path, more: &[&str]) -> (String, i32) {
    let path = path.display().to_string();
    let mut args = vec!["release-worktrees", "--worktree", &path];
    args.extend(more);
    let (out, err, code) = ns_with(f, &args, &[("NIGHTSHIFT_SHIFT", String::new())]);
    (format!("{out}{err}"), code)
}

/// The approval the answer `said` gives for what would be lost.
pub fn approval(said: &str) -> String {
    let (_, rest) = said.split_once("--losing ").expect("an approval");
    rest.split_whitespace().next().expect("a word").to_owned()
}

#[test]
fn what_the_project_makes_again_keeps_no_worktree_and_anything_else_does() {
    let f = shift("cleanup-again", ONE);
    ignore(&f, ".env\nreports/latest.json\n.scan/\nout/observed/\n");
    disk(
        &f,
        "madeAgain",
        "[]",
        "[\"reports/latest.json\", \".scan/\", \"out/observed\"]",
    );
    let wt = built(&f);
    never_told(&f);
    for file in [
        "reports/latest.json",
        ".scan/report.txt",
        "out/observed/1.md",
    ] {
        let at = wt.join(file);
        fs::create_dir_all(at.parent().expect("a folder")).expect("made");
        crate::support::write_record(at, "made again\n").expect("written");
    }
    crate::support::write_record(wt.join(".env"), "KEY=1\n").expect("written");
    merged(&f);
    tick(&f, "night", "aa11");
    let said = kept(&f, &wt);
    assert!(
        said.contains(".env") && !said.contains("latest.json"),
        "{said}"
    );
    assert!(wt.join("reports/latest.json").is_file(), "it stays whole");

    fs::remove_file(wt.join(".env")).expect("moved away");
    let (said, code) = night(&f, &["release-worktrees"]);
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
}

#[test]
fn the_owner_takes_away_what_an_archived_shift_left_once_the_loss_is_named() {
    let f = shift("cleanup-loss", ONE);
    ignore(&f, ".env\n");
    let wt = built(&f);
    crate::support::write_record(wt.join(".env"), "KEY=1\n").expect("written");
    crate::support::write_record(wt.join("half.txt"), "half\n").expect("an edit");
    let branch = git(&wt, &["branch", "--show-current"]);
    let commit = git(&wt, &["rev-parse", "HEAD"]);

    let said = archived(&f);
    assert!(
        said.contains("kept the worktree of the Builder of item aa11")
            && said.contains("; it takes "),
        "{said}"
    );
    let (said, code) = chosen(&f, &wt, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("\n  .env\n  half.txt\n"), "{said}");
    let seen = approval(&said);

    // Something was written since it was shown, so the answer no longer covers what would go.
    crate::support::write_record(wt.join("half.txt"), "half and more\n").expect("an edit");
    let (said, code) = chosen(&f, &wt, &["--losing", &seen]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("changed since it was shown"), "{said}");
    assert!(
        wt.join(".env").is_file() && wt.join("half.txt").is_file(),
        "{said}"
    );

    let (said, _) = chosen(&f, &wt, &[]);
    let (said, code) = chosen(&f, &wt, &["--losing", &approval(&said)]);
    assert_eq!(code, 0, "{said}");
    assert!(!wt.exists(), "{said}");
    assert_eq!(
        git(&f.project, &["rev-parse", &branch]),
        commit,
        "its branch stays"
    );
}

/// Two candidates of item aa11 with a commit each, the second one's work merged and taken.
fn compared(name: &str) -> (Fixture, [PathBuf; 2]) {
    let f = shift(
        name,
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Candidates: 2\n    - quick\n    - quick\n",
    );
    let (said, code) = night(&f, &["competition", "start", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    let both = ["builder1-aa11", "builder2-aa11"].map(|name| {
        ended(&agent(&f, name));
        let wt = worktree(&agent(&f, name).join("shift-worktree"));
        commit(&wt, "b.txt", name);
        wt
    });
    let judge = [
        "competition",
        "judge",
        "--item",
        "aa11",
        "--candidate",
        "2",
        "--why",
        "Best.",
    ];
    let (said, code) = night(&f, &judge);
    assert_eq!(code, 0, "{said}");
    (f, both)
}

#[test]
fn a_candidate_not_taken_goes_with_the_archive_and_its_branch_stays() {
    let (f, both) = compared("cleanup-not-taken");
    merged_by_hand(&f, &both[1]);
    tick(&f, "night", "aa11");
    let (said, _) = night(&f, &["release-worktrees"]);
    assert!(both[0].is_dir() && !both[1].exists(), "{said}");
    let branch = git(&both[0], &["branch", "--show-current"]);
    let commit = git(&both[0], &["rev-parse", "HEAD"]);
    let said = archived(&f);
    assert!(!both[0].exists(), "{said}");
    assert!(
        said.contains("removed the worktree of Builder 1 of item aa11")
            && said.contains("its competition took another one's work"),
        "{said}"
    );
    assert_eq!(git(&f.project, &["rev-parse", &branch]), commit);
}

#[test]
fn a_candidate_not_taken_stays_while_there_is_a_reason() {
    // The work that was taken is not merged yet.
    let (f, both) = compared("cleanup-compare-unmerged");
    let said = archived(&f);
    assert!(both[0].is_dir() && both[1].is_dir(), "{said}");

    let (f, both) = compared("cleanup-compare-edits");
    merged_by_hand(&f, &both[1]);
    crate::support::write_record(both[0].join("half.txt"), "half\n").expect("an edit");
    let said = archived(&f);
    assert!(both[0].join("half.txt").is_file(), "{said}");
    assert!(said.contains("half.txt"), "{said}");

    let (f, both) = compared("cleanup-compare-kept");
    disk(&f, "keepNotTaken", "false", "true");
    merged_by_hand(&f, &both[1]);
    let said = archived(&f);
    assert!(both[0].is_dir(), "{said}");
    let (said, code) = chosen(&f, &both[0], &[]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("no file would be lost with it"), "{said}");
    let (said, code) = chosen(&f, &both[0], &["--losing", &approval(&said)]);
    assert_eq!(code, 0, "{said}");
    assert!(!both[0].exists(), "{said}");
}
