//! The plan room's verbs answer as the shell does: `plan-enter` opening a room and listing the
//! record, threads, waiting plans and review, or finding one open; `plan-exit` closing it or
//! finding none; `plan-record` reading a plan's record and adding attributed lines; and every
//! refusal and usage error.

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{compare_writes_as, compare_writes_named, Fixture};

fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>");
    Regex::new(r"(?m)^[0-9]{9,11}$")
        .expect("compiles")
        .replace_all(&t, "<epoch>")
        .into_owned()
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

fn git(f: &Fixture, a: &[&str]) {
    let ok = Command::new("git")
        .args(a)
        .current_dir(&f.project)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .expect("git")
        .success();
    assert!(ok, "git {a:?}");
}

const PLAN: &str = "# Punch List — Fast start\n\n## Shift contract\n\n- Work.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [x] **2. Two.**\n- [ ] **3. Three.**\n";

/// A site with a run, staged plans, decision threads and things to review.
fn site(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. Open one.** <!-- id: aa11 -->\n- [-] **2. Stopped.**\n  - Stopped: no\n- [x] **3. Done.**\n",
    );
    f.file("staging/plans/fast-start.md", PLAN);
    f.file(
        "staging/plans/b-plan.md",
        "no title\n\n## Items\n\n- [ ] x\n",
    );
    f.file(
        "staging/records/fast-start.md",
        "# Record — Fast start\n\n- proposed · Ana · 2026-12-01 10:00 · revision abc.def.123\n- approved · revision abc.def.124\n- started · Bo · 2026-12-02 · run night · revision r1\n- noted · x · y · z\n",
    );
    f.file(
        "staging/decisions/flags.md",
        "# Flags\n\n- Which flag name? · captured in item 3\n- Keep the old one?\n",
    );
    f.file(
        "runs/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- **Pick a name**\n- Answered · fixed in abc\n",
    );
    f.file("runs/night/inbox/snag-log.md", "# Snags\n\n- one snag\n");
    f.file("runs/night/receipts/morning-2026-12-11.md", "# Morning\n");
    f.file("runs/night/receipts/morning-2026-12-12.md", "# Morning\n");
    f.file("runs/night/receipts/README.md", "# Receipts\n");
    f.file(".gitignore", "run/\n");
    git(f, &["init", "-q", "-b", "main"]);
    git(f, &["config", "user.name", "Owner Name"]);
}

fn night(verb: &str, name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_named(verb, name, Some("night"), build, args(rest), &normal);
}

#[test]
fn plan_enter_and_exit_answer_as_the_shell_does() {
    night("plan-enter", "pe-fresh", &site, &[]);
    night("plan-enter", "pe-codex", &site, &["--host", "codex"]);
    let open = |f: &Fixture| {
        site(f);
        f.file("run/plan-room", "conv-9\nclaude\n1\n");
    };
    night("plan-enter", "pe-open", &open, &[]);
    let waiting = |f: &Fixture| {
        site(f);
        f.file("run/plan-room", "\nclaude\n1\n");
        f.file("runs/night/run/.shift-armed", "");
    };
    night("plan-enter", "pe-waiting", &waiting, &[]);
    let bare = |f: &Fixture| f.file("state-version", "3\n");
    night("plan-enter", "pe-bare", &bare, &[]);
    night("plan-exit", "px-open", &open, &[]);
    night("plan-exit", "px-closed", &site, &[]);
    for (name, rest) in [
        ("pe-unknown-host", &["--host", "nobody"][..]),
        ("pe-bogus", &["--bogus"][..]),
        ("pe-help", &["--help"][..]),
        ("pe-no-value", &["--host"][..]),
    ] {
        night("plan-enter", name, &site, rest);
    }
    for (name, rest) in [("px-bogus", &["--bogus"][..]), ("px-help", &["-h"][..])] {
        night("plan-exit", name, &site, rest);
    }
    for verb in ["plan-enter", "plan-exit"] {
        compare_writes_as(verb, &format!("{verb}-none"), site, |_| Vec::new(), &normal);
        compare_writes_as(
            verb,
            &format!("{verb}-no-state"),
            |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
            args(&[]),
            &normal,
        );
        compare_writes_as(
            verb,
            &format!("{verb}-bad-link"),
            |f| f.file(".nightshift-link", "relative\n"),
            args(&[]),
            &normal,
        );
    }
}

