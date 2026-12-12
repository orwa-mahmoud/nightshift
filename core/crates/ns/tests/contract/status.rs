//! `ns status` reports as the shell does: a workspace without state, an older single-shift layout,
//! a run with every record filled in, helpers, a live watchman from a removed install, an idle
//! worker, an artifact workspace, several runs named and unnamed, and the usage errors.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_writes_as, compare_writes_named, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

const LIST: &str = "# Punch List — night\n\n## Shift contract\n\n- Work.\n\n## Items\n\n- [x] **1. Done.** <!-- id: dd11 -->\n- [ ] **2. Next thing.** <!-- id: aa11 -->\n  - Run `docker compose up -d`.\n- [-] **3. Stopped.**\n";

/// What the clock moves between the two runs.
fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]+h[0-9]{2}m remaining")
        .expect("compiles")
        .replace_all(t, "<left>");
    let t = Regex::new(r"(idle for|last tool call) -?[0-9]+ ?m")
        .expect("compiles")
        .replace_all(&t, "$1 <n>m");
    t.into_owned()
}

/// The clock when the tests began, so twin fixtures write the same times.
static START: std::sync::LazyLock<u64> = std::sync::LazyLock::new(|| {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970")
        .as_secs()
});

pub fn now() -> u64 {
    *START
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

/// A run with every record status reads.
pub fn full(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("rules.json", TEMPLATE);
    f.file("runs/night/punch-list.md", LIST);
    f.file("runs/night/run/.shift-armed", "");
    f.file("runs/night/run/.shift-pulse", "1735689600 sid-1\n");
    f.file("runs/night/run/.stall", "fp\n4\n");
    f.file(
        "runs/night/run/evidence/findings.jsonl",
        "{\"id\":\"b1\",\"domain\":\"baseline\",\"status\":\"open\"}\n{\"id\":\"c1\",\"domain\": \"checkpoint\",\"status\":\"closed\"}\n{\"id\":\"f1\",\"domain\":\"lint\",\"status\": \"open\"}\n",
    );
    f.file(
        "runs/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- **Pick a name** for the flag that is long enough to be cut down to the width status keeps for an entry line.\n  - Default: keep it.\n- Answered one. · fixed in abc\n- Third open one.\n",
    );
    f.file(
        "runs/night/inbox/snag-log.md",
        "# Snags\n\n- **one** first\n- Filed: 2026\n- two\n- three\n- four\n",
    );
    f.file(
        "product/opportunity-map.md",
        "# Map\n\n## **Fast start**\nStatus: building\nPhase: two\nNext: wire it\nVerify remaining: the test\n\n## Other\nStatus: candidate\n<!--\nStatus: shipped\n-->\n## Third\nStatus: Rejected.\n",
    );
    f.file("runs/night/run/deadline", &format!("{}\n", now() + 7500));
    f.file("runs/night/STOP", "owner asked\n");
    f.file("runs/night/run/.shift-session", "sid-1\n\n\n\nclaude\n");
    f.file(
        "runs/night/run/.watch-reason",
        "recovery-stuck\nunavailable:unrecorded\n",
    );
    f.file("runs/night/run/.watchman", "999999\nstart:x\n");
    f.file(
        "staging/drafting-table.md",
        "# Drafts\n\n- [ ] example\n\n---\n\n- [ ] one\n- [ ] two\n",
    );
    f.file(
        "staging/work-orders.md",
        "## Work order\n\n- [ ] gh auth login\n",
    );
    f.file("staging/plans/a.md", "# Punch List — a\n");
    f.file("staging/plans/b.txt", "no\n");
    f.file(
        "runs/night/run/shift-log.md",
        "- 2026-12-12 01:00 (UTC+04:00) · shift started\n- 2026-12-12 01:01 · item 2 summary mentions the watchman\n- 2026-12-12 01:02 · watchman armed\n- 2026-12-12 01:03 · revived into its own conversation\n- 2026-12-12 01:04 · host change to codex\n",
    );
    f.file("runs/night/receipts/01-done-dd11.md", "# 1. Done\n");
    f.file("runs/night/receipts/.hidden", "x\n");
    f.file("run/plan-room", "conv-7\n");
}

pub fn helpers(f: &Fixture) {
    full(f);
    for (name, extra) in [("night-helper-aa11", ""), ("night-helper-zz99", "")] {
        f.file(
            &format!("runs/{name}/run/helper"),
            &format!("parent=night\nitem={}\n{extra}", &name[name.len() - 4..]),
        );
        f.file(&format!("runs/{name}/punch-list.md"), LIST);
    }
    f.file(
        "runs/night-helper-aa11/run/worker-result",
        "host=claude\nexit=1\nsignal=15\n",
    );
    f.file("runs/night-helper-aa11/run/worker-output.log", "it said\n");
    f.file(
        "runs/night-helper-aa11/run/shift-worktree",
        "path=/nowhere\nbranch=shift/helper\nbase=main\n",
    );
    f.file("runs/night-helper-zz99/run/.ended", "shiftId=x\n");
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .args(args)
            .current_dir(&f.project)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
            .status()
            .expect("git runs")
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "start"]);
    f.file(
        "runs/night-helper-bb22/run/helper",
        "parent=night\nitem=bb22\n",
    );
    f.file(
        "runs/night-helper-bb22/run/.shift-lease",
        &format!("sid-h\nclaude\n1\nn1\n{}\n\n", std::process::id()),
    );
    f.file(
        "runs/night-helper-bb22/run/shift-worktree",
        &format!(
            "path={}\nbranch=shift/bb22\nbase=HEAD\n",
            f.project.display()
        ),
    );
    f.file("runs/night-helper-bb22/run/.shift-pulse", "1 sid-h\n");
}

