//! `ns schedule` answers and writes as `runtime/schedule.sh` does: the launchd, cron and systemd
//! entries it prints, list, remove and the preflight report, and the schedule and run records
//! added, shown, listed, changed, paused, resumed and removed, with their refusals.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_writes_env, Fixture};

fn rules() -> String {
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/config/nightshift-rules-template.json");
    std::fs::read_to_string(template).expect("the rules template reads")
}

const DAILY: &str = "---\nid: abcd\nscope: project\nname: Nightly tests\nstatus: active\ncadence: daily\ntime: 04:05\nkind: prompt\noverlap: skip\nmissed: run\ncreated: 2026-12-12 09:00 (UTC+04:00)\n---\n# Nightly tests\n\n## Prompt\n\nrun the tests\n";

const RUN: &str =
    "---\nid: r123\nschedule: abcd\nstarted: 2026-12-12T00:05:00Z\noutcome: done\n---\nall green\n";

fn site(f: &Fixture) {
    f.file("rules.json", &rules());
    f.file(
        "punch-list.md",
        "## Items\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("work-mode", "artifact\n");
    f.file("schedules/nightly-tests-abcd.md", DAILY);
    f.file("schedules/runs/abcd/r123.md", RUN);
    for dir in ["home", "xdg"] {
        std::fs::create_dir_all(f.project.join(dir)).expect("the folder is made");
    }
}

/// The user folders inside each fixture, so neither run reads the person's own.
fn env(project: &Path) -> Vec<(String, String)> {
    vec![
        (
            "HOME".to_owned(),
            project.join("home").display().to_string(),
        ),
        (
            "XDG_CONFIG_HOME".to_owned(),
            project.join("xdg").display().to_string(),
        ),
    ]
}

fn normal(t: &str) -> String {
    // The program each runtime names in its own "check what is registered" line, and the entry's
    // checksum of the fixture's own path.
    let t = Regex::new(r"Check what is registered: '[^']*'( schedule)? --project")
        .expect("compiles")
        .replace_all(t, "Check what is registered: <ns schedule> --project");
    let t = Regex::new(r"ns-contract-[0-9]+-[0-9]+-[a-z-]+?-(shell|native)-[0-9]+")
        .expect("compiles")
        .replace_all(&t, "<entry>");
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2} \(UTC[+-][0-9:]+\)")
        .expect("compiles")
        .replace_all(&t, "<time>");
    // What the preflight finds installed on the machine it runs on: each host's CLI, and macOS's
    // plist linter, which checks the syntax where it exists and the structure elsewhere.
    let t = Regex::new(r"(?m)^(?:OK   binary .*|WARN \S+ is not on PATH — .*)$")
        .expect("compiles")
        .replace_all(&t, "<the host CLI as installed>");
    Regex::new(r"(?m)^OK   launchd plist (?:syntax|structure)$")
        .expect("compiles")
        .replace_all(&t, "OK   launchd plist <checked>")
        .into_owned()
}

fn args(project: &Path, rest: &[&str]) -> Vec<String> {
    let mut a: Vec<String> = rest.iter().map(|s| (*s).to_owned()).collect();
    a.extend(["--project".to_owned(), project.display().to_string()]);
    a
}

fn compare(name: &str, rest: &[&str]) {
    compare_writes_env(
        "schedule",
        &format!("schedule-{name}"),
        None,
        site,
        |p| args(p, rest),
        &env,
        &normal,
    );
}

#[test]
fn entries_are_printed_as_the_shell_prints_them() {
    let cases: [(&str, &[&str]); 9] = [
        ("launchd", &["--at", "04:05", "--target", "launchd"]),
        (
            "cron",
            &[
                "--at",
                "23:30",
                "--target",
                "cron",
                "--agent",
                "codex exec -s danger-full-access",
            ],
        ),
        ("systemd", &["--at", "07:00", "--target", "systemd"]),
        ("list", &["--list", "--target", "cron"]),
        ("remove", &["--remove", "--target", "systemd"]),
        ("preflight", &["--preflight", "--target", "cron"]),
        ("bad-at", &["--at", "4pm"]),
        ("bad-target", &["--at", "04:05", "--target", "windows"]),
        ("unknown", &["--colour"]),
    ];
    for (name, rest) in cases {
        compare(name, rest);
    }
}

