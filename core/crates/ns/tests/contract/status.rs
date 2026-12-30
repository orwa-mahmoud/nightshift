//! `ns status` reports as the shell does: a workspace without state, an older single-shift layout,
//! a run with every record filled in, agents, a live watchman from a removed install, an idle
//! worker, an artifact workspace, several runs named and unnamed, and the usage errors. A shift
//! whose items are all done reads finished, in the report and in the app, whether or not anybody
//! ended it.

use std::process::Command;

use nightshift_application::app::{computer_use, shifts};
use nightshift_domain::shift_records::ShiftState;
use regex::Regex;

use crate::support::{compare_writes_as, compare_writes_named, project_args, run, Fixture};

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

/// A run with every record status reads.
pub fn full(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("rules.json", TEMPLATE);
    f.file("shifts/night/punch-list.md", LIST);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-pulse", "1735689600 sid-1\n");
    f.file("shifts/night/runtime/.stall", "fp\n4\n");
    f.file(
        "shifts/night/runtime/evidence/findings.jsonl",
        "{\"id\":\"b1\",\"domain\":\"baseline\",\"status\":\"open\"}\n{\"id\":\"c1\",\"domain\": \"checkpoint\",\"status\":\"closed\"}\n{\"id\":\"f1\",\"domain\":\"lint\",\"status\": \"open\"}\n",
    );
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- **Pick a name** for the flag that is long enough to be cut down to the width status keeps for an entry line.\n  - Default: keep it.\n- Answered one. · fixed in abc\n- Third open one.\n",
    );
    f.file(
        "shifts/night/inbox/snag-log.md",
        "# Snags\n\n- **one** first\n- Filed: 2026\n- two\n- three\n- four\n",
    );
    f.file(
        "product/opportunity-map.md",
        "# Map\n\n## **Fast start**\nStatus: building\nPhase: two\nNext: wire it\nVerify remaining: the test\n\n## Other\nStatus: candidate\n<!--\nStatus: shipped\n-->\n## Third\nStatus: Rejected.\n",
    );
    f.file(
        "shifts/night/runtime/deadline",
        &format!("{}\n", now() + 7500),
    );
    f.file("shifts/night/STOP", "owner asked\n");
    f.file(
        "shifts/night/runtime/.shift-session",
        "sid-1\n\n\n\nclaude\n",
    );
    f.file(
        "shifts/night/runtime/.watch-reason",
        "recovery-stuck\nunavailable:unrecorded\n",
    );
    f.file("shifts/night/runtime/.watchman", "999999\nstart:x\n");
    f.file(
        "staging/drafting-table.md",
        "# Drafts\n\n- [ ] example\n\n---\n\n- [ ] one\n- [ ] two\n",
    );
    f.file(
        "staging/work-orders.md",
        "## Work order\n\n- [ ] gh auth login\n",
    );
    f.file("plans/a/punch-list.md", "# Punch List — a\n");
    f.file("staging/plans/b.txt", "no\n");
    f.file(
        "shifts/night/runtime/shift-log.md",
        "- 2026-12-12 01:00 (UTC+04:00) · shift started\n- 2026-12-12 01:01 · item 2 summary mentions the watchman\n- 2026-12-12 01:02 · watchman armed\n- 2026-12-12 01:03 · revived into its own conversation\n- 2026-12-12 01:04 · host change to codex\n",
    );
    f.file("shifts/night/receipts/01-done-dd11.md", "# 1. Done\n");
    f.file("shifts/night/receipts/.hidden", "x\n");
    f.file("runtime/plan-room", "conv-7\n");
}

pub fn agents(f: &Fixture) {
    full(f);
    for (name, extra) in [("night-builder-aa11", ""), ("night-builder-zz99", "")] {
        f.file(
            &format!("shifts/{name}/runtime/agent"),
            &format!("parent=night\nitem={}\n{extra}", &name[name.len() - 4..]),
        );
        f.file(&format!("shifts/{name}/punch-list.md"), LIST);
    }
    f.file(
        "shifts/night-builder-aa11/runtime/worker-result",
        "host=claude\nexit=1\nsignal=15\n",
    );
    f.file(
        "shifts/night-builder-aa11/runtime/worker-output.log",
        "it said\n",
    );
    f.file(
        "shifts/night-builder-aa11/runtime/shift-worktree",
        "path=/nowhere\nbranch=shift/helper\nbase=main\n",
    );
    f.file("shifts/night-builder-zz99/runtime/.ended", "shiftId=x\n");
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
        "shifts/night-builder-bb22/runtime/agent",
        "parent=night\nitem=bb22\n",
    );
    f.file(
        "shifts/night-builder-bb22/runtime/.shift-lease",
        &format!("sid-h\nclaude\n1\nn1\n{}\n\n", std::process::id()),
    );
    f.file(
        "shifts/night-builder-bb22/runtime/shift-worktree",
        &format!(
            "path={}\nbranch=shift/bb22\nbase=HEAD\n",
            f.project.display()
        ),
    );
    f.file(
        "shifts/night-builder-bb22/runtime/.shift-pulse",
        "1 sid-h\n",
    );
}

