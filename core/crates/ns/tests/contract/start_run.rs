//! `ns start-run` places a staged plan as a run of its own as the shell does: the run claimed,
//! the plan's punch list written, the scaffold, the run's worktree rule, the Start phases, the
//! plan out of staging with its record, and every refusal.

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{compare_writes_as, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn normal(t: &str) -> String {
    let rules = [
        r"[0-9]{4}-[0-9]{2}-[0-9]{2}([ T][0-9:]{5,8})?( \(UTC[+-][0-9:]+\))?Z?",
        r"\b[0-9a-f]{64}\b",
        r"\b[0-9a-f]{16}\b",
        r"\b[0-9a-f]{12}\.[0-9a-f]{12}\.[0-9a-f]{12}\b",
        r"id: [a-z][a-z0-9]{3} ",
        r"(?m)^item\t[a-z][a-z0-9]{3}\t",
        r"\b[0-9a-f]{7}\b",
        r"\b1[0-9]{9}\b",
    ];
    rules.iter().fold(t.to_owned(), |t, re| {
        Regex::new(re)
            .expect("compiles")
            .replace_all(&t, "<v>")
            .into_owned()
    })
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_AUTHOR_DATE", "1797000000 +0000")
        .env("GIT_COMMITTER_DATE", "1797000000 +0000")
        .output()
        .expect("git runs")
        .status
        .success();
    assert!(ok, "git {args:?}");
}

const PLAN: &str = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";

fn site(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("rules.json", TEMPLATE);
    f.file("staging/plans/night-work.md", PLAN);
    std::fs::write(f.project.join(".gitignore"), ".nightshift/\n").expect("an ignore");
    git(&f.project, &["init", "-q", "-b", "main"]);
    git(&f.project, &["config", "user.name", "Runner"]);
    git(&f.project, &["add", ".gitignore"]);
    git(&f.project, &["commit", "-q", "-m", "start"]);
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec![
            "--project".to_owned(),
            p.display().to_string(),
            "--host".into(),
            "claude".into(),
        ];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

fn case(name: &str, build: impl Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_as("start-run", name, build, args(rest), &normal);
}

#[test]
fn a_plan_starts_as_a_run_as_the_shell_starts_it() {
    case("sr-new", site, &["--plan", "Night Work"]);
    case(
        "sr-branch",
        site,
        &["--plan", "Night Work", "--branch", "feature/night"],
    );
    case(
        "sr-again",
        |f| {
            site(f);
            f.file("runs/night-work/.shift-id", "unknown\n");
            f.file("runs/night-work/punch-list.md", PLAN);
        },
        &["--plan", "Night Work"],
    );
    case(
        "sr-other-list",
        |f| {
            site(f);
            f.file("runs/night-work/.shift-id", "unknown\n");
            f.file(
                "runs/night-work/punch-list.md",
                "# Punch List — Something Else\n",
            );
        },
        &["--plan", "Night Work"],
    );
}

#[test]
fn start_run_refuses_as_the_shell_refuses() {
    case("sr-no-plan", site, &["--plan", "Nothing Here"]);
    case("sr-symbols", site, &["--plan", "!!!"]);
    case(
        "sr-bad-branch",
        site,
        &["--plan", "Night Work", "--branch", "a..b"],
    );
    case(
        "sr-settings",
        site,
        &["--plan", "Night Work", "--settings", "bob"],
    );
    case(
        "sr-bad-model",
        site,
        &["--plan", "Night Work", "--model", "-x"],
    );
    case(
        "sr-one-shift",
        |f| {
            site(f);
            f.file("state-version", "2\n");
        },
        &["--plan", "Night Work"],
    );
    case("sr-no-plan-arg", site, &[]);
    for (name, flags) in [
        ("sr-bad-host", &["--plan", "x", "--host", "nobody"][..]),
        ("sr-bogus", &["--bogus"][..]),
        ("sr-no-value", &["--plan"][..]),
    ] {
        let flags: &'static [&'static str] = flags;
        compare_writes_as(
            "start-run",
            name,
            site,
            move |p| {
                let mut v = vec!["--project".to_owned(), p.display().to_string()];
                v.extend(flags.iter().map(|s| (*s).to_owned()));
                v
            },
            &normal,
        );
    }
}

#[test]
fn a_started_run_holds_the_plan_its_record_and_its_worktree() {
    let f = Fixture::new("sr-check");
    site(&f);
    let text = start(&f);
    let ns = f.project.join(".nightshift");
    assert!(text.contains("ok run night-work\n"), "{text}");
    assert!(text.contains("ok worktree "), "{text}");
    assert!(text.contains("ok plan Night Work left staging\n"), "{text}");
    assert!(text.contains("ok record started by Runner\n"), "{text}");
    assert!(!ns.join("staging/plans/night-work.md").exists());
    assert!(
        std::fs::read_to_string(ns.join("runs/night-work/punch-list.md"))
            .is_ok_and(|t| t.contains("1. One."))
    );
    let record =
        std::fs::read_to_string(ns.join("runs/night-work/plan-record.md")).unwrap_or_default();
    assert!(
        record.contains("- started · Runner · ") && record.contains(" · run night-work"),
        "{record}"
    );
}

/// `ns start-run` of the Night Work plan, its output.
fn start(f: &Fixture) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ns"))
        .arg("start-run")
        .args(args(&["--plan", "Night Work"])(&f.project))
        .env_remove("NIGHTSHIFT_RUN")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .output()
        .expect("ns runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

const NEWER: &str = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.**\n";

#[test]
fn a_plan_changed_before_any_work_reaches_the_run_that_already_holds_it() {
    let f = Fixture::new("sr-newer");
    site(&f);
    let ns = f.project.join(".nightshift");
    let read = |file: &str| std::fs::read_to_string(ns.join(file)).unwrap_or_default();
    start(&f);
    let before = read("runs/night-work/run/shift-policy.json");
    f.file("staging/plans/night-work.md", NEWER);
    let text = start(&f);
    let list = read("runs/night-work/punch-list.md");
    let added = list.lines().find(|line| line.contains("2. Two."));
    // A helper is started by its item's id, so the new item has one.
    assert!(
        added.is_some_and(|line| line.contains("<!-- id: ")),
        "{text}\n{list}"
    );
    assert!(!ns.join("staging/plans/night-work.md").exists(), "{text}");
    let digest = |policy: &str| {
        serde_json::from_str::<serde_json::Value>(policy).expect("a policy")["itemsDigest"].clone()
    };
    let after = read("runs/night-work/run/shift-policy.json");
    assert_ne!(digest(&before), digest(&after));
}

#[test]
fn a_plan_changed_after_work_began_stays_in_staging_and_the_run_keeps_its_list() {
    let f = Fixture::new("sr-behind");
    site(&f);
    let worked = PLAN.replace("- [ ] **1. One.**", "- [x] **1. One.**")
        + "- [ ] **3. Three.** <!-- id: cc33 -->\n";
    f.file("runs/night-work/punch-list.md", &worked);
    f.file("staging/plans/night-work.md", NEWER);
    let text = start(&f);
    let ns = f.project.join(".nightshift");
    assert!(
        text.contains("warn plan Night Work changed after this run began work"),
        "{text}"
    );
    assert!(
        std::fs::read_to_string(ns.join("runs/night-work/punch-list.md"))
            .is_ok_and(|t| t.contains("- [x] **1. One.**") && !t.contains("2. Two.")),
        "{text}"
    );
    assert!(
        std::fs::read_to_string(ns.join("staging/plans/night-work.md")).is_ok_and(|t| t == NEWER),
        "{text}"
    );
}

#[test]
fn a_start_that_names_no_agent_runs_on_the_one_the_plan_names() {
    let bare = |f: &Fixture| {
        let out = Command::new(env!("CARGO_BIN_EXE_ns"))
            .args(["start-run", "--plan", "Night Work", "--project"])
            .arg(&f.project)
            .env_remove("NIGHTSHIFT_RUN")
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("CODEX_PROJECT_DIR")
            .output()
            .expect("ns runs");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let f = Fixture::new("sr-main");
    site(&f);
    let (code, _, err) = bare(&f);
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("--host is required"), "{err}");
    f.file(
        "staging/plans/night-work.md",
        &PLAN.replace(
            "## Items",
            "## Run\n\n- Main: codex model gpt effort high\n\n## Items",
        ),
    );
    let (code, out, err) = bare(&f);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        out.contains("ok main codex model gpt effort high\n"),
        "{out}"
    );
    assert!(out.contains("ok run night-work\n"), "{out}");
}
