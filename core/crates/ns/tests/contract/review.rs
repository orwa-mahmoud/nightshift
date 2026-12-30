//! `ns review` end to end: a comment is written to the item's record and reaches the next shift
//! once; its reply shows under it with the commit; a note gets no reply; an item is accepted or
//! sent back to the place the person chose, with the reason as an added criterion.

use std::path::Path;
use std::process::Command;

use nightshift_application::project::site::Site;
use nightshift_domain::review::{self, Kind, Standing, Verdict};

use crate::support::{execute, Fixture};

const DONE: &str = "# Punch List — done\n\n## Items\n\n- [x] **1. Keep the heading.** <!-- id: aa11 -->\n  - Done when:\n    1. The export keeps its heading.\n    2. The old file still opens.\n- [ ] **2. Still open.** <!-- id: bb22 -->\n";
const NEXT: &str = "# Punch List — next\n\n## Items\n\n- [x] **1. Warm up.** <!-- id: cc33 -->\n- [ ] **2. The night's work.** <!-- id: dd44 -->\n- [ ] **3. More of it.** <!-- id: ee55 -->\n";

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("rules.json", "{}\n");
    f.file("shifts/done/punch-list.md", DONE);
    f.file("shifts/done/receipts/01-keep-the-heading-aa11.md", "# 1. Keep the heading.\n\n## Evidence\n\n![The export](./01-keep-the-heading-aa11/export.png)\n\n<!-- item: 1. Keep the heading. -->\n");
    f.file("shifts/next/punch-list.md", NEXT);
    f.file("shifts/next/runtime/.shift-armed", "");
    f.file("shifts/next/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f.file(
        "shifts/next/runtime/usage/marks.tsv",
        "1700000000\t\t\tarm\t\n1700000060\t1. Warm up.\t\ttick\t\n",
    );
    f.file("plans/later/punch-list.md", "# Punch List — later\n\n## Items\n\n- [ ] **First planned.** <!-- id: p1p1 -->\n- [ ] **Second planned.** <!-- id: p2p2 -->\n\n## Notes\n\nKept.\n");
}

fn ns(f: &Fixture, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("review")
        .arg(args[0])
        .arg("--project")
        .arg(&f.project)
        .args(&args[1..])
        .current_dir(&f.project)
        .env("HOME", &f.project)
        .env("XDG_CONFIG_HOME", f.project.join(".config"))
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("NIGHTSHIFT_SHIFT");
    execute(command, None)
}

fn record(f: &Fixture) -> review::Review {
    review::parse(&read(
        f,
        "shifts/done/receipts/01-keep-the-heading-aa11/review.md",
    ))
}

fn read(f: &Fixture, rel: &str) -> String {
    crate::support::read_record(f.project.join(".nightshift").join(rel)).unwrap_or_default()
}

const ITEM: [&str; 4] = ["--shift", "done", "--item", "aa11"];

fn with<'a>(first: &'a str, rest: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![first];
    args.extend(ITEM);
    args.extend(rest);
    args
}

#[test]
fn a_comment_reaches_the_next_shift_once_and_its_reply_shows_under_it() {
    let f = Fixture::new("review-comment");
    site(&f);
    let receipt = read(&f, "shifts/done/receipts/01-keep-the-heading-aa11.md");
    let (out, err, code) = ns(
        &f,
        &with(
            "comment",
            &[
                "--kind",
                "question",
                "--on",
                "Evidence — The export",
                "--text",
                "Is this the new heading?",
                "--by",
                "Mina",
            ],
        ),
    );
    assert_eq!(code, 0, "{out}{err}");
    let id = out
        .trim()
        .split(' ')
        .nth(2)
        .expect("the comment's id")
        .to_owned();
    assert_eq!(
        ns(
            &f,
            &with(
                "comment",
                &[
                    "--kind",
                    "note",
                    "--on",
                    "Evidence",
                    "--text",
                    "Nice picture.",
                    "--by",
                    "Mina"
                ]
            )
        )
        .2,
        0
    );
    let written = record(&f);
    assert_eq!(written.comments.len(), 2);
    assert_eq!(
        (
            written.comments[0].kind,
            written.comments[0].on.as_str(),
            written.open()
        ),
        (Kind::Question, "Evidence — The export", 1)
    );
    assert_eq!(
        read(&f, "shifts/done/receipts/01-keep-the-heading-aa11.md"),
        receipt,
        "the receipt is as it was"
    );

    // The shift that runs next is told about the question, once, however many agents worked for the
    // shift it is asked of; the note asks nothing of it.
    f.file(
        "shifts/done/agents/builder-aa11/runtime/agent",
        "parent=done\nitem=aa11\nrole=builder\n",
    );
    let next = Site::open(&f.project, Some("next".into())).expect("the site opens");
    let told = nightshift_application::host::pulse::notices_for(&next, "s1", "claude");
    assert!(told.contains("The owner asks about the receipt of '1. Keep the heading.' (shift done), on \"Evidence — The export\": Is this the new heading?"), "{told}");
    assert!(
        told.contains(&format!(
            "ns review reply --shift done --item aa11 --comment {id}"
        )),
        "{told}"
    );
    assert_eq!(
        told.matches("Is this the new heading?").count(),
        1,
        "{told}"
    );
    assert!(!told.contains("Nice picture."), "{told}");
    assert!(
        !nightshift_application::host::pulse::notices_for(&next, "s1", "claude")
            .contains("The owner asks")
    );
}

