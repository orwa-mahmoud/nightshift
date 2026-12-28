//! What a review must have said before work goes into the shift: a Reviewer's own verdict on the
//! work as it stands, with every finding fixed and read again or set aside, whoever built the work;
//! and the steps of it the shift's timeline replays.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_application::crew::review_steps::{steps_in, Told};
use nightshift_domain::shift_records::AgentRole;
use serde_json::json;

use crate::reading::{ended, git};
use crate::support::Fixture;
use crate::workspace_shift::{commit, hand_out, ns, place, runtime, started};

const REVIEWED: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n  - Review: claude model opus\n";

fn built(f: &Fixture) -> PathBuf {
    let (said, code) = hand_out(f, "aa11", &["--custom", "quick"]);
    assert_eq!(code, 0, "{said}");
    ended(&runtime(f, "builder-aa11"));
    place(f, "builder-aa11", "web")
}

/// A review of the item that ended without a verdict.
fn read(f: &Fixture, number: &str) {
    let (said, code) = hand_out(f, "aa11", &["--custom", "quick", "--review"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(&format!("ok agent later-review{number}-aa11:")),
        "{said}"
    );
    ended(&runtime(f, &format!("review{number}-aa11")));
}

/// `ns review` as the Reviewer `number` runs it.
fn say(f: &Fixture, number: &str, rest: &[&str]) -> String {
    let reviewer = format!("later-review{number}-aa11");
    let mut args = vec!["review", rest[0], "--shift", &reviewer, "--item", "aa11"];
    args.extend(&rest[1..]);
    let (said, code) = ns(f, &args);
    assert_eq!(code, 0, "{said}");
    said
}

fn integrate(f: &Fixture, rest: &[&str]) -> (String, i32) {
    let mut args = vec!["integrate", "--item", "aa11"];
    args.extend(rest);
    ns(f, &args)
}

/// Refused, with `why` in its words and nothing of `file` in the shift.
fn refused(f: &Fixture, rest: &[&str], why: &str) -> String {
    let (said, code) = integrate(f, rest);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(why), "{why}: {said}");
    assert!(!place(f, "", "web").join("b.txt").exists(), "{said}");
    said
}

fn steps(f: &Fixture) -> Vec<Told> {
    steps_in(&runtime(f, "").join("events"))
}

fn keys(f: &Fixture) -> Vec<&'static str> {
    steps(f).iter().map(|t| t.step.key()).collect()
}

