//! `ns migrate-state` gives each snag that a log holds as an entry a file of its own, and makes the
//! log the page that leads to them: the log of a live shift, the project's own and those of filed
//! shifts. It names each file before it writes one, keeps every word, names a line that is no snag
//! and leaves it in the log, and finds nothing left to do the next time.

use std::collections::BTreeSet;

use nightshift_domain::record;
use regex::Regex;

use crate::support::{native, tree, Fixture};

const HEAD: &str = "# Snag Log\n\n---\n\n";
/// Each log, with what it holds.
const LOGS: [(&str, &str); 4] = [
    (
        "shifts/night/inbox/snag-log.md",
        "- The lamp flickers · seen in item 1, twice in the hall · 2026-01-05\n\
- A door sticks · it rubs on the frame\n  and on the floor · fixed in abc1234 · 2026-01-06\n\n\
A remark that is no snag.\n",
    ),
    (
        "inbox/snag-log.md",
        "- The gate squeaks · every morning · 2026-01-02\n",
    ),
    (
        "archive/2026-01-08-day/inbox/snag-log.md",
        "- The bell is late · ignored, harmless · 2026-01-07\n",
    ),
    (
        "archive/2026-01-01-old/snag-log.md",
        "- The roof leaks · fixed in def5678 · 2026-01-01\n",
    ),
];
/// The title of each snag, how it stands in its file, and the day it was found.
const SNAGS: [(&str, &str, &str); 5] = [
    ("The lamp flickers", "open", "2026-01-05"),
    ("A door sticks", "fixed", "2026-01-06"),
    ("The gate squeaks", "open", "2026-01-02"),
    ("The bell is late", "ignored", "2026-01-07"),
    ("The roof leaks", "fixed", "2026-01-01"),
];

fn site(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    for at in [
        "shifts/night",
        "archive/2026-01-08-day",
        "archive/2026-01-01-old",
    ] {
        f.file(
            &format!("{at}/punch-list.md"),
            "# Punch List\n\n## Items\n\n- [x] **1. One.** <!-- id: ab12 -->\n",
        );
    }
    for (at, entries) in LOGS {
        f.file(at, &format!("{HEAD}{entries}"));
    }
    f
}

fn records(f: &Fixture) -> Vec<(String, String)> {
    let mut all = tree(&f.project.join(".nightshift"), &f.project);
    all.retain(|(rel, _)| !rel.contains("lock"));
    all
}

fn migrate(f: &Fixture, args: &[&str]) -> String {
    let (out, err, code) = native(f, "migrate-state", args);
    assert_eq!(code, 0, "{out}{err}");
    out
}

/// The files the command names as new snags.
fn named(out: &str) -> BTreeSet<String> {
    out.lines()
        .filter_map(|line| line.trim_start().strip_prefix("snag "))
        .map(|rest| rest.trim().trim_end_matches(" (new)").to_owned())
        .collect()
}

#[test]
fn each_snag_of_a_log_gets_the_file_the_preview_named_and_no_word_is_lost() {
    let f = site("migrate-snags");
    let before = records(&f);
    let preview = migrate(&f, &[]);
    assert_eq!(records(&f), before, "a preview changes nothing");
    let shown = named(&preview);
    assert_eq!(shown.len(), SNAGS.len(), "{preview}");
    assert!(preview.contains("A remark that is no snag."), "{preview}");

    let applied = migrate(&f, &["--apply"]);
    assert_eq!(named(&applied), shown, "{applied}");
    let after = records(&f);
    let files: BTreeSet<String> = after
        .iter()
        .filter(|(rel, _)| rel.contains("/snags/"))
        .map(|(rel, _)| rel.clone())
        .collect();
    assert_eq!(files, shown);
    for (title, status, found) in SNAGS {
        let (_, text) = after
            .iter()
            .find(|(rel, text)| rel.contains("/snags/") && text.contains(title))
            .unwrap_or_else(|| panic!("no file for {title}: {files:#?}"));
        assert!(record::get(text, "status").starts_with(status), "{text}");
        assert_eq!(record::get(text, "created"), found, "{text}");
    }
    // Every word of every log is still in the log or in a file beside it.
    let word = Regex::new(r"[\w-]+").expect("compiles");
    for (at, entries) in LOGS {
        let folder = at.trim_end_matches("snag-log.md");
        let now: String = after
            .iter()
            .filter(|(rel, _)| rel == at || rel.starts_with(&format!("{folder}snags/")))
            .map(|(_, text)| text.as_str())
            .collect();
        for one in word.find_iter(entries) {
            assert!(
                now.contains(one.as_str()),
                "{} of {at}: {now}",
                one.as_str()
            );
        }
    }
    let log = &after
        .iter()
        .find(|(rel, _)| rel == LOGS[0].0)
        .expect("the log")
        .1;
    assert!(log.contains("A remark that is no snag."), "{log}");

    let again = migrate(&f, &["--apply"]);
    assert!(named(&again).is_empty(), "{again}");
    assert_eq!(records(&f), after, "a second run changes nothing: {again}");
    let pages = native(&f, "pages", &[]);
    assert_eq!(pages.2, 0, "{pages:?}");
    let drawn = records(&f)
        .into_iter()
        .filter(|(rel, _)| rel.contains("/snags/"))
        .count();
    assert_eq!(drawn, SNAGS.len(), "drawing the pages makes no second file");
}
