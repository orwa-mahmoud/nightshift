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
    crate::support::execute(schedule_command(f, seat, rest), None)
}

/// `command` run where a `codex` is installed, whatever the computer of the test has.
fn with_codex(mut command: Command, f: &Fixture) -> (String, String, i32) {
    let bin = f.project.join("agents");
    std::fs::create_dir_all(&bin).expect("the folder is made");
    let codex = bin.join(if cfg!(windows) { "codex.cmd" } else { "codex" });
    std::fs::write(&codex, "#!/bin/sh\n").expect("the stand-in is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755))
            .expect("it can run");
    }
    command.env("PATH", crate::support::system_path(&bin));
    crate::support::execute(command, None)
}

fn schedule_command(f: &Fixture, seat: &str, rest: &[&str]) -> Command {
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
        .envs(env(&f.project))
        .env_remove("NIGHTSHIFT_SHIFT");
    command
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
    // Only a POSIX shell can say whether an entry for one parses.
    if cfg!(unix) {
        let (out, err, code) = with_codex(
            schedule_command(&f, "codex", &["--preflight", "--target", "cron"]),
            &f,
        );
        assert_eq!(code, 0, "{out}{err}");
        assert!(
            out.contains("OK   recommended agent: codex exec -s workspace-write"),
            "{out}"
        );
    }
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
fn a_schedule_an_agent_or_a_time_zone_nobody_has_is_refused_with_the_ones_that_fit() {
    let f = Fixture::new("schedule-fits");
    site(&f);
    let (out, code) = schedule_in(&f, &["show", "abdc"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("there is no schedule named abdc; schedules: abcd (Nightly tests)"),
        "{out}"
    );
    let (out, code) = schedule_in(&f, &["show", "--start", "r132"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("there is no run named r132; runs: r123 (2026-12-12T00:05:00Z)"),
        "{out}"
    );
    let record = f
        .project
        .join(".nightshift/schedules/nightly-tests-abcd.md");
    let read = || std::fs::read_to_string(&record).expect("the record is there");
    let kept = read();
    for (flag, said, fits) in [
        ("--host", "clade", "claude"),
        ("--timezone", "Europe/Dubai", "Asia/Dubai"),
    ] {
        let (out, code) = schedule_in(&f, &["change", "abcd", flag, said]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(said) && out.contains(fits), "{out}");
    }
    assert_eq!(read(), kept);
}

#[test]
fn what_a_schedule_has_stays_when_nothing_has_that_name_any_more() {
    let f = Fixture::new("schedule-kept");
    site(&f);
    let gone = "timezone: Mars/Base\nkind: prompt\nhost: clade\n";
    f.file(
        "schedules/nightly-tests-abcd.md",
        &DAILY.replace("kind: prompt\n", gone),
    );
    let same = ["--host", "clade", "--timezone", "Mars/Base"];
    let named = ["change", "abcd", "--name", "Tests at night"];
    let (out, code) = schedule_in(&f, &[named, same].concat());
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Tests at night") && out.contains("clade"),
        "{out}"
    );
    let (out, code) = schedule_in(&f, &["change", "abcd", "--model", "opus"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("there is no agent named clade"), "{out}");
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

/// An app of an earlier version that is still open makes its own folder again.
#[test]
fn starts_an_earlier_app_still_records_are_listed_with_the_others() {
    let f = Fixture::new("schedule-earlier-app");
    site(&f);
    let schedules = if cfg!(windows) {
        f.project.join("AppData/nightshift/schedules")
    } else {
        f.project.join("xdg/nightshift/schedules")
    };
    let write = |rel: &str, text: &str| {
        let file = schedules.join(rel);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(file, text).expect("the record is written");
    };
    let start = |id: &str| START.replace("abcd", "wxyz").replace("r123", id);
    write(
        "everywhere-wxyz.md",
        &DAILY
            .replace("abcd", "wxyz")
            .replace("scope: project", "scope: person"),
    );
    write("starts/wxyz/first.md", &start("first"));
    write("runs/wxyz/later.md", &start("later"));
    let working = start("working").replace("outcome: done", "session: s1");
    write("runs/wxyz/working.md", &working);
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("schedule")
        .args(args(&f.project, &["list", "--schedule", "wxyz"]))
        .envs(env(&f.project))
        .env("APPDATA", f.project.join("AppData"));
    let (out, err, code) = crate::support::execute(command, None);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("first\tdone") && out.contains("later\tdone"),
        "{out}"
    );
    // The earlier app still has to write how this one ends.
    assert!(schedules.join("runs/wxyz/working.md").is_file());
}

/// Makes `project` a Git repository, which is all a shift needs to know how it works there.
fn repository(project: &Path) {
    let made = Command::new("git")
        .args(["init", "--quiet"])
        .arg(project)
        .status()
        .expect("git starts");
    assert!(made.success());
}

#[test]
fn a_shift_with_agents_is_scheduled_without_being_named_and_no_agent_is_offered() {
    let f = Fixture::new("schedule-agents");
    site(&f);
    repository(&f.project);
    f.file("state-version", "4\n");
    for shift in [
        "night",
        "night/agents/builder-ab12",
        "night/agents/review-ab12",
    ] {
        f.file(
            &format!("shifts/{shift}/punch-list.md"),
            "## Items\n- [ ] **1. One.** <!-- id: aa11 -->\n",
        );
    }
    let cron = ["--at", "04:05", "--target", "cron"];
    let (out, err, code) = schedule(&f, "claude", &cron);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        cron_line(&out).contains("NIGHTSHIFT_SHIFT='night' "),
        "{out}"
    );
    f.file("shifts/day/punch-list.md", "## Items\n");
    let (out, err, code) = schedule(&f, "claude", &cron);
    assert_eq!(code, 1, "{out}");
    assert!(err.trim_end().ends_with("one of day night"), "{err}");
}

/// A program in `bin` that prints where it is started and with what.
#[cfg(unix)]
fn stand_in(bin: &Path, name: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(bin).expect("the folder is made");
    let program = bin.join(name);
    std::fs::write(
        &program,
        "#!/bin/sh\nprintf 'started in %s with %s\\n' \"$(pwd -P)\" \"$*\"\n",
    )
    .expect("the program");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("it runs");
}

/// `ns schedule` on the project in `project`, with `path` as its `PATH`.
#[cfg(unix)]
fn printed(home: &Path, project: &Path, path: &str, rest: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("schedule")
        .args(args(project, rest))
        .envs(env(home))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env("PATH", path)
        // The projects and tools of a test stand for lasting ones, whatever folder they are in.
        .env("TMPDIR", home.join("session-tmp"));
    crate::support::execute(command, None)
}

/// What cron hands its shell of a crontab line: as much as it keeps, up to a bare `%`.
#[cfg(unix)]
fn as_cron_runs(line: &str) -> String {
    let command = line.splitn(6, ' ').nth(5).expect("a command");
    let mut given = String::new();
    for c in command.chars().take(999) {
        if c == '%' {
            if !given.ends_with('\\') {
                break;
            }
            given.pop();
        }
        given.push(c);
    }
    given
}

/// Whether `command` ends well in a shell with the system's own folders alone on its `PATH`.
#[cfg(unix)]
fn runs_bare(command: &str) -> bool {
    Command::new("/bin/sh")
        .args(["-c", command])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .status()
        .expect("the shell starts")
        .success()
}

/// A scheduler starts with the system's own folders on `PATH`; the agent is installed elsewhere. The
/// `PATH` is longer than all cron keeps of a command.
#[cfg(unix)]
#[test]
fn a_printed_cron_entry_starts_its_agent_whatever_the_path_and_the_folders_name() {
    let f = Fixture::new("schedule-path");
    site(&f);
    let bin = f.project.join("tools/bin");
    stand_in(&bin, "my-agent");
    let mut path = vec![bin.display().to_string()];
    for n in 0..40 {
        let folder = f
            .project
            .join(format!("other/a-tool-with-a-long-name-{n}/bin"));
        std::fs::create_dir_all(&folder).expect("the folder is made");
        path.push(folder.display().to_string());
    }
    path.extend(["/usr/bin".to_owned(), "/bin".to_owned()]);
    let path = path.join(":");
    for name in [
        "plain",
        "pct%d and 5%",
        "it's a \"q\" & <b>",
        "do$HOME `id` llar",
        "back\\%slash\\\\two",
    ] {
        let project = f.project.join("projects").join(name);
        let state = project.join(".nightshift");
        std::fs::create_dir_all(&state).expect("the folder is made");
        repository(&project);
        let (out, err, code) = printed(
            &f.project,
            &project,
            &path,
            &["--at", "04:05", "--target", "cron", "--agent", "my-agent"],
        );
        assert_eq!(code, 0, "{name}: {out}{err}");
        let line = cron_line(&out);
        assert!(runs_bare(&as_cron_runs(line)), "{name}: {line}");
        let project = project.canonicalize().expect("the project");
        assert_eq!(
            std::fs::read_to_string(state.join("scheduled.log")).expect("the entry writes its log"),
            format!("started in {} with /nightshift:start\n", project.display())
        );
        // The one command that installs it puts the same line in the crontab.
        let install = out
            .lines()
            .find_map(|l| l.trim().strip_prefix("( crontab -l 2>/dev/null; "))
            .and_then(|l| l.strip_suffix(" ) | crontab -"))
            .expect("the install command");
        for shell in ["/bin/sh", "bash"] {
            let installed = Command::new(shell)
                .args(["-c", install])
                .output()
                .expect("the shell starts");
            assert_eq!(
                String::from_utf8_lossy(&installed.stdout).trim_end(),
                line,
                "{name}"
            );
        }
    }
}

/// What systemd hands the shell of a printed service: the quotes off its argument, and `%%` and `$$`
/// read as one sign.
#[cfg(unix)]
fn as_systemd_runs(printed: &str) -> String {
    let argument = printed
        .lines()
        .find_map(|l| l.strip_prefix("ExecStart=/bin/sh -c \""))
        .and_then(|l| l.strip_suffix('"'))
        .expect("a command");
    let mut given = String::new();
    let mut chars = argument.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => given.extend(chars.next()),
            '%' | '$' => {
                assert_eq!(chars.next(), Some(c), "{argument}");
                given.push(c);
            }
            c => given.push(c),
        }
    }
    given
}