#[test]
fn schedule_records_change_as_the_shell_changes_them() {
    let cases: [(&str, &[&str]); 11] = [
        (
            "add",
            &[
                "add",
                "--id",
                "wxyz",
                "--name",
                "Weekly review",
                "--cadence",
                "weekly",
                "--time",
                "08:00",
                "--weekdays",
                "friday, Mon",
                "--plan",
                "Later",
            ],
        ),
        (
            "add-person",
            &[
                "add",
                "--id",
                "pqrs",
                "--scope",
                "person",
                "--name",
                "Everywhere",
                "--cadence",
                "hours",
                "--every",
                "06",
                "--prompt",
                "tidy",
                "--projects",
                "a, b",
            ],
        ),
        ("show", &["show", "abcd"]),
        ("list", &["list"]),
        (
            "change",
            &[
                "change",
                "abcd",
                "--name",
                "Nightly suite",
                "--context",
                "the main repo",
            ],
        ),
        ("pause", &["pause", "abcd", "--until", "2027-01-31"]),
        ("resume", &["resume", "--id", "abcd"]),
        ("remove", &["remove", "abcd"]),
        (
            "weekly-no-days",
            &[
                "add",
                "--name",
                "W",
                "--cadence",
                "weekly",
                "--time",
                "08:00",
                "--prompt",
                "x",
            ],
        ),
        (
            "both-kinds",
            &[
                "add",
                "--name",
                "W",
                "--cadence",
                "daily",
                "--time",
                "08:00",
                "--prompt",
                "x",
                "--plan",
                "y",
            ],
        ),
        ("no-command", &["--name", "x"]),
    ];
    for (name, rest) in cases {
        compare(&format!("record-{name}"), rest);
    }
}

#[test]
fn run_records_change_as_the_shell_changes_them() {
    let cases: [(&str, &[&str]); 5] = [
        (
            "add-run",
            &[
                "add",
                "--schedule",
                "abcd",
                "--id",
                "s456",
                "--started",
                "2026-12-13T00:05:00Z",
                "--outcome",
                "failed",
                "--note",
                "two failures",
            ],
        ),
        ("list-runs", &["list", "--schedule", "abcd"]),
        ("show-run", &["show", "--run", "r123"]),
        (
            "change-run",
            &[
                "change",
                "--run",
                "r123",
                "--minutes",
                "042",
                "--tokens",
                "1200",
            ],
        ),
        ("remove-run", &["remove", "--run", "r123"]),
    ];
    for (name, rest) in cases {
        compare(&format!("record-{name}"), rest);
    }
}

/// `ns schedule` with `rest` in a fixture's project; its output and exit.
fn schedule_in(f: &Fixture, rest: &[&str]) -> (String, i32) {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_ns"));
    command.arg("schedule").args(args(&f.project, rest));
    for (k, v) in env(&f.project) {
        command.env(k, v);
    }
    let (out, err, code) = crate::support::execute(command, None);
    (format!("{out}{err}"), code)
}

#[test]
fn a_cleanup_schedule_starts_no_agent_and_belongs_to_a_project() {
    let f = Fixture::new("schedule-clean");
    site(&f);
    let add = |rest: &[&str]| {
        let mut all = vec!["add", "--name", "Sweep", "--cadence", "daily", "--time", "03:00"];
        all.extend_from_slice(rest);
        schedule_in(&f, &all)
    };
    let (out, code) = add(&["--id", "swep", "--clean", "apply"]);
    assert_eq!(code, 0, "{out}");
    let file = std::fs::read_dir(f.project.join(".nightshift/schedules"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().contains("swep"))
        .expect("the record is written");
    let text = std::fs::read_to_string(&file).unwrap();
    let parsed = nightshift_domain::scheduled::parse(&text, "swep.md", Some(&f.project.display().to_string()))
        .expect("the record reads");
    assert_eq!((parsed.kind.as_str(), parsed.clean.as_deref()), ("clean", Some("apply")));
    assert_eq!(parsed.host, None, "no agent is named");
    for (refused, why) in [
        (&["--id", "swe2", "--clean", "soon"][..], "--clean is preview or apply"),
        (&["--id", "swe3", "--clean", "apply", "--scope", "person"][..], "belongs to a project"),
        (&["--id", "swe4", "--clean", "apply", "--prompt", "hi"][..], "starts no agent"),
    ] {
        let (out, code) = add(refused);
        assert_ne!(code, 0, "{refused:?} was taken: {out}");
        assert!(out.contains(why), "{out}");
    }
}
