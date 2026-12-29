//! `ns stop-shift`, `ns reset-shift` and `ns purge-workspace` answer and leave the same files as
//! the shell's. Clock values are compared as placeholders.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_writes_as, compare_writes_env, Fixture};

fn normal(text: &str) -> String {
    let rules = [
        (
            r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}(:[0-9]{2})? \(UTC[+-][0-9:]+\)",
            "<time>",
        ),
        (r"\b1[0-9]{9}\b", "<t>"),
        (r"\b[0-9a-f]{16}\b", "<gen>"),
        (
            r"\b[0-9]+h [0-9]+m\b|\b[0-9]+m [0-9]+s\b|\b[0-9]+s\b",
            "<dur>",
        ),
        (r"(<t> <t>) [0-9]+ ", "$1 <w> "),
        // The timeline runs to the present hour, so its hours and marks follow the clock; it has an
        // exact contract of its own.
        (r"(?s)<svg .*</svg>", "<timeline>"),
    ];
    rules.iter().fold(text.to_owned(), |t, (re, to)| {
        Regex::new(re)
            .expect("compiles")
            .replace_all(&t, *to)
            .into_owned()
    })
}

const LIST: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n  - [ ] a sub-box\n";

fn armed(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/deadline", "1797000000\n");
    f.file("shifts/night/runtime/.shift-session", "sid\n/t.jsonl\n");
    f.file(
        "shifts/night/runtime/.watchman",
        "999999\nstart:Thu Jan  1 00:00:00 1970\n",
    );
    f.file("shifts/night/runtime/.watchman-tick", "");
    f.file("shifts/night/runtime/shift-policy.json", "{}\n");
    // Item 1's tick is already marked, so the stop only closes the open item's span, which ends at
    // the stop itself: nothing depends on which second each run reads.
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        "1797000000\tarm\t\t\t\tabcdef0123456789\n1797000100\t1. One.\t\ttick\t\n",
    );
    f.file("shifts/night/runtime/usage/segments.tsv", "");
    f.file("shifts/night/runtime/usage/active", "2. Two.\n");
    f.file(
        "shifts/night/receipts/02-two-bb22.md",
        "# 2. Two\n\nWorking.\n",
    );
}

fn p(path: &Path) -> String {
    path.display().to_string()
}

#[test]
fn one_stop_ordered_from_several_windows_at_once_is_one_line_of_the_log() {
    let f = Fixture::new("stop-at-once");
    armed(&f);
    let orders: Vec<_> = (0..3)
        .map(|_| {
            std::process::Command::new(env!("CARGO_BIN_EXE_ns"))
                .args(["stop-shift", "--project"])
                .arg(&f.project)
                .env("HOME", f.project.join(".home"))
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("ns starts")
        })
        .collect();
    for mut order in orders {
        assert!(order.wait().expect("it ends").success());
    }
    let site = nightshift_application::project::site::Site::open(&f.project, None)
        .expect("the site opens");
    let log = std::fs::read_to_string(site.path("shift-log").expect("its path")).expect("a log");
    assert_eq!(log.matches("stopped by owner").count(), 1, "{log}");
}

#[test]
fn stop_matches_the_shell() {
    compare_writes_as(
        "stop-shift",
        "stop-one",
        armed,
        |r| {
            vec![
                "--project".into(),
                p(r),
                "--reason".into(),
                "going home".into(),
            ]
        },
        &normal,
    );
    compare_writes_as(
        "stop-shift",
        "stop-several",
        |f| {
            armed(f);
            f.file(
                "shifts/day/punch-list.md",
                "# Punch List — day\n\n## Items\n\n- [ ] **1. One.**\n",
            );
        },
        |r| vec!["--project".into(), p(r)],
        &normal,
    );
    compare_writes_as(
        "stop-shift",
        "stop-named",
        |f| {
            armed(f);
            f.file(
                "shifts/day/punch-list.md",
                "# Punch List — day\n\n## Items\n\n- [ ] **1. One.**\n",
            );
        },
        |r| vec!["--project".into(), p(r), "--shift".into(), "night".into()],
        &normal,
    );
    compare_writes_as(
        "stop-shift",
        "stop-unknown",
        armed,
        |r| vec!["--project".into(), p(r), "--shift".into(), "nope".into()],
        &normal,
    );
    compare_writes_as(
        "stop-shift",
        "stop-v0",
        |f| f.file("punch-list.md", LIST),
        |r| vec!["--project".into(), p(r)],
        &normal,
    );
    compare_writes_as(
        "stop-shift",
        "stop-nostate",
        |f| {
            std::fs::remove_dir_all(f.project.join(".nightshift")).expect("the state goes");
        },
        |r| vec!["--project".into(), p(r)],
        &normal,
    );
    for args in [
        vec![],
        vec!["--project".to_owned()],
        vec!["--bogus".to_owned()],
    ] {
        compare_writes_as("stop-shift", "stop-usage", armed, |_| args.clone(), &normal);
    }
}

#[test]
fn reset_matches_the_shell() {
    compare_writes_as(
        "reset-shift",
        "reset-one",
        armed,
        |r| vec!["--project".into(), p(r)],
        &normal,
    );
    compare_writes_as(
        "reset-shift",
        "reset-txn",
        |f| {
            armed(f);
            f.file("shifts/night/runtime/provision-transaction.json", "{}\n");
        },
        |r| vec!["--project".into(), p(r)],
        &normal,
    );
    compare_writes_as("reset-shift", "reset-usage", armed, |_| vec![], &normal);
}

#[test]
fn purge_matches_the_shell() {
    compare_writes_as(
        "purge-workspace",
        "purge-none",
        armed,
        |r| vec!["--project".into(), p(r)],
        &normal,
    );
    compare_writes_as(
        "purge-workspace",
        "purge-wrong",
        armed,
        |r| {
            vec![
                "--project".into(),
                p(r),
                "--confirm-path".into(),
                format!("{}/elsewhere", p(r)),
            ]
        },
        &normal,
    );
    // Windows keeps the folder that holds a person's home, as `C:\Users`, from a purge, so the
    // fixture's home sits one folder below the project rather than right in it.
    compare_writes_env(
        "purge-workspace",
        "purge-right",
        None,
        armed,
        |r| {
            let ns = nightshift_application::system::fs::resolved(r.join(".nightshift"))
                .expect("the state resolves");
            vec!["--project".into(), p(r), "--confirm-path".into(), p(&ns)]
        },
        &|r| vec![("HOME".to_owned(), p(&r.join(".home/person")))],
        &normal,
    );
}