fn night(name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_named(
        "status",
        name,
        Some("night"),
        build,
        project_args(rest),
        &normal,
    );
}

/// A live watchman of the shift `night` whose plugin copy is gone.
fn removed_watchman(f: &Fixture) {
    let me = std::process::id();
    let start = nightshift_application::system::process::start_time(&me.to_string());
    f.file(
        "shifts/night/runtime/.watchman",
        &format!(
            "{me}\nstart:{start}\nscript:/nowhere/runtime/claude/watchman.sh\nversion:0.1.0\n"
        ),
    );
}

#[test]
fn status_reports_a_shift_as_the_shell_does() {
    night("st-full", &full, &[]);
    night("st-helpers", &agents, &[]);
    let live = |f: &Fixture| {
        full(f);
        let me = std::process::id();
        removed_watchman(f);
        f.file(
            "shifts/night/runtime/.idle-watch",
            &format!(
                "since={}\npids=abc {me}\nstuck=0\nevidence=pulse stale, no busy child\n",
                now() - 120
            ),
        );
        f.file("shifts/night/runtime/.watch-reason", "usage-limit\n");
    };
    night("st-live", &live, &[]);
    let unwatched = |f: &Fixture| {
        full(f);
        f.file("shifts/night/runtime/.watchman", "not-a-pid\n");
        f.file("shifts/night/runtime/.watch-reason", "mystery\n");
    };
    night("st-unwatched", &unwatched, &[]);
    let artifact = |f: &Fixture| {
        full(f);
        f.file("runtime/work-mode", "artifact\n");
        std::fs::remove_dir_all(f.project.join(".nightshift/shifts/night/receipts"))
            .expect("receipts removed");
        f.file("shifts/night/receipts", "a file\n");
    };
    night("st-artifact", &artifact, &[]);
    let bare = |f: &Fixture| {
        f.file("state-version", "5\n");
        f.file(
            "shifts/night/punch-list.md",
            "## Items\n\n- [ ] **1. Only.**\n",
        );
    };
    night("st-bare", &bare, &[]);
    compare_writes_as("status", "st-only-run", bare, project_args(&[]), &normal);
}

