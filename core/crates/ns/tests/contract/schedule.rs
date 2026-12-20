//! `ns schedule`: the entry each scheduler gets starts the agent in the project at the access the
//! owner chose, and the records of schedules and of their starts are added, shown, listed, changed, paused,
//! resumed and removed as `runtime/schedule.sh` did, with their refusals.

use std::path::Path;
use std::process::Command;

use regex::Regex;

use crate::support::{compare_writes_env, Fixture};

fn rules() -> String {
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/config/nightshift-rules-template.json");
    std::fs::read_to_string(template).expect("the rules template reads")
}

const DAILY: &str = "---\nid: abcd\nscope: project\nname: Nightly tests\nstatus: active\ncadence: daily\ntime: 04:05\nkind: prompt\noverlap: skip\nmissed: run\ncreated: 2026-12-12 09:00 (UTC+04:00)\n---\n# Nightly tests\n\n## Prompt\n\nrun the tests\n";

const START: &str =
    "---\nid: r123\nschedule: abcd\nstarted: 2026-12-12T00:05:00Z\noutcome: done\n---\nall green\n";

fn site(f: &Fixture) {
    f.file("rules.json", &rules());
    f.file(
        "punch-list.md",
        "## Items\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("work-mode", "artifact\n");
    f.file("schedules/nightly-tests-abcd.md", DAILY);
    f.file("schedules/starts/abcd/r123.md", START);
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

/// `ns schedule` with `rest` on `f`, its scheduled host `seat` from the person's agents file:
/// what it printed, what it said on its error stream, and its exit code.
fn schedule(f: &Fixture, seat: &str, rest: &[&str]) -> (String, String, i32) {
    let agents = f.project.join("xdg/nightshift/agents.json");
    std::fs::create_dir_all(agents.parent().expect("a folder")).expect("the folder is made");
    std::fs::write(
        &agents,
        format!(r#"{{"defaults": {{"schedule": "{seat}"}}}}"#),
    )
    .expect("the agents file is written");
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("schedule")
        .args(args(&f.project, rest))
        .envs(env(&f.project));
    crate::support::execute(command, None)
}

/// The scheduled command line of a cron entry: what runs in the project, before its marker.
fn cron_line(out: &str) -> &str {
    out.lines()
        .map(str::trim)
        .find(|l| l.contains("* * * cd "))
        .unwrap_or_else(|| panic!("no cron line in {out}"))
}

const PROJECT_CODEX: &str =
    "codex exec -s workspace-write -c approval_policy=never --add-dir .git '/nightshift:start'";
const FULL_CODEX: &str = "codex exec -s danger-full-access '/nightshift:start'";

#[test]
fn a_scheduled_codex_run_stays_in_the_project_and_never_asks_unless_full_access_is_chosen() {
    let f = Fixture::new("schedule-access");
    site(&f);
    let cron = ["--at", "23:30", "--target", "cron"];

    let (out, err, code) = schedule(&f, "codex", &cron);
    assert_eq!(code, 0, "{out}{err}");
    let line = cron_line(&out);
    assert!(line.starts_with("30 23 * * * cd "), "{line}");
    assert!(line.contains(PROJECT_CODEX), "{line}");
    assert!(
        out.contains("Note: This schedule runs Codex inside the project only."),
        "{out}"
    );

    let (out, _, code) = schedule(&f, "codex", &[&cron[..], &["--access", "full"]].concat());
    assert_eq!(code, 0);
    assert!(cron_line(&out).contains(FULL_CODEX), "{out}");
    assert!(!out.contains("Note:"), "{out}");

    // The project's own rules choose the access, and the words the owner is told.
    let rules = rules().replacen('{', r#"{ "schedule": { "codexAccess": "full" },"#, 1);
    f.file("rules.json", &rules);
    let (out, _, _) = schedule(&f, "codex", &cron);
    assert!(cron_line(&out).contains(FULL_CODEX), "{out}");
    let quiet = rules.replacen(
        r#""codexAccess": "full""#,
        r#""accessNote": "Mind the sandbox.""#,
        1,
    );
    f.file("rules.json", &quiet);
    let (out, _, _) = schedule(&f, "codex", &cron);
    assert!(cron_line(&out).contains(PROJECT_CODEX), "{out}");
    assert!(out.contains("Note: Mind the sandbox."), "{out}");

    // A named agent runs as given, and an access that is not one refuses.
    let (out, _, code) = schedule(
        &f,
        "codex",
        &[&cron[..], &["--agent", "my-agent --flag"]].concat(),
    );
    assert_eq!(code, 0);
    assert!(
        cron_line(&out).contains("my-agent --flag '/nightshift:start'"),
        "{out}"
    );
    let (_, err, code) = schedule(
        &f,
        "codex",
        &[&cron[..], &["--access", "sideways"]].concat(),
    );
    assert_eq!(code, 1);
    assert!(
        err.contains("--access must be project or full, got sideways"),
        "{err}"
    );
}

#[test]
fn every_scheduler_starts_the_agent_in_the_project_and_bad_input_is_refused() {
    let f = Fixture::new("schedule-targets");
    site(&f);
    let project = f
        .project
        .file_name()
        .expect("a folder name")
        .to_string_lossy()
        .into_owned();
    for target in ["launchd", "systemd", "cron"] {
        let (out, err, code) = schedule(&f, "claude", &["--at", "04:05", "--target", target]);
        assert_eq!(code, 0, "{target}: {out}{err}");
        assert!(
            out.contains(&project)
                && out.contains("claude -p ")
                && out.contains("/nightshift:start"),
            "{target}: {out}"
        );
        assert!(!out.contains("Note:"), "{target}: {out}");
    }
    let (out, err, code) = schedule(&f, "codex", &["--preflight", "--target", "cron"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("OK   recommended agent: codex exec -s workspace-write"),
        "{out}"
    );
    for (rest, said) in [
        (&["--at", "4pm"][..], "--at needs a 24-hour HH:MM, got 4pm"),
        (
            &["--at", "04:05", "--target", "windows"][..],
            "--target must be launchd, cron, systemd, or task-scheduler",
        ),
        (&["--colour"][..], "unknown argument: --colour"),
    ] {
        let (_, err, code) = schedule(&f, "claude", rest);
        assert_eq!(code, 1, "{rest:?}");
        assert!(err.contains(said), "{rest:?}: {err}");
    }
}

#[test]
fn a_schedule_record_keeps_the_access_it_is_given_and_refuses_another() {
    let f = Fixture::new("schedule-record-access");
    site(&f);
    let add = |access: &str| {
        schedule(
            &f,
            "codex",
            &[
                "add",
                "--id",
                "acc1",
                "--name",
                "Nightly",
                "--cadence",
                "daily",
                "--time",
                "03:00",
                "--prompt",
                "tidy",
                "--access",
                access,
            ],
        )
    };
    let (out, err, code) = add("full");
    assert_eq!(code, 0, "{out}{err}");
    let record = std::fs::read_dir(f.project.join(".nightshift/schedules"))
        .expect("the schedules folder")
        .filter_map(Result::ok)
        .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default())
        .find(|text| text.contains("id: acc1"))
        .expect("the record is written");
    assert!(record.contains("\naccess: full\n"), "{record}");
    let (_, err, code) = add("sideways");
    assert_eq!(code, 1);
    assert!(
        err.contains("--access must be project or full, got sideways"),
        "{err}"
    );
}

#[test]
fn schedule_records_change_as_the_shell_changes_them() {
    let cases: [(&str, &[&str]); 10] = [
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
    ];
    for (name, rest) in cases {
        compare(&format!("record-{name}"), rest);
    }
}

#[test]
fn start_records_change_as_the_shell_changes_them() {
    let cases: [(&str, &[&str]); 5] = [
        (
            "add-start",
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
        ("list-starts", &["list", "--schedule", "abcd"]),
        ("show-start", &["show", "--start", "r123"]),
        (
            "change-start",
            &[
                "change",
                "--start",
                "r123",
                "--minutes",
                "042",
                "--tokens",
                "1200",
            ],
        ),
        ("remove-start", &["remove", "--start", "r123"]),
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
        let mut all = vec![
            "add",
            "--name",
            "Sweep",
            "--cadence",
            "daily",
            "--time",
            "03:00",
        ];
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
    let parsed = nightshift_domain::scheduled::parse(
        &text,
        "swep.md",
        Some(&f.project.display().to_string()),
    )
    .expect("the record reads");
    assert_eq!(
        (parsed.kind.as_str(), parsed.clean.as_deref()),
        ("clean", Some("apply"))
    );
    assert_eq!(parsed.host, None, "no agent is named");
    for (refused, why) in [
        (
            &["--id", "swe2", "--clean", "soon"][..],
            "--clean is preview or apply",
        ),
        (
            &["--id", "swe3", "--clean", "apply", "--scope", "person"][..],
            "belongs to a project",
        ),
        (
            &["--id", "swe4", "--clean", "apply", "--prompt", "hi"][..],
            "starts no agent",
        ),
    ] {
        let (out, code) = add(refused);
        assert_ne!(code, 0, "{refused:?} was taken: {out}");
        assert!(out.contains(why), "{out}");
    }
}

#[test]
fn an_organize_schedule_and_a_cleanup_schedule_each_set_up_only_themselves() {
    let f = Fixture::new("schedule-apart");
    site(&f);
    let records = || -> Vec<String> {
        std::fs::read_dir(f.project.join(".nightshift/schedules"))
            .unwrap()
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| std::fs::read_to_string(e.path()).unwrap())
            .collect()
    };
    let before = records().len();
    let (out, code) = schedule_in(
        &f,
        &[
            "add",
            "--id",
            "orgz",
            "--name",
            "Organize",
            "--cadence",
            "weekly",
            "--time",
            "06:00",
            "--weekdays",
            "sunday",
            "--prompt",
            "Organize the filed history.",
            "--skill",
            "organize-history",
        ],
    );
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        records().len(),
        before + 1,
        "organizing schedules no cleanup"
    );
    let (out, code) = schedule_in(
        &f,
        &[
            "add",
            "--id",
            "clnz",
            "--name",
            "Sweep",
            "--cadence",
            "daily",
            "--time",
            "03:00",
            "--clean",
            "preview",
        ],
    );
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        records().len(),
        before + 2,
        "a cleanup schedules no organizing"
    );
    let parsed: Vec<nightshift_domain::scheduled::Schedule> = records()
        .iter()
        .filter_map(|t| {
            nightshift_domain::scheduled::parse(t, "x.md", Some(&f.project.display().to_string()))
                .ok()
        })
        .collect();
    let organize = parsed.iter().find(|s| s.id == "orgz").unwrap();
    assert_eq!(
        (
            organize.kind.as_str(),
            organize.skill.as_deref(),
            organize.clean.as_deref()
        ),
        ("prompt", Some("organize-history"), None)
    );
    let sweep = parsed.iter().find(|s| s.id == "clnz").unwrap();
    assert_eq!(
        (
            sweep.kind.as_str(),
            sweep.skill.as_deref(),
            sweep.clean.as_deref()
        ),
        ("clean", None, Some("preview"))
    );
}

#[test]
fn a_start_names_the_shift_a_plan_began_and_the_conversation_a_prompt_did() {
    let f = Fixture::new("schedule-starts");
    site(&f);
    let record = |id: &str, flag: &str, value: &str| {
        let (out, code) = schedule_in(&f, &["add", "--schedule", "abcd", "--id", id, flag, value]);
        assert_eq!(code, 0, "{out}");
        std::fs::read_to_string(
            f.project
                .join(format!(".nightshift/schedules/starts/abcd/{id}.md")),
        )
        .expect("the start is recorded")
    };
    let read = |text: &str| {
        nightshift_domain::scheduled::parse_start(text, &["done"]).expect("the record reads")
    };
    let plan = read(&record("pl4n", "--shift", "night"));
    assert_eq!(
        (plan.shift.as_deref(), plan.session.as_deref()),
        (Some("night"), None)
    );
    let prompt = read(&record("pr0m", "--session", "s-1"));
    assert_eq!(
        (prompt.shift.as_deref(), prompt.session.as_deref()),
        (None, Some("s-1"))
    );
    let (out, _) = schedule_in(&f, &["list", "--schedule", "abcd"]);
    assert!(
        out.contains("\tshift night\n") && out.contains("\tsession s-1\n"),
        "{out}"
    );
    // Both are changed by their own id, whatever they name.
    let (out, code) = schedule_in(
        &f,
        &[
            "change",
            "--start",
            "pl4n",
            "--shift",
            "day",
            "--outcome",
            "done",
        ],
    );
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("\nshift: day\n"), "{out}");
}

#[test]
fn starts_the_person_kept_before_are_read_and_kept_in_the_current_folder() {
    let f = Fixture::new("schedule-person-starts");
    site(&f);
    let schedules = if cfg!(windows) {
        f.project.join("AppData/nightshift/schedules")
    } else {
        f.project.join("xdg/nightshift/schedules")
    };
    std::fs::create_dir_all(schedules.join("runs/wxyz")).expect("the earlier folder");
    std::fs::write(
        schedules.join("everywhere-wxyz.md"),
        DAILY
            .replace("abcd", "wxyz")
            .replace("scope: project", "scope: person"),
    )
    .expect("the schedule");
    std::fs::write(
        schedules.join("runs/wxyz/r789.md"),
        START.replace("abcd", "wxyz").replace("r123", "r789"),
    )
    .expect("an earlier start");
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("schedule")
        .args(args(&f.project, &["list", "--schedule", "wxyz"]))
        .envs(env(&f.project))
        .env("APPDATA", f.project.join("AppData"));
    let (out, err, code) = crate::support::execute(command, None);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.starts_with("r789\tdone\t"), "{out}");
    assert!(schedules.join("starts/wxyz/r789.md").is_file());
    assert!(!schedules.join("runs").exists());
}

/// A scheduler starts with the system's own folders on `PATH`; the agent is installed elsewhere.
#[cfg(unix)]
#[test]
fn a_printed_entry_starts_its_agent_from_the_schedulers_own_environment() {
    use std::os::unix::fs::PermissionsExt as _;
    let f = Fixture::new("schedule-path");
    site(&f);
    f.file("runtime/.keep", "");
    let bin = f.project.join("tools/bin");
    std::fs::create_dir_all(&bin).expect("the folder is made");
    let agent = bin.join("my-agent");
    std::fs::write(&agent, "#!/bin/sh\necho \"started with $*\"\n").expect("the agent");
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).expect("it runs");
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("schedule")
        .args(args(
            &f.project,
            &["--at", "04:05", "--target", "cron", "--agent", "my-agent"],
        ))
        .envs(env(&f.project))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    let (out, err, code) = crate::support::execute(command, None);
    assert_eq!(code, 0, "{out}{err}");
    let started = Command::new("/bin/sh")
        .args(["-c", cron_line(&out).trim_start_matches("5 4 * * * ")])
        .env("PATH", "/usr/bin:/bin")
        .status()
        .expect("the shell starts");
    assert!(started.success(), "{out}");
    let log = f.project.join(".nightshift/scheduled.log");
    let log = std::fs::read_to_string(log).expect("the entry writes its log");
    assert_eq!(log, "started with /nightshift:start\n");
}
