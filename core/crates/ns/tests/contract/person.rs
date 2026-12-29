//! `ns person` keeps the person's name and their computer's in their own folder, and each record
//! they write names them by it: a decision, a review, a plan's record and a started shift.

use std::path::Path;
use std::process::Command;

use nightshift_application::planning::plan_record;
use nightshift_domain::person::Actor;
use nightshift_domain::review::{self, Verdict};
use nightshift_domain::{decision, record};

use crate::support::{native, Fixture};

const RULES: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
const DONE: &str = "# Punch List — done\n\n## Items\n\n- [x] **1. Keep the heading.** <!-- id: aa11 -->\n  - Done when:\n    1. The export keeps its heading.\n";
const PLAN: &str = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: bb22 -->\n";
const QUESTION: &str = "---\nkind: decision\nrun: done\nstatus: open\ncreated: 2026-12-10 09:00 (UTC+04:00)\n---\n# Ship it?\n\nSome context.\n";

const SHIP: &str = "shifts/done/inbox/decisions/ship-it-rr22.md";
const RENAME: &str = "shifts/done/inbox/decisions/rename-ss33.md";
const REVIEW: &str = "shifts/done/receipts/01-keep-the-heading-aa11/review.md";

fn git(f: &Fixture, args: &[&str]) {
    let done = Command::new("git")
        .args(args)
        .current_dir(&f.project)
        .status()
        .expect("git runs")
        .success();
    assert!(done, "git {args:?}");
}

/// A repository whose Git user is Git Name, with a finished shift, two open questions and a
/// waiting plan.
fn site(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("rules.json", RULES);
    f.file("shifts/done/punch-list.md", DONE);
    f.file(
        "shifts/done/receipts/01-keep-the-heading-aa11.md",
        "# 1. Keep the heading.\n\n<!-- item: 1. Keep the heading. -->\n",
    );
    f.file(SHIP, QUESTION);
    f.file(RENAME, QUESTION);
    f.file("plans/night-work/punch-list.md", PLAN);
    crate::support::write_record(f.project.join(".gitignore"), ".nightshift/\n.home/\n")
        .expect("an ignore");
    git(&f, &["init", "-q", "-b", "main"]);
    git(&f, &["config", "user.name", "Git Name"]);
    git(&f, &["add", ".gitignore"]);
    git(&f, &["commit", "-q", "-m", "start"]);
    f
}

fn ns(f: &Fixture, verb: &str, args: &[&str]) -> String {
    let at = f.project.display().to_string();
    let project = ["--project", at.as_str()];
    let (out, err, code) = native(f, verb, &[args, &project[..]].concat());
    assert_eq!(code, 0, "{verb} {args:?}: {out}{err}");
    out
}

/// `ns person` with signing off and no key, after the name lines.
fn with_signing_off(names: &str) -> String {
    format!(
        "{names}sign off\ndecisions off\nplans off\nstarts off\nreviews off\nfingerprint none\n"
    )
}

fn state(f: &Fixture, rel: &str) -> std::path::PathBuf {
    f.project.join(".nightshift").join(rel)
}

fn read(f: &Fixture, rel: &str) -> String {
    crate::support::read_record(state(f, rel)).unwrap_or_default()
}

/// Who the last line of a plan's record names, for what it says they did.
fn last_line(record: &Path) -> Option<(String, Actor)> {
    plan_record::lines(record)
        .pop()
        .map(|line| (line.action, line.who))
}

#[test]
fn a_name_is_set_changed_and_taken_off_in_the_persons_own_folder() {
    let f = site("person-set");
    assert_eq!(
        ns(&f, "person", &[]),
        with_signing_off("name not set\ncomputer not set\ngit Git Name\n")
    );
    assert_eq!(
        ns(
            &f,
            "person",
            &["--name", " Ada  Lovelace ", "--computer", "laptop"]
        ),
        with_signing_off("name Ada Lovelace\ncomputer laptop\ngit Git Name\n")
    );
    assert!(f
        .project
        .join(".home/.config/nightshift/person.json")
        .is_file());
    assert_eq!(read(&f, "rules.json"), RULES);

    // A name that would split a record's line is refused, and changes nothing.
    let (out, _, code) = native(&f, "person", &["--name", "Ada · laptop"]);
    assert_eq!(code, 1, "{out}");
    // One left out stays; an empty one is taken off.
    assert_eq!(
        ns(&f, "person", &["--computer", ""]),
        with_signing_off("name Ada Lovelace\ncomputer not set\ngit Git Name\n")
    );
    assert_eq!(
        ns(&f, "person", &["--name", ""]),
        with_signing_off("name not set\ncomputer not set\ngit Git Name\n")
    );
}

#[test]
fn what_a_person_does_carries_the_name_they_set_and_their_computer() {
    let f = site("person-records");
    let ada = Actor::new("Ada", "laptop");
    ns(&f, "person", &["--name", "Ada", "--computer", "laptop"]);

    ns(&f, "decide", &["rr22", "approve"]);
    assert_eq!(decision::answerer(&read(&f, SHIP)), ada);

    ns(
        &f,
        "review",
        &["accept", "--shift", "done", "--item", "aa11"],
    );
    let reviewed = review::parse(&read(&f, REVIEW));
    assert!(
        matches!(&reviewed.verdicts[..], [Verdict::Accepted { by, .. }] if *by == ada),
        "{reviewed:?}"
    );

    let waiting = state(&f, "plans/night-work/plan-record.md");
    ns(
        &f,
        "plan-record",
        &["--plan", "night-work", "--action", "approved"],
    );
    assert_eq!(last_line(&waiting), Some(("approved".into(), ada.clone())));

    // Naming somebody else wins for the one command, and their computer is not hers.
    ns(&f, "decide", &["ss33", "approve", "--by", "Bo"]);
    assert_eq!(decision::answerer(&read(&f, RENAME)), Actor::new("Bo", ""));

    let (out, err, _) = native(
        &f,
        "start-shift",
        &["--plan", "Night Work", "--host", "claude"],
    );
    assert_eq!(
        last_line(&state(&f, "shifts/night-work/plan-record.md")),
        Some(("started".into(), ada)),
        "{out}{err}"
    );
}

#[test]
fn a_person_who_set_nothing_is_named_as_git_names_them() {
    let f = site("person-git");
    let git_name = Actor::new("Git Name", "");
    ns(&f, "decide", &["rr22", "approve"]);
    let answered = read(&f, SHIP);
    assert_eq!(decision::answerer(&answered), git_name);
    assert_eq!(record::get(&answered, "computer"), "");
    ns(
        &f,
        "plan-record",
        &["--plan", "night-work", "--action", "approved"],
    );
    assert_eq!(
        last_line(&state(&f, "plans/night-work/plan-record.md")),
        Some(("approved".into(), git_name))
    );
}