#[test]
fn status_reads_other_layouts_as_the_shell_does() {
    compare_writes_as(
        "status",
        "st-missing",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
        project_args(&[]),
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
    compare_writes_as("status", "st-legacy", legacy, project_args(&[]), &normal);
    let two = |f: &Fixture| {
        f.file("state-version", "5\n");
        f.file(
            "shifts/a/punch-list.md",
            "## Items\n\n- [ ] **1. a first.**\n",
        );
        f.file("shifts/a/STOP", "");
        f.file(
            "shifts/b/punch-list.md",
            "## Items\n\n- [ ] **1. b first.**\n",
        );
        f.file("shifts/b/runtime/.shift-armed", "");
        f.file("shifts/b/runtime/deadline", &format!("{}\n", now() + 7200));
    };
    for (name, rest) in [
        ("st-two", &[][..]),
        ("st-two-named", &["--shift", "b"][..]),
        ("st-two-unknown", &["--shift", "c"][..]),
    ] {
        compare_writes_as("status", name, two, project_args(rest), &normal);
    }
    compare_writes_named(
        "status",
        "st-two-env",
        Some("a"),
        two,
        project_args(&[]),
        &normal,
    );
    let none = |f: &Fixture| {
        f.file("state-version", "5\n");
        std::fs::create_dir_all(f.project.join(".nightshift/shifts")).expect("runs");
    };
    compare_writes_as("status", "st-no-runs", none, project_args(&[]), &normal);
}

/// A list titled by nothing but what it is, with every item done.
const ALL_DONE: &str = "# Punch List\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n- [x] **2. Two.** <!-- id: bb22 -->\n";

fn told(f: &Fixture) -> String {
    told_of(f, &[])
}

fn told_of(f: &Fixture, rest: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command.arg("status").args(rest);
    let (out, err, code) = run(command, f, None);
    assert_eq!(code, 0, "{out}{err}");
    out
}

/// The clock ran ahead when the session stopped, and was set right since.
#[test]
fn a_session_that_stopped_while_the_clock_ran_ahead_is_not_at_work() {
    let f = Fixture::new("st-ahead");
    full(&f);
    let ahead = now() + 4 * 3600;
    f.file(
        "shifts/night/runtime/.shift-pulse",
        &format!("{ahead} sid-1\n"),
    );
    let said = told(&f);
    assert!(said.contains("liveness:    stale"), "{said}");
}

/// A command that starts a watchman is refused where the project has several shifts and it names none.
#[test]
fn a_watchman_to_replace_is_started_for_its_own_shift() {
    let f = Fixture::new("st-replace");
    f.file("state-version", "5\n");
    for shift in ["day", "night"] {
        f.file(&format!("shifts/{shift}/punch-list.md"), ALL_DONE);
    }
    removed_watchman(&f);
    let out = told_of(&f, &["--shift", "night"]);
    let command = out.lines().find(|l| l.contains("start-watchman"));
    assert!(
        command.is_some_and(|l| l.ends_with("--shift night")),
        "{out}"
    );
}

#[test]
fn a_shift_with_every_item_done_reads_finished_though_nobody_ended_it() {
    let f = Fixture::new("st-unended");
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", ALL_DONE);
    let standing = || {
        let all = shifts::all(&f.project).expect("the shifts read");
        let night = all.iter().find(|s| s.id == "night").expect("it is listed");
        night.standing()
    };
    for (stop, what) in [(None, "never stopped"), (Some("owner"), "stopped")] {
        if let Some(why) = stop {
            f.file("shifts/night/STOP", &format!("{why}\n"));
        }
        let out = told(&f);
        assert!(out.contains("Shift:       finished\n"), "{what}: {out}");
        assert_eq!(standing(), ShiftState::Ended, "{what}");
    }

    f.file(
        "shifts/night/punch-list.md",
        &ALL_DONE.replace("- [x] **2.", "- [ ] **2."),
    );
    std::fs::remove_file(f.project.join(".nightshift/shifts/night/STOP")).expect("removed");
    assert!(told(&f).contains("Shift:       not armed\n"));
    assert_eq!(
        standing(),
        ShiftState::Stopped,
        "worked, and set back since"
    );
}

#[test]
fn a_finished_shift_names_the_evidence_it_lacks_in_its_status_and_on_its_page() {
    let f = Fixture::new("st-no-evidence");
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        &ALL_DONE.replace(
            "aa11 -->\n",
            "aa11 -->\n  - Evidence: `seen.txt` check: block\n",
        ),
    );
    let read = || {
        let all = shifts::all(&f.project).expect("the shifts read");
        all.into_iter()
            .find(|s| s.id == "night")
            .expect("it is listed")
    };
    for (mark, what) in [
        (None, "never stopped"),
        (Some(("STOP", "owner\n")), "stopped"),
        (Some(("runtime/.ended", "shiftId=x\n")), "ended"),
    ] {
        if let Some((file, text)) = mark {
            f.file(&format!("shifts/night/{file}"), text);
        }
        let out = told(&f);
        for line in [
            "Shift:       finished, evidence missing\n",
            "evidence missing 1. One. (missing seen.txt)\n",
        ] {
            assert!(out.contains(line), "{what}: {out}");
        }
        let night = read();
        assert_eq!(night.standing(), ShiftState::Ended, "{what}");
        assert_eq!(night.evidence_missing, ["1. One."], "{what}");
    }

    f.file("shifts/night/receipts/01-one-aa11/seen.txt", "it ran\n");
    assert!(told(&f).contains("Shift:       finished\n"));
    assert_eq!(read().evidence_missing, [] as [std::string::String; 0]);
}

#[test]
fn a_shift_whose_list_has_no_title_is_called_by_its_own_name_live_and_filed() {
    let f = Fixture::new("st-untitled");
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", ALL_DONE);
    f.file("archive/dawn/punch-list.md", ALL_DONE);
    for folder in ["shifts/night", "archive/dawn"] {
        f.file(
            &format!("{folder}/runtime/computer-use/samples.tsv"),
            "1000\t9000\t50\t800\t1\t0\n",
        );
    }
    let mut called: Vec<(String, String)> = shifts::all(&f.project)
        .expect("the shifts read")
        .into_iter()
        .map(|s| (s.id, s.title))
        .collect();
    let mut used: Vec<(String, String)> = computer_use::of_project(&f.project)
        .expect("what they used reads")
        .shifts
        .into_iter()
        .map(|s| (s.id, s.title))
        .collect();
    let names = [("dawn~dawn", "dawn"), ("night", "night")]
        .map(|(id, title)| (id.to_owned(), title.to_owned()));
    called.sort();
    used.sort();
    assert_eq!(called, names);
    assert_eq!(used, names);
}

#[test]
fn status_refuses_as_the_shell_refuses() {
    let site = |f: &Fixture| f.file("punch-list.md", "## Items\n");
    for (name, rest) in [
        ("st-bogus", &["--bogus"][..]),
        ("st-help", &["--help"][..]),
        ("st-run-no-value", &["--shift"][..]),
    ] {
        compare_writes_as("status", name, site, project_args(rest), &normal);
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
