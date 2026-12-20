//! `ns archive-receipts` answers and leaves the same files as the shell's: an armed shift files
//! copies and removes nothing, an ended one moves its closed records and keeps its open ones, a
//! finished run moves whole, open work is carried forward, and every refusal reads the same.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_writes_as, Fixture};

fn normal(text: &str) -> String {
    let rules = [
        (
            r"[0-9]{4}-[0-9]{2}-[0-9]{2}[ T][0-9]{2}:[0-9]{2}(:[0-9]{2})?( \(UTC[+-][0-9:]+\))?",
            "<time>",
        ),
        (r"\b1[0-9]{9}\b", "<t>"),
    ];
    rules.iter().fold(text.to_owned(), |t, (re, to)| {
        Regex::new(re)
            .expect("compiles")
            .replace_all(&t, *to)
            .into_owned()
    })
}

const LIST: &str = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n\
- [x] **1. One.** <!-- id: aa11 -->\n\
- [ ] **2. Two.** <!-- id: bb22 -->\n";

const RULE: &str = "\n---\n\n";

fn site(f: &Fixture, list: &str) {
    f.file("state-version", "4\n");
    f.file("shifts/night/punch-list.md", list);
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        "# 1. One\n\nDone. See [shot](01-one-aa11/shot.txt) and [notes](notes/n.txt).\n",
    );
    f.file("shifts/night/receipts/01-one-aa11/shot.txt", "a shot\n");
    f.file("shifts/night/receipts/01-one-aa11/.hidden", "x\n");
    f.file("shifts/night/receipts/notes/n.txt", "notes\n");
    f.file(
        "shifts/night/receipts/02-two-bb22.md",
        "# 2. Two\n\nWorking.\n",
    );
    f.file(
        "shifts/night/runtime/shift-log.md",
        "# Shift Log\n- 01:00 shift started\n",
    );
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        "1797000000\tarm\t\t\t\t\n",
    );
    f.file(
        "shifts/night/inbox/snag-log.md",
        &format!("# Snag Log\n{RULE}- a flake · fixed in abc123\n- open one · evidence\n"),
    );
    f.file(
        "shifts/night/inbox/parking-lot.md",
        &format!("# Parking Lot\n{RULE}- a choice · answered with A\n"),
    );
    f.file(
        "shifts/night/inbox/decisions/two.md",
        "---\nstatus: open\n---\n# Two\n\nWhich?\n",
    );
}

fn ended(f: &Fixture, list: &str) {
    site(f, list);
    f.file(
        "shifts/night/runtime/.ended",
        "shiftId=abcdef0123456789\nshiftName=night\n",
    );
}

fn p(path: &Path) -> String {
    path.display().to_string()
}

fn with(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |r| {
        let mut v = vec![
            "--project".to_owned(),
            p(r),
            "--date".into(),
            "2026-12-12".into(),
        ];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

const DONE: &str = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n\
- [x] **1. One.** <!-- id: aa11 -->\n\
- [x] **2. Two.** <!-- id: bb22 -->\n";

#[test]
fn a_filed_page_keeps_links_to_filed_evidence_and_to_what_stays_live() {
    let fixture = Fixture::new("arc-evidence-links");
    fixture.file("archive/night/receipts/one/file.txt", "evidence");
    fixture.file("archive/night/receipts/one.md", "receipt");
    fixture.file("shifts/night/live.md", "live");
    let ns = fixture.project.join(".nightshift");
    let group = ns.join("archive").join("night");
    // The shift's page, kept live at shifts/night/README.md, filed directly in its folder.
    let page = group.join("README.md");
    let text = "[Evidence](receipts/one/file.txt) [Receipt](receipts/one.md) [Live](live.md)\n";
    let relocated =
        nightshift_infra::archive::relocate_text(text, "shifts/night", &page, &group, &ns)
            .expect("valid archive");
    assert_eq!(
        relocated,
        "[Evidence](receipts/one/file.txt) [Receipt](receipts/one.md) [Live](../../shifts/night/live.md)\n"
    );
}

#[test]
fn an_armed_shift_files_copies_only() {
    compare_writes_as(
        "archive-receipts",
        "arc-armed",
        |f| {
            site(f, LIST);
            f.file("shifts/night/runtime/.shift-armed", "");
        },
        with(&[]),
        &normal,
    );
    compare_writes_as(
        "archive-receipts",
        "arc-armed-retire",
        |f| {
            site(f, LIST);
            f.file("shifts/night/runtime/.shift-armed", "");
        },
        with(&["--retire", "01-one-aa11.md"]),
        &normal,
    );
    compare_writes_as(
        "archive-receipts",
        "arc-unended",
        |f| site(f, LIST),
        with(&[]),
        &normal,
    );
}

#[test]
fn an_ended_shift_moves_its_closed_records() {
    compare_writes_as(
        "archive-receipts",
        "arc-ended",
        |f| ended(f, LIST),
        with(&[]),
        &normal,
    );
    compare_writes_as(
        "archive-receipts",
        "arc-retire-unknown",
        |f| ended(f, LIST),
        with(&["--retire", "nothing.md"]),
        &normal,
    );
    compare_writes_as(
        "archive-receipts",
        "arc-carry",
        |f| ended(f, LIST),
        with(&["--carry-forward"]),
        &normal,
    );
}

#[test]
fn a_finished_shift_moves_whole() {
    compare_writes_as(
        "archive-receipts",
        "arc-finished",
        |f| ended(f, DONE),
        with(&[]),
        &normal,
    );
    compare_writes_as(
        "archive-receipts",
        "arc-finished-twice",
        |f| {
            ended(f, DONE);
            f.file("shifts/day/punch-list.md", "# Punch List — day\n");
        },
        with(&["--shift", "night"]),
        &normal,
    );
}

#[test]
fn refusals_match_the_shell() {
    for (name, args) in [
        ("arc-bad-date", &["--date", "12/12/2026"][..]),
        ("arc-retire-path", &["--retire", "a/b.md"][..]),
        ("arc-bogus", &["--bogus"][..]),
        ("arc-help", &["--help"][..]),
        ("arc-no-value", &["--retire"][..]),
        ("arc-no-run", &["--shift", "nope"][..]),
    ] {
        compare_writes_as(
            "archive-receipts",
            name,
            |f| ended(f, LIST),
            |r| {
                let mut v = vec!["--project".to_owned(), p(r)];
                v.extend(args.iter().map(|s| (*s).to_owned()));
                v
            },
            &normal,
        );
    }
    compare_writes_as(
        "archive-receipts",
        "arc-several",
        |f| {
            ended(f, LIST);
            f.file("shifts/day/punch-list.md", "# Punch List — day\n");
        },
        with(&[]),
        &normal,
    );
    compare_writes_as(
        "archive-receipts",
        "arc-malformed",
        |f| f.file("state-version", "x\n"),
        with(&[]),
        &normal,
    );
    compare_writes_as(
        "archive-receipts",
        "arc-absent",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("the state goes"),
        with(&[]),
        &normal,
    );
    compare_writes_as(
        "archive-receipts",
        "arc-missing",
        |_| {},
        |r| vec!["--project".into(), p(&r.join("gone"))],
        &normal,
    );
}