fn night(name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_named("status", name, Some("night"), build, args(rest), &normal);
}

#[test]
fn status_reports_a_run_as_the_shell_does() {
    night("st-full", &full, &[]);
    night("st-helpers", &helpers, &[]);
    let live = |f: &Fixture| {
        full(f);
        let me = std::process::id();
        f.file(
            "runs/night/run/.watchman",
            &format!("{me}\nstart:x\nscript:/nowhere/runtime/claude/watchman.sh\nversion:0.1.0\n"),
        );
        f.file(
            "runs/night/run/.idle-watch",
            &format!(
                "since={}\npids=abc {me}\nstuck=0\nevidence=pulse stale, no busy child\n",
                now() - 120
            ),
        );
        f.file("runs/night/run/.watch-reason", "usage-limit\n");
    };
    night("st-live", &live, &[]);
    let unwatched = |f: &Fixture| {
        full(f);
        f.file("runs/night/run/.watchman", "not-a-pid\n");
        f.file("runs/night/run/.watch-reason", "mystery\n");
    };
    night("st-unwatched", &unwatched, &[]);
    let artifact = |f: &Fixture| {
        full(f);
        f.file("run/work-mode", "artifact\n");
        std::fs::remove_dir_all(f.project.join(".nightshift/runs/night/receipts"))
            .expect("receipts removed");
        f.file("runs/night/receipts", "a file\n");
    };
    night("st-artifact", &artifact, &[]);
    let bare = |f: &Fixture| {
        f.file("state-version", "3\n");
        f.file(
            "runs/night/punch-list.md",
            "## Items\n\n- [ ] **1. Only.**\n",
        );
    };
    night("st-bare", &bare, &[]);
    compare_writes_as("status", "st-only-run", bare, args(&[]), &normal);
}

#[test]
fn status_reads_other_layouts_as_the_shell_does() {
    compare_writes_as(
        "status",
        "st-missing",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
        args(&[]),
        &normal,
    );
    let legacy = |f: &Fixture| {
        f.file(
            "punch-list.md",
            "## Items\n\n- [ ] **1. Old.**\n- [x] **2. Older.**\n",
        );
        f.file(".shift-armed", "");
        f.file("deadline", "12\n");
        f.file("STOP", "");
    };
    compare_writes_as("status", "st-legacy", legacy, args(&[]), &normal);
    let two = |f: &Fixture| {
        f.file("state-version", "3\n");
        f.file(
            "runs/a/punch-list.md",
            "## Items\n\n- [ ] **1. a first.**\n",
        );
        f.file("runs/a/STOP", "");
        f.file(
            "runs/b/punch-list.md",
            "## Items\n\n- [ ] **1. b first.**\n",
        );
        f.file("runs/b/run/.shift-armed", "");
        f.file("runs/b/run/deadline", &format!("{}\n", now() + 7200));
    };
    for (name, rest) in [
        ("st-two", &[][..]),
        ("st-two-named", &["--run", "b"][..]),
        ("st-two-unknown", &["--run", "c"][..]),
    ] {
        compare_writes_as("status", name, two, args(rest), &normal);
    }
    compare_writes_named("status", "st-two-env", Some("a"), two, args(&[]), &normal);
    let none = |f: &Fixture| {
        f.file("state-version", "3\n");
        std::fs::create_dir_all(f.project.join(".nightshift/runs")).expect("runs");
    };
    compare_writes_as("status", "st-no-runs", none, args(&[]), &normal);
}

#[test]
fn status_refuses_as_the_shell_refuses() {
    let site = |f: &Fixture| f.file("punch-list.md", "## Items\n");
    for (name, rest) in [
        ("st-bogus", &["--bogus"][..]),
        ("st-help", &["--help"][..]),
        ("st-run-no-value", &["--run"][..]),
    ] {
        compare_writes_as("status", name, site, args(rest), &normal);
    }
    compare_writes_as(
        "status",
        "st-no-value",
        site,
        |_| vec!["--project".into()],
        &normal,
    );
    compare_writes_as(
        "status",
        "st-no-project",
        site,
        |p| vec!["--project".into(), p.join("missing").display().to_string()],
        &normal,
    );
}
