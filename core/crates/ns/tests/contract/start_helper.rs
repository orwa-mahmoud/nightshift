//! `ns start-helper` refuses as the shell does, and takes back what it claimed when the helper
//! cannot get a worktree of its own.

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{compare_writes_as, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn normal(t: &str) -> String {
    Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>")
        .into_owned()
}

fn site(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("rules.json", &TEMPLATE.replacen('{', "{\n  \"workers\": {\"custom\": {\"echoer\": {\"command\": \"echo {prompt} {workdir}\"}}},", 1));
    f.file("runs/night/punch-list.md", "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [x] **2. Two.** <!-- id: bb22 -->\n");
    f.file("runs/night/run/.shift-armed", "");
    std::fs::write(f.project.join(".gitignore"), ".nightshift/\n").expect("an ignore");
    let ok = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(&f.project)
        .status()
        .expect("git")
        .success();
    assert!(ok);
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

fn case(name: &str, build: impl Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_as("start-helper", name, build, args(rest), &normal);
}

#[test]
fn start_helper_refuses_as_the_shell_refuses() {
    for (name, rest) in [
        ("sh-no-item", &["--host", "claude"][..]),
        ("sh-bad-item", &["--item", "A-1", "--host", "claude"][..]),
        (
            "sh-both",
            &["--item", "aa11", "--host", "claude", "--worker", "echoer"][..],
        ),
        (
            "sh-custom-model",
            &["--item", "aa11", "--worker", "echoer", "--model", "x"][..],
        ),
        ("sh-bad-worker", &["--item", "aa11", "--worker", "-x"][..]),
        ("sh-bad-host", &["--item", "aa11", "--host", "nobody"][..]),
        (
            "sh-bogus",
            &["--item", "aa11", "--host", "claude", "--bogus"][..],
        ),
        ("sh-no-value", &["--item"][..]),
        ("sh-ticked", &["--item", "bb22", "--host", "claude"][..]),
        ("sh-no-such", &["--item", "zz99", "--host", "claude"][..]),
        (
            "sh-undefined",
            &["--item", "aa11", "--worker", "nobody"][..],
        ),
        (
            "sh-no-worktree",
            &["--item", "aa11", "--worker", "echoer"][..],
        ),
        (
            "sh-review-no-worktree",
            &["--item", "aa11", "--worker", "echoer", "--review"][..],
        ),
    ] {
        let rest: &'static [&'static str] = rest;
        case(name, site, rest);
    }
    case(
        "sh-not-on-shift",
        |f| {
            site(f);
            std::fs::remove_file(f.project.join(".nightshift/runs/night/run/.shift-armed"))
                .expect("disarmed");
        },
        &["--item", "aa11", "--host", "claude"],
    );
    case(
        "sh-stopped",
        |f| {
            site(f);
            f.file("runs/night/STOP", "owner\n");
        },
        &["--item", "aa11", "--host", "claude"],
    );
    case(
        "sh-one-shift",
        |f| {
            site(f);
            f.file("state-version", "2\n");
        },
        &["--item", "aa11", "--host", "claude"],
    );
    case(
        "sh-several",
        |f| {
            site(f);
            f.file("runs/day/punch-list.md", "# Punch List — day\n");
        },
        &["--item", "aa11", "--host", "claude"],
    );
}

#[test]
fn a_helper_that_gets_no_worktree_is_taken_back() {
    let f = Fixture::new("sh-takeback");
    site(&f);
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-helper")
        .args(args(&["--item", "aa11", "--worker", "echoer"])(&f.project))
        .env_remove("NIGHTSHIFT_RUN")
        .env_remove("CLAUDE_PROJECT_DIR")
        .output()
        .expect("ns runs");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("ok helper night-helper-aa11\n"), "{text}");
    assert!(
        text.contains("refuse worktree night works without a worktree of its own"),
        "{text}"
    );
    assert!(
        !f.project.join(".nightshift/runs/night/helpers").exists(),
        "{text}"
    );
}