#[test]
fn a_reply_resolves_a_question_with_its_commit_and_a_note_gets_none() {
    let f = Fixture::new("review-reply");
    site(&f);
    let asked = ns(
        &f,
        &with(
            "comment",
            &[
                "--kind",
                "question",
                "--on",
                "Evidence",
                "--text",
                "Is this the new heading?",
                "--by",
                "Mina",
            ],
        ),
    )
    .0;
    let id = asked
        .trim()
        .split(' ')
        .nth(2)
        .expect("the comment's id")
        .to_owned();
    assert_eq!(
        ns(
            &f,
            &with(
                "comment",
                &[
                    "--kind",
                    "note",
                    "--on",
                    "Evidence",
                    "--text",
                    "Nice picture.",
                    "--by",
                    "Mina"
                ]
            )
        )
        .2,
        0
    );
    // Its reply resolves it, under the comment, with the commit.
    let (out, _, code) = ns(
        &f,
        &with(
            "reply",
            &[
                "--comment",
                &id,
                "--text",
                "Yes, since the fix.",
                "--commit",
                "abc1234",
            ],
        ),
    );
    assert_eq!(
        (code, out.as_str()),
        (0, format!("ok reply {id}\n").as_str())
    );
    let answered = record(&f);
    assert_eq!(answered.open(), 0);
    assert_eq!(
        (
            answered.comments[0].replies[0].text.as_str(),
            answered.comments[0].replies[0].commit.as_str()
        ),
        ("Yes, since the fix.", "abc1234")
    );
    assert!(
        answered.comments[1].replies.is_empty(),
        "a note gets no reply"
    );
    let shown = ns(&f, &with("show", &[])).0;
    assert!(
        shown.contains("- state: resolved") && shown.contains("- state: kept"),
        "{shown}"
    );
    let (out, _, code) = ns(&f, &with("reply", &["--comment", "zzzz", "--text", "x"]));
    assert!(
        code == 1 && out.contains(&id) && out.contains("(Nice picture.)"),
        "the comments there are, each with its words: {out}"
    );
    assert_eq!(
        ns(&f, &with("comment", &["--kind", "shout", "--text", "x"])).2,
        2
    );
}

#[test]
fn a_record_that_cannot_be_read_is_never_replaced() {
    let f = Fixture::new("review-unreadable");
    site(&f);
    // As an editor saves it in another encoding.
    let held = b"# Review of 1. Keep the heading.\n\n## Comment c1c1\n- kind: note\n- by: Andr\xe9\n\nKeep it.\n";
    let rel = "shifts/done/receipts/01-keep-the-heading-aa11/review.md";
    f.file(rel, "");
    let file = f.project.join(".nightshift").join(rel);
    crate::support::write_record(&file, held).expect("the record");
    let (out, _, code) = ns(&f, &with("accept", &["--by", "Mina"]));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("review.md cannot be read"), "{out}");
    assert_eq!(std::fs::read(&file).expect("the record"), held);
}

#[test]
fn accepting_marks_an_item_reviewed_and_only_a_finished_one() {
    let f = Fixture::new("review-accept");
    site(&f);
    assert_eq!(record(&f).standing(), Standing::Waiting);
    assert_eq!(
        ns(&f, &with("accept", &["--by", "Mina"])).0,
        "ok accepted aa11\n"
    );
    let accepted = record(&f);
    assert_eq!(accepted.standing(), Standing::Reviewed);
    assert!(matches!(&accepted.verdicts[0], Verdict::Accepted { by, .. } if by.person == "Mina"));
    let (out, _, code) = ns(
        &f,
        &[
            "accept", "--shift", "done", "--item", "bb22", "--by", "Mina",
        ],
    );
    assert_eq!(code, 1);
    assert!(out.starts_with("refuse item bb22 is not finished"), "{out}");
}

