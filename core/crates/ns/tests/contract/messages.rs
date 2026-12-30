//! `ns send-message` and `ns evidence-unavailable` answer as the shell does: a message appended to
//! a new and an existing file, read from stdin, refused when empty or for an unknown run; and an
//! item's unavailable setting applied as hold, park and note, with the refusals and usage errors.

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{compare_writes_as, compare_writes_named, project_args, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn normal(t: &str) -> String {
    let t = crate::support::snag_ids_read_as_one(t);
    let t = t
        .lines()
        .filter(|l| !l.starts_with("recorded-by:"))
        .collect::<Vec<_>>()
        .join("\n");
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(&t, "<time>");
    Regex::new(r"produced-[a-z0-9]{4}\b")
        .expect("compiles")
        .replace_all(&t, "produced-<id>")
        .into_owned()
}

fn runs(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "## Items\n\n- [ ] **1. One.**\n",
    );
}

#[test]
fn send_message_answers_as_the_shell_does() {
    compare_writes_as(
        "send-message",
        "sm-new",
        runs,
        project_args(&["--text", "Is the flag ready?\n\nTwo lines."]),
        &normal,
    );
    let existing = |f: &Fixture| {
        runs(f);
        f.file(
            "shifts/night/inbox/messages.md",
            "# Messages\n\n## Worker · earlier\n\nhello\n",
        );
    };
    compare_writes_as(
        "send-message",
        "sm-existing",
        existing,
        project_args(&["--text", "answer"]),
        &normal,
    );
    let two = |f: &Fixture| {
        runs(f);
        f.file(
            "shifts/day/punch-list.md",
            "## Items\n\n- [ ] **1. One.**\n",
        );
    };
    compare_writes_as(
        "send-message",
        "sm-several",
        two,
        project_args(&["--text", "x"]),
        &normal,
    );
    compare_writes_as(
        "send-message",
        "sm-named",
        two,
        project_args(&["--shift", "day", "--text", "x"]),
        &normal,
    );
    compare_writes_as(
        "send-message",
        "sm-unknown",
        two,
        project_args(&["--shift", "nope", "--text", "x"]),
        &normal,
    );
    compare_writes_named(
        "send-message",
        "sm-env",
        Some("day"),
        two,
        project_args(&["--text", "x"]),
        &normal,
    );
    let single = |f: &Fixture| f.file("punch-list.md", "## Items\n");
    compare_writes_as(
        "send-message",
        "sm-single",
        single,
        project_args(&["--text", "x"]),
        &normal,
    );
    for (name, rest) in [
        ("sm-empty", &["--text", " \n\t"][..]),
        ("sm-bogus", &["--bogus"][..]),
        ("sm-help", &["--help"][..]),
        ("sm-no-value", &["--text"][..]),
    ] {
        compare_writes_as("send-message", name, runs, project_args(rest), &normal);
    }
    compare_writes_as(
        "send-message",
        "sm-no-state",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
        project_args(&["--text", "x"]),
        &normal,
    );
}

/// Both runtimes read the message from stdin and write the same file.
#[test]
fn send_message_reads_stdin_as_the_shell_does() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let send = |mut c: Command, f: &Fixture| {
        c.args(["--project", &f.project.display().to_string()])
            .env_remove("NIGHTSHIFT_SHIFT");
        let (out, _, code) = crate::support::execute(c, Some(b"line one\n  line two\n\n\n"));
        (
            Some(code),
            out.replace(
                &crate::support::spelled(&f.project.to_string_lossy()),
                "<p>",
            ),
        )
    };
    let (a, b) = (
        Fixture::new("sm-stdin-shell"),
        Fixture::new("sm-stdin-native"),
    );
    runs(&a);
    runs(&b);
    let mut shell = Command::new("bash");
    shell.arg(repo.join("plugins/nightshift/runtime/send-message.sh"));
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native.arg("send-message");
    assert_eq!(send(native, &b), send(shell, &a));
    let file = |f: &Fixture| {
        normal(
            &std::fs::read_to_string(f.project.join(".nightshift/shifts/night/inbox/messages.md"))
                .expect("written"),
        )
    };
    assert_eq!(file(&b), file(&a));
}

fn items(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("rules.json", TEMPLATE);
    f.file(
        "shifts/night/punch-list.md",
        "## Items\n\n- [ ] **1. Hold me.** <!-- id: aa11 -->\n  - Evidence: screenshot.png unavailable: hold\n- [ ] **2. Park me.** <!-- id: bb22 -->\n  - Evidence: a.png unavailable: park\n- [ ] **3. Note me.** <!-- id: cc33 -->\n  - Evidence: b.png\n",
    );
}

#[test]
fn evidence_unavailable_answers_as_the_shell_does() {
    for (name, rest) in [
        (
            "eu-hold",
            &["--item", "1. Hold me.", "--reason", "no display\n\tin CI"][..],
        ),
        (
            "eu-park",
            &["--item", "2. Park me.", "--reason", "no device"][..],
        ),
        ("eu-note", &["--item", "3. Note me.", "--reason", ""][..]),
        (
            "eu-no-item",
            &["--item", "9. Missing.", "--reason", "x"][..],
        ),
    ] {
        compare_writes_named(
            "evidence-unavailable",
            name,
            Some("night"),
            items,
            project_args(rest),
            &normal,
        );
    }
    for (name, rest) in [
        ("eu-bogus", &["--bogus"][..]),
        ("eu-help", &["--help"][..]),
        ("eu-no-value", &["--item"][..]),
    ] {
        compare_writes_as(
            "evidence-unavailable",
            name,
            items,
            project_args(rest),
            &normal,
        );
    }
    compare_writes_as(
        "evidence-unavailable",
        "eu-no-project",
        items,
        |_| vec!["--item".into(), "x".into()],
        &normal,
    );
    compare_writes_as(
        "evidence-unavailable",
        "eu-no-item-flag",
        items,
        project_args(&[]),
        &normal,
    );
}
