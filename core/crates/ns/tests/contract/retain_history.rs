//! `ns retain-history` previews and applies retention as the shell does: rules at zero, filed
//! shifts old enough by date, shift number and claim, a folder with open work kept, names that are
//! not filed shifts left alone, the runtime log, an armed run refused, `--apply`, and the refusals.

use std::path::Path;

use crate::support::{compare_writes_as, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

/// A folder's age in days counts from today, so it reads the same on any day.
fn same(t: &str) -> String {
    regex::Regex::new(r"age=[0-9]+d")
        .expect("compiles")
        .replace_all(t, "age=<days>d")
        .into_owned()
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

/// Set a path's modification time to the start of 2020.
fn age(f: &Fixture, rel: &str) {
    // 2020-01-01 00:00 UTC.
    let when = std::time::UNIX_EPOCH + std::time::Duration::from_hours(438_288);
    crate::support::set_modified(&f.project.join(".nightshift").join(rel), when);
}

fn rules(f: &Fixture, log: u32, archive: u32) {
    let text = TEMPLATE.replacen(
        '{',
        &format!("{{\n  \"retention\": {{\"runtimeLogDays\": {log}, \"archiveDays\": {archive}}},"),
        1,
    );
    f.file("rules.json", &text);
}

fn filed(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("runs/night/punch-list.md", "## Items\n");
    f.file(
        "archive/2024-01-01/punch-list.md",
        "## Items\n\n- [x] done\n",
    );
    f.file("archive/2024-01-01-shift-2/punch-list.md", "## Items\n");
    f.file("archive/fast-start/.shift-id", "abc\n");
    f.file(
        "archive/open-work/punch-list.md",
        "## Items\n\n- [ ] open\n",
    );
    f.file(
        "archive/2024-02-02/punch-list.md",
        "## Items\n\n- [ ] still open\n",
    );
    f.file("archive/notes/readme.md", "x\n");
    f.file("archive/2024-01-01-shift-x/punch-list.md", "## Items\n");
    f.file("run/scheduled.log", "line\n");
    for rel in [
        "archive/2024-01-01",
        "archive/2024-01-01-shift-2",
        "archive/fast-start",
        "archive/open-work",
        "archive/2024-02-02",
        "archive/notes",
        "archive/2024-01-01-shift-x",
        "run/scheduled.log",
    ] {
        age(f, rel);
    }
}

#[test]
fn retain_history_answers_as_the_shell_does() {
    let zero = |f: &Fixture| {
        filed(f);
        rules(f, 0, 0);
    };
    compare_writes_as("retain-history", "rh-zero", zero, args(&[]), &same);
    let both = |f: &Fixture| {
        filed(f);
        rules(f, 30, 30);
    };
    compare_writes_as("retain-history", "rh-preview", both, args(&[]), &same);
    compare_writes_as(
        "retain-history",
        "rh-apply",
        both,
        args(&["--apply"]),
        &same,
    );
    let armed = |f: &Fixture| {
        both(f);
        f.file("runs/night/run/.shift-armed", "");
    };
    compare_writes_as(
        "retain-history",
        "rh-armed",
        armed,
        args(&["--apply"]),
        &same,
    );
    let legacy = |f: &Fixture| {
        f.file("punch-list.md", "## Items\n");
        f.file(".shift-armed", "");
        f.file("archive/2024-01-01/punch-list.md", "## Items\n");
        age(f, "archive/2024-01-01");
        rules(f, 0, 30);
    };
    compare_writes_as(
        "retain-history",
        "rh-legacy-armed",
        legacy,
        args(&["--apply"]),
        &same,
    );
    let none = |f: &Fixture| {
        filed(f);
        rules(f, 0, 100_000);
    };
    compare_writes_as("retain-history", "rh-too-young", none, args(&[]), &same);
    let no_rules = |f: &Fixture| filed(f);
    compare_writes_as("retain-history", "rh-no-rules", no_rules, args(&[]), &same);
    for (name, build, rest) in [
        (
            "rh-future",
            &(|f: &Fixture| f.file("state-version", "9\n")) as &dyn Fn(&Fixture),
            &[][..],
        ),
        (
            "rh-absent",
            &|f: &Fixture| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
            &[][..],
        ),
        (
            "rh-bad-link",
            &|f: &Fixture| f.file(".nightshift-link", "relative\n"),
            &[][..],
        ),
        ("rh-bogus", &filed, &["--bogus"][..]),
        ("rh-help", &filed, &["--help"][..]),
        ("rh-no-value", &filed, &["--project"][..]),
    ] {
        compare_writes_as(
            "retain-history",
            name,
            build,
            |p| {
                if rest == ["--project"] {
                    vec!["--project".to_owned()]
                } else {
                    args(rest)(p)
                }
            },
            &same,
        );
    }
}