#[cfg(unix)]
#[test]
fn a_printed_systemd_service_starts_its_agent_whatever_the_folders_name() {
    let f = Fixture::new("schedule-systemd");
    site(&f);
    let bin = f.project.join("tools/bin");
    stand_in(&bin, "my-agent");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    for name in ["plain", "it's 5% of $HOME \"q\" `id` back\\two"] {
        let project = f.project.join("projects").join(name);
        std::fs::create_dir_all(project.join(".nightshift")).expect("the folder is made");
        repository(&project);
        let rest = [
            "--at", "04:05", "--target", "systemd", "--agent", "my-agent",
        ];
        let (out, err, code) = printed(&f.project, &project, &path, &rest);
        assert_eq!(code, 0, "{name}: {out}{err}");
        // systemd takes a quote around a folder as part of its name, and starts nothing.
        assert!(!out.contains("WorkingDirectory=\""), "{out}");
        assert!(runs_bare(&as_systemd_runs(&out)), "{name}: {out}");
        let log = project.join(".nightshift/scheduled.log");
        assert!(
            std::fs::read_to_string(log)
                .expect("the entry writes its log")
                .ends_with("with /nightshift:start\n"),
            "{name}"
        );
    }
}

/// An entry outlives the session it is printed in, so a folder of that session is left out, and the
/// link a version manager keeps stands before the folder of one version.
#[cfg(unix)]
#[test]
fn a_printed_path_holds_the_folders_that_last() {
    let f = Fixture::new("schedule-lasting");
    site(&f);
    // Beside the program, as `/tmp` would not last; a checkout whose own folder has a made-up name
    // would not either, so there the project's folder holds them.
    let beside =
        Path::new(env!("CARGO_BIN_EXE_ns")).with_file_name(format!("tools-{}", std::process::id()));
    let made_up = beside
        .iter()
        .any(|name| name.len() >= 16 && name.as_encoded_bytes().iter().all(u8::is_ascii_hexdigit));
    let home = if made_up {
        f.project.join("tools")
    } else {
        beside
    };
    stand_in(&home.join("node/v22.1.0/bin"), "my-agent");
    std::os::unix::fs::symlink(home.join("node/v22.1.0"), home.join("node/current"))
        .expect("the link is made");
    let session = home.join("0e045084b27d0c42e487964d5d29ffa5");
    stand_in(&session, "rm");
    let path = format!(
        "{}:{}:/usr/bin:/bin",
        session.display(),
        home.join("node/v22.1.0/bin").display()
    );
    let rest = [
        "--at", "04:05", "--target", "launchd", "--agent", "my-agent",
    ];
    let (out, err, code) = printed(&f.project, &f.project, &path, &rest);
    std::fs::remove_dir_all(&home).expect("the tools are removed");
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("0e045084b27d0c42"), "{out}");
    let current = out.find("/node/current/bin:").expect("the link is there");
    let version = out.find("/node/v22.1.0/bin:").expect("the version is too");
    assert!(current < version, "{out}");
    // The agent is found whatever becomes of that version, so there is nothing to say of it.
    assert!(!out.contains("Note: my-agent"), "{out}");
}