#[test]
fn sending_back_opens_a_revision_where_the_person_chose_and_keeps_every_one() {
    let f = Fixture::new("review-send-back");
    site(&f);
    assert_eq!(
        ns(&f, &with("send-back", &["--by", "Sam"])).2,
        2,
        "a reason is required"
    );

    // By default: a draft of its own, for the next shift.
    let (out, err, code) = ns(
        &f,
        &with(
            "send-back",
            &[
                "--reason",
                "The PDF still shows the old heading.",
                "--by",
                "Sam",
            ],
        ),
    );
    assert_eq!(code, 0, "{out}{err}");
    let first = out
        .trim()
        .split(' ')
        .nth(3)
        .expect("the revision's id")
        .to_owned();
    assert!(out.ends_with("the next shift\n"), "{out}");
    let table = read(&f, "staging/drafting-table.md");
    let at = format!("drafts/revision-of-1-keep-the-heading-{first}.md");
    assert!(table.contains(&format!("]({at})")), "{table}");
    let draft = nightshift_domain::nav::without(&read(&f, &format!("staging/{at}")));
    assert!(draft.contains("# Revision of 1. Keep the heading\n\n- Revises [item aa11 of shift done](../../shifts/done/receipts/01-keep-the-heading-aa11.md).\n- Sent back by Sam: The PDF still shows the old heading.\n- Done when:\n  1. The export keeps its heading.\n  2. The old file still opens.\n  3. The PDF still shows the old heading.\n"), "{draft}");

    // To a place in a plan.
    let (out, _, code) = ns(
        &f,
        &with(
            "send-back",
            &[
                "--reason",
                "And the CSV.",
                "--to",
                "plan",
                "--plan",
                "later",
                "--place",
                "2",
                "--by",
                "Sam",
            ],
        ),
    );
    assert_eq!(code, 0, "{out}");
    let plan = read(&f, "plans/later/punch-list.md");
    let order: Vec<&str> = plan.lines().filter(|l| l.starts_with("- [ ]")).collect();
    assert!(
        order[0].contains("First planned")
            && order[1].contains("Revision of 1. Keep the heading")
            && order[2].contains("Second planned"),
        "{plan}"
    );
    assert!(plan.contains("## Notes\n\nKept."), "{plan}");
}

#[test]
fn a_revision_goes_into_a_running_shift_and_the_record_keeps_each_in_order() {
    let f = Fixture::new("review-now");
    site(&f);
    let receipt = read(&f, "shifts/done/receipts/01-keep-the-heading-aa11.md");
    let first = ns(
        &f,
        &with(
            "send-back",
            &[
                "--reason",
                "The PDF still shows the old heading.",
                "--by",
                "Sam",
            ],
        ),
    )
    .0
    .trim()
    .split(' ')
    .nth(3)
    .expect("the revision's id")
    .to_owned();
    assert_eq!(
        ns(
            &f,
            &with(
                "send-back",
                &[
                    "--reason",
                    "And the CSV.",
                    "--to",
                    "plan",
                    "--plan",
                    "later",
                    "--by",
                    "Sam"
                ]
            )
        )
        .2,
        0
    );
    // Into the shift that is running: before its first open item. A run with no shift on refuses.
    let (out, _, code) = ns(
        &f,
        &with(
            "send-back",
            &["--reason", "Now, please.", "--to", "now", "--by", "Sam"],
        ),
    );
    assert_eq!(code, 1, "{out}");
    assert!(out.starts_with("refuse shift done is not running"), "{out}");
    f.file("shifts/next/receipts/01-warm-up-cc33.md", "# 1. Warm up.\n");
    let (out, _, code) = ns(
        &f,
        &[
            "send-back",
            "--shift",
            "next",
            "--item",
            "cc33",
            "--reason",
            "Do it over.",
            "--to",
            "now",
            "--by",
            "Sam",
        ],
    );
    assert_eq!(code, 0, "{out}");
    let running: Vec<String> = read(&f, "shifts/next/punch-list.md")
        .lines()
        .filter(|l| l.starts_with("- ["))
        .map(str::to_owned)
        .collect();
    assert!(
        running[0].contains("Warm up")
            && running[1].contains("Revision of 1. Warm up")
            && running[2].contains("The night's work"),
        "{running:?}"
    );

    // The record keeps every revision in order, and the finished receipt is untouched.
    let sent = record(&f);
    assert_eq!(sent.standing(), Standing::SentBack);
    let places: Vec<(&str, &str)> = sent
        .verdicts
        .iter()
        .filter_map(|v| match v {
            Verdict::SentBack { to, revision, .. } => Some((to.as_str(), revision.as_str())),
            Verdict::Accepted { .. } => None,
        })
        .collect();
    assert_eq!(places.len(), 2);
    assert_eq!(
        (places[0].0, places[0].1),
        ("the next shift", first.as_str())
    );
    assert_eq!(places[1].0, "plan later");
    assert_eq!(
        read(&f, "shifts/done/receipts/01-keep-the-heading-aa11.md"),
        receipt
    );
}