#[test]
fn plan_record_answers_as_the_shell_does() {
    for (name, rest) in [
        ("pr-read", &["--plan", "Fast start"][..]),
        (
            "pr-add",
            &[
                "--plan",
                "fast-start",
                "--action",
                "approved",
                "--by",
                "Cy",
                "--run",
                "night",
                "--note",
                "looks\nright",
            ][..],
        ),
        (
            "pr-git-name",
            &["--plan", "fast-start", "--action", "reviewed"][..],
        ),
        (
            "pr-new-record",
            &["--plan", "b-plan", "--action", "proposed", "--by", "Di"][..],
        ),
        (
            "pr-separator",
            &[
                "--plan",
                "fast-start",
                "--action",
                "proposed",
                "--by",
                "a · b",
            ][..],
        ),
        (
            "pr-blank-name",
            &["--plan", "fast-start", "--action", "proposed", "--by", " "][..],
        ),
        ("pr-no-plan", &["--plan", "missing"][..]),
        ("pr-no-letters", &["--plan", "!!!"][..]),
        (
            "pr-bad-action",
            &["--plan", "fast-start", "--action", "started"][..],
        ),
        ("pr-no-plan-flag", &[][..]),
        ("pr-bogus", &["--bogus", "x"][..]),
        ("pr-help", &["--help"][..]),
        ("pr-no-value", &["--plan"][..]),
    ] {
        night("plan-record", name, &site, rest);
    }
    let legacy = |f: &Fixture| f.file("punch-list.md", "## Items\n");
    compare_writes_as(
        "plan-record",
        "pr-legacy",
        legacy,
        args(&["--plan", "x"]),
        &normal,
    );
    compare_writes_as(
        "plan-record",
        "pr-bad-link",
        |f| f.file(".nightshift-link", "relative\n"),
        args(&["--plan", "x"]),
        &normal,
    );
}

/// `ns plan-write` with `rest` after the project; its output and exit.
fn plan_write(f: &Fixture, rest: &[&str]) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("plan-write")
        .arg("--project")
        .arg(&f.project)
        .args(rest);
    let (out, _, code) = crate::support::execute(command, None);
    (out, code)
}

#[test]
fn plan_write_replaces_the_plan_only_from_the_revision_it_was_read_at() {
    let f = Fixture::new("plan-write");
    site(&f);
    let plan = f.project.join(".nightshift/staging/plans/fast-start.md");
    let read = nightshift_infra::plan_record::revision(PLAN);
    let first = f.project.join("first.md");
    let second = f.project.join("second.md");
    let mine = PLAN.replace("- Work.", "- Work carefully.");
    std::fs::write(&first, &mine).unwrap();
    std::fs::write(&second, PLAN.replace("- Work.", "- Work fast.")).unwrap();
    // The first writer read the plan at its revision: its text is written.
    let (out, code) = plan_write(
        &f,
        &[
            "--plan",
            "fast-start",
            "--revision",
            &read,
            "--from",
            &first.display().to_string(),
        ],
    );
    assert_eq!(code, 0, "{out}");
    let written = nightshift_infra::plan_record::revision(&mine);
    assert_eq!(out.trim(), format!("ok written revision {written}"));
    assert_eq!(std::fs::read_to_string(&plan).unwrap(), mine);
    // The second read the same revision: it is refused with the plan's own, and changes nothing.
    let (out, code) = plan_write(
        &f,
        &[
            "--plan",
            "fast-start",
            "--revision",
            &read,
            "--from",
            &second.display().to_string(),
        ],
    );
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(&format!("current {written}")), "{out}");
    assert_eq!(std::fs::read_to_string(&plan).unwrap(), mine);
    // A missing plan and missing flags are told apart.
    let (out, code) = plan_write(
        &f,
        &[
            "--plan",
            "nope",
            "--revision",
            &read,
            "--from",
            &first.display().to_string(),
        ],
    );
    assert_eq!(code, 1, "{out}");
    assert!(out.starts_with("refuse plan no plan named nope"), "{out}");
    assert_eq!(plan_write(&f, &["--plan", "fast-start"]).1, 2);
}