#[cfg(unix)]
#[test]
fn the_preflight_refuses_an_entry_that_would_not_run() {
    let f = Fixture::new("schedule-refused");
    site(&f);
    let bin = f.project.join("tools/bin");
    stand_in(&bin, "my-agent");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let long = format!("my-agent {}", "x".repeat(999));
    for (agent, at_fault) in [
        ("my-agent", None),
        ("no-such-agent", Some("no-such-agent is not on PATH")),
        (long.as_str(), Some("cron keeps 999 characters")),
    ] {
        let rest = ["--preflight", "--target", "cron", "--agent", agent];
        let (out, err, code) = printed(&f.project, &f.project, &path, &rest);
        assert_eq!(code, i32::from(at_fault.is_some()), "{out}{err}");
        assert!(at_fault.is_none_or(|why| out.contains(why)), "{out}");
    }
    let rest = ["--at", "04:05", "--target", "cron", "--agent", &long];
    let (out, err, code) = printed(&f.project, &f.project, &path, &rest);
    assert_eq!(code, 1, "{out}");
    assert!(err.contains("cron keeps 999 characters"), "{err}");
}

#[test]
fn a_plans_schedule_runs_on_the_plans_own_coordinator_until_it_names_an_agent() {
    use nightshift_application::app::schedules::{seat_of, Wanted};

    let f = Fixture::new("schedule-coordinator");
    site(&f);
    f.file("state-version", "4\n");
    f.file(
        "plans/export/punch-list.md",
        "# Export\n\n## Shift\n\n- Main: cursor model auto\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    let project = f.project.display().to_string();
    let runs_on = |agent: &str| {
        let record = format!("---\nid: pl4n\nscope: project\nname: Export\nstatus: active\ncadence: daily\ntime: 04:05\nkind: plan\nplan: export\n{agent}overlap: skip\nmissed: run\ncreated: 2026-12-12 09:00 (UTC+04:00)\n---\n# Export\n");
        let schedule =
            nightshift_domain::scheduled::parse(&record, "export-pl4n.md", Some(&project))
                .expect("the schedule reads");
        let seat = seat_of(&Wanted::of(&schedule)).expect("an agent is found");
        (seat.host, seat.model)
    };
    assert_eq!(runs_on(""), ("cursor".into(), Some("auto".into())));
    assert_eq!(runs_on("host: claude\n"), ("claude".into(), None));
}
