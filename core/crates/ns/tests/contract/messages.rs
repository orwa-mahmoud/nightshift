//! `ns send-message` and `ns evidence-unavailable` answer as the shell does: a message appended to
//! a new and an existing file, read from stdin, refused when empty or for an unknown run; and an
//! item's unavailable setting applied as hold, park and note, with the refusals and usage errors.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use regex::Regex;

use crate::support::{compare_writes_as, compare_writes_named, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>");
    Regex::new(r"produced-[a-z0-9]{4}\b")
        .expect("compiles")
        .replace_all(&t, "produced-<id>")
        .into_owned()
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

fn runs(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file(
        "runs/night/punch-list.md",
        "## Items\n\n- [ ] **1. One.**\n",
    );
}

#[test]
fn send_message_answers_as_the_shell_does() {
    compare_writes_as(
        "send-message",
        "sm-new",
        runs,
        args(&["--text", "Is the flag ready?\n\nTwo lines."]),
        &normal,
    );
    let existing = |f: &Fixture| {
        runs(f);
        f.file(
            "runs/night/inbox/messages.md",
            "# Messages\n\n## Worker · earlier\n\nhello\n",
        );
    };
    compare_writes_as(
        "send-message",
        "sm-existing",
        existing,
        args(&["--text", "answer"]),
        &normal,
    );
    let two = |f: &Fixture| {
        runs(f);
        f.file("runs/day/punch-list.md", "## Items\n");
    };
    compare_writes_as(
        "send-message",
        "sm-several",
        two,
        args(&["--text", "x"]),
        &normal,
    );
    compare_writes_as(
        "send-message",
        "sm-named",
        two,
        args(&["--run", "day", "--text", "x"]),
        &normal,
    );
    compare_writes_as(
        "send-message",
        "sm-unknown",
        two,
        args(&["--run", "nope", "--text", "x"]),
        &normal,
    );
    compare_writes_named(
        "send-message",
        "sm-env",
        Some("day"),
        two,
        args(&["--text", "x"]),
        &normal,
    );
    let single = |f: &Fixture| f.file("punch-list.md", "## Items\n");
    compare_writes_as(
        "send-message",
        "sm-single",
        single,
        args(&["--text", "x"]),
        &normal,
    );
    for (name, rest) in [
        ("sm-empty", &["--text", " \n\t"][..]),
        ("sm-bogus", &["--bogus"][..]),
        ("sm-help", &["--help"][..]),
        ("sm-no-value", &["--text"][..]),
    ] {
        compare_writes_as("send-message", name, runs, args(rest), &normal);
    }
    compare_writes_as(
        "send-message",
        "sm-no-state",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
        args(&["--text", "x"]),
        &normal,
    );
}

/// Both runtimes read the message from stdin and write the same file.
#[test]
fn send_message_reads_stdin_as_the_shell_does() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let send = |mut c: Command, f: &Fixture| {
        let mut child = c
            .args(["--project", &f.project.display().to_string()])
            .env_remove("NIGHTSHIFT_RUN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("runs");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(b"line one\n  line two\n\n\n")
            .expect("written");
        let out = child.wait_with_output().expect("waits");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).replace(&*f.project.to_string_lossy(), "<p>"),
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
            &std::fs::read_to_string(f.project.join(".nightshift/runs/night/inbox/messages.md"))
                .expect("written"),
        )
    };
    assert_eq!(file(&b), file(&a));
}

fn items(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("rules.json", TEMPLATE);
    f.file(
        "runs/night/punch-list.md",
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
            args(rest),
            &normal,
        );
    }
    for (name, rest) in [
        ("eu-bogus", &["--bogus"][..]),
        ("eu-help", &["--help"][..]),
        ("eu-no-value", &["--item"][..]),
    ] {
        compare_writes_as("evidence-unavailable", name, items, args(rest), &normal);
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
        args(&[]),
        &normal,
    );
}