#[test]
fn work_is_merged_once_every_finding_is_fixed_and_read_again_or_set_aside() {
    let f = started("verdict-findings", REVIEWED);
    let web = built(&f);
    commit(&web, "b.txt", "a change");
    read(&f, "");
    refused(
        &f,
        &[],
        "web was read by the Reviewer of item aa11, whose review ended without a verdict",
    );

    say(
        &f,
        "",
        &["finding", "--what", "It loses the file", "--serious"],
    );
    say(&f, "", &["finding", "--what", "A name"]);
    let said = say(&f, "", &["finish"]);
    assert!(said.contains("changes requested, 2 open"), "{said}");
    let said = refused(
        &f,
        &[],
        "refuse finding 1 of review 1 is open, serious: It loses the file",
    );
    assert!(
        said.contains("ns review set-aside --item aa11 --review 1 --finding 1"),
        "{said}"
    );
    // Saying that no review could be made settles no finding.
    refused(
        &f,
        &["--without-review", "in a hurry"],
        "finding 1 of review 1",
    );

    // Read again with nothing changed, a finding still stands.
    read(&f, "2");
    let said = say(&f, "2", &["finish"]);
    assert!(
        said.contains("warn finding 1 of review 1, 2 of review 1"),
        "{said}"
    );
    refused(&f, &[], "finding 1 of review 1 is open");

    let (said, code) = hand_out(
        &f,
        "aa11",
        &["--custom", "quick", "--follow-up", "Keep the file."],
    );
    assert_eq!(code, 0, "{said}");
    ended(&runtime(&f, "builder-aa11"));
    commit(&web, "c.txt", "the fix");
    refused(
        &f,
        &[],
        "web changed since the Reviewer of item aa11 (review 2) read it",
    );
    read(&f, "3");
    let told = crate::support::read_record(runtime(&f, "review3-aa11").join("worker-output.log"))
        .expect("what it was told");
    assert!(told.contains("1.1 It loses the file"), "{told}");
    assert!(told.contains("ns review finish --item aa11"), "{told}");
    say(&f, "3", &["finding", "--what", "A matter of taste"]);
    say(&f, "3", &["finish"]);
    let said = refused(&f, &[], "finding 1 of review 3 is open, minor");
    assert!(
        !said.contains("of review 1"),
        "fixed and read again: {said}"
    );
    let (said, code) = ns(
        &f,
        &[
            "review",
            "set-aside",
            "--item",
            "aa11",
            "--review",
            "3",
            "--finding",
            "1",
            "--why",
            "the name is the project's own",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{said}");
    assert!(place(&f, "", "web").join("c.txt").is_file());
    let pages: Vec<PathBuf> = fs::read_dir(f.project.join(".nightshift/shifts/later/receipts"))
        .expect("the receipts")
        .map(|e| e.expect("an entry").path().join("reviews/review-3.md"))
        .filter(|p| p.is_file())
        .collect();
    let page = crate::support::read_record(&pages[0]).expect("the page");
    assert!(
        page.contains("- [x] 1. minor · A matter of taste · set aside by the Coordinator: the name is the project's own\n"),
        "{page}"
    );
}

#[test]
fn every_step_of_a_review_is_recorded_for_the_timeline() {
    let f = started("verdict-steps", REVIEWED);
    let web = built(&f);
    commit(&web, "b.txt", "a change");
    assert!(steps(&f).is_empty(), "nothing of a review yet");
    read(&f, "");
    say(
        &f,
        "",
        &["finding", "--what", "It loses the file", "--serious"],
    );
    say(&f, "", &["finish"]);
    hand_out(&f, "aa11", &["--custom", "quick", "--follow-up", "Fix it."]);
    ended(&runtime(&f, "builder-aa11"));
    commit(&web, "b.txt", "the fix");
    read(&f, "2");
    say(&f, "2", &["finish"]);
    // Asking twice says it once.
    say(&f, "2", &["finish"]);
    let own = place(&f, "", "web");
    commit(&own, "b.txt", "in the way");
    integrate(&f, &[]);
    integrate(&f, &[]);
    crate::support::write_record(own.join("b.txt"), "both\n").expect("settled");
    git(&own, &["commit", "-q", "-a", "--no-edit"]);
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{said}");
    let (said, code) = integrate(&f, &["--check-failed", "npm test"]);
    assert_eq!(code, 0, "{said}");

    assert_eq!(
        keys(&f),
        [
            "asked",
            "ended",
            "findings",
            "changesRequested",
            "fixStarted",
            "fixed",
            "askedAgain",
            "ended",
            "approved",
            "mergeFailed",
            "integrated",
            "checkFailed",
        ]
    );
    let all = steps(&f);
    let words: Vec<String> = all
        .iter()
        .map(|t| t.role.map_or_else(String::new, AgentRole::word))
        .collect();
    assert_eq!(
        words,
        [
            "review", "review", "review", "review", "builder", "builder", "review2", "review2",
            "review2", "", "", ""
        ]
    );
    assert_eq!(all[2].data["serious"], json!(true));
    assert_eq!(all[6].data["round"], json!(2));
    let (asked, again) = (&all[0].data["revisions"], &all[6].data["revisions"]);
    assert!(asked["web"].is_string() && asked["web"] != again["web"]);
    assert_eq!(asked["api"], again["api"]);

    // One that is stopped was cancelled, and says so once.
    commit(&web, "d.txt", "more");
    hand_out(&f, "aa11", &["--custom", "slow", "--review"]);
    ns(&f, &["stop-shift", "--shift", "later-review3-aa11"]);
    assert_eq!(keys(&f)[12..], ["askedAgain", "cancelled"]);
}

#[test]
fn what_the_coordinator_built_passes_the_same_review() {
    let two = format!("{REVIEWED}- [ ] **2. Two.** <!-- id: bb22 -->\n");
    let f = started("verdict-own", &two);
    let own = place(&f, "", "web");
    commit(&own, "a.txt", "the coordinator's own");
    refused(&f, &[], "refuse web was not reviewed yet");
    read(&f, "");
    say(&f, "", &["finding", "--what", "Not so", "--serious"]);
    say(&f, "", &["finish"]);
    refused(&f, &[], "finding 1 of review 1 is open");
    commit(&own, "c.txt", "the coordinator's fix");
    let said = refused(
        &f,
        &[],
        "refuse web changed since the Reviewer of item aa11 read it",
    );
    assert!(said.contains("the coordinator's fix"), "{said}");
    read(&f, "2");
    say(&f, "2", &["finish"]);

    // Another item's merge is no change of this one.
    hand_out(&f, "bb22", &["--custom", "quick"]);
    ended(&runtime(&f, "builder-bb22"));
    commit(
        &place(&f, "builder-bb22", "web"),
        "other.txt",
        "another item",
    );
    let (said, code) = ns(&f, &["integrate", "--item", "bb22"]);
    assert_eq!(
        code, 0,
        "an item that asks for no review needs none: {said}"
    );
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        keys(&f),
        [
            "asked",
            "ended",
            "findings",
            "changesRequested",
            "fixed",
            "askedAgain",
            "ended",
            "approved",
            "integrated",
            "integrated",
        ]
    );
    let by: Vec<_> = steps(&f).into_iter().map(|t| (t.item, t.role)).collect();
    assert_eq!(by[4], ("aa11".to_owned(), None), "fixed by the Coordinator");
}

/// The commit the Builder of candidate `n` made in web.
fn candidate(f: &Fixture, n: &str) -> PathBuf {
    let (said, code) = hand_out(f, "aa11", &["--custom", "quick", "--candidate", n]);
    assert_eq!(code, 0, "{said}");
    let name = format!("builder{n}-aa11");
    ended(&runtime(f, &name));
    let web = place(f, &name, "web");
    commit(&web, "b.txt", &format!("by {n}"));
    web
}

#[test]
fn a_judges_reading_is_no_review_and_only_the_candidate_taken_is_merged() {
    let f = started(
        "verdict-judged",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Review: claude model opus\n  - Candidates: 2\n    - quick\n    - quick\n  - Judge: coordinator\n",
    );
    let web: &Path = &candidate(&f, "1");
    candidate(&f, "2");
    hand_out(&f, "aa11", &["--custom", "quick", "--judge", "1"]);
    ended(&runtime(&f, "judge1-aa11"));
    for rest in [&["--candidate", "2"][..], &["--candidate", "1"], &[]] {
        refused(&f, rest, "the competition of item aa11 has no verdict yet");
    }
    let judge = ["competition", "judge", "--item", "aa11", "--candidate", "1"];
    let (said, code) = ns(&f, &[&judge[..], &["--why", "it is shorter"]].concat());
    assert_eq!(code, 0, "{said}");
    refused(&f, &["--candidate", "2"], "candidate 2 was not taken");
    refused(&f, &["--candidate", "1"], "web was not reviewed yet");
    read(&f, "");
    say(&f, "", &["finish"]);
    let (said, code) = integrate(&f, &[]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        fs::read(place(&f, "", "web").join("b.txt")).ok(),
        fs::read(web.join("b.txt")).ok()
    );
}
