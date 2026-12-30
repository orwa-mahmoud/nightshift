//! `ns doctor` diagnoses a site as the shell does: no state folder, a valid and a broken link, a
//! legacy workspace with the move it offers, a full run, agents, a live watchman, every lease
//! state, rules that are missing, broken or carry bad settings, an owner asked by phone, a Codex
//! identity, an interrupted install, files Git should not track, several runs, and the usage
//! errors. Commands are compared by verb: the native core names `ns <verb>` where the shell named
//! its own script.

use regex::Regex;

use crate::status::{agents, full, now};
use crate::support::{compare_writes_as, compare_writes_named, project_args, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

fn normal(t: &str) -> String {
    let launcher =
        nightshift_application::installed::plugin::ns_command(Some(&crate::support::plugin_root()));
    let t = t.replace(&crate::support::spelled(&launcher), "ns");
    let t = Regex::new(r"\S*/runtime/(?:ns |([a-z-]+)\.sh)")
        .expect("compiles")
        .replace_all(&t, |c: &regex::Captures<'_>| {
            c.get(1)
                .map_or_else(|| "ns ".to_owned(), |v| format!("ns {}", v.as_str()))
        });
    let t = Regex::new(r"remaining=[0-9]+s")
        .expect("compiles")
        .replace_all(&t, "remaining=<n>s");
    // A deadline the fixture sets a few minutes from now.
    let t = Regex::new(r"deadline=1[0-9]{9}\b")
        .expect("compiles")
        .replace_all(&t, "deadline=<epoch>");
    let t = Regex::new(r"(idle for|last tool call) -?[0-9]+ ?m")
        .expect("compiles")
        .replace_all(&t, "$1 <n>m");
    // What the loop guard cannot see on a host is a fact only the core reports; its own test
    // reads those lines.
    let t = Regex::new(r"(?m)^loopGuard [^\n]*\n")
        .expect("compiles")
        .replace_all(&t, "");
    t.into_owned()
}

fn night(name: &str, build: &dyn Fn(&Fixture)) {
    compare_writes_named(
        "doctor",
        name,
        Some("night"),
        build,
        project_args(&[]),
        &normal,
    );
}

fn plain(name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_as("doctor", name, build, project_args(rest), &normal);
}

#[test]
fn doctor_diagnoses_a_shift_as_the_shell_does() {
    night("dr-full", &full);
    night("dr-helpers", &agents);
    let live = |f: &Fixture| {
        full(f);
        let me = std::process::id();
        let start = nightshift_application::system::process::start_time(&me.to_string());
        f.file(
            "shifts/night/runtime/.watchman",
            &format!("{me}\nstart:{start}\nscript:/nowhere/runtime/claude/watchman.sh\n"),
        );
        f.file("shifts/night/runtime/.watch-reason", "clock-out-failed\n");
        f.file(
            "shifts/night/runtime/.shift-lease",
            &format!("sid-1\nclaude\n3\n\n{me}\n\n"),
        );
    };
    night("dr-live", &live);
    let recovery = |f: &Fixture| {
        full(f);
        f.file(
            "shifts/night/runtime/.shift-lease",
            "sid-1\ncodex\n2\nn0nce\n999999\nx\n",
        );
        f.file(
            "shifts/night/runtime/.shift-session",
            "019a-not-a-uuid\n/nowhere/rollout.jsonl\n999999\n\ncodex\n",
        );
        f.file(
            "shifts/night/runtime/.watchman",
            &format!(
                "{0}\nstart:{1}\n",
                std::process::id(),
                nightshift_application::system::process::start_time(
                    &std::process::id().to_string()
                )
            ),
        );
    };
    night("dr-recovery", &recovery);
    let broken_lease = |f: &Fixture| {
        full(f);
        f.file("shifts/night/runtime/.shift-lease", "nonsense\n");
        f.file("shifts/night/runtime/.ended", "shiftId=s\n");
        f.file("shifts/night/runtime/.session-end", "");
        f.file("shifts/night/runtime/deadline", "soon\n");
    };
    night("dr-broken-lease", &broken_lease);
    let bad_rules = |f: &Fixture| {
        full(f);
        let rules = TEMPLATE
            .replacen(
                "\"askOwner\": { \"enabled\": false",
                "\"askOwner\": { \"enabled\": true",
                1,
            )
            .replacen("\"fileMap\": \"off\"", "\"fileMap\": \"maybe\"", 1)
            .replacen("\"watchMinutes\": 10", "\"watchMinutes\": \"often\"", 1);
        f.file("rules.json", &rules);
        f.file(
            "shifts/night/runtime/provision-transaction.json",
            "{not json\n",
        );
    };
    night("dr-bad-rules", &bad_rules);
    let no_rules = |f: &Fixture| {
        full(f);
        std::fs::remove_file(f.project.join(".nightshift/rules.json")).expect("removed");
        f.file(
            "shifts/night/inbox/snag-log.md",
            "# Snags\n\nNot a bullet\n- open one\n- done · fixed in abc\n",
        );
    };
    night("dr-no-rules", &no_rules);
    let torn = |f: &Fixture| {
        full(f);
        f.file("rules.json", "{ \"watchMinutes\": 10, }\n");
    };
    night("dr-torn-rules", &torn);
    let quiet = |f: &Fixture| {
        f.file("state-version", "5\n");
        f.file("rules.json", TEMPLATE);
        f.file(
            "shifts/night/punch-list.md",
            "## Items\n\n- [x] **1. Done.**\n",
        );
        f.file("staging/work-orders.md", "- [ ] an order\n");
        f.file("plans/p/punch-list.md", "# Punch List — p\n");
        f.file("shifts/night/STOP", "");
    };
    night("dr-quiet", &quiet);
}

#[test]
fn doctor_reads_other_layouts_as_the_shell_does() {
    plain(
        "dr-missing",
        &|f: &Fixture| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
        &[],
    );
    let legacy = |f: &Fixture| {
        f.file("punch-list.md", "## Items\n\n- [ ] **1. Old.**\n");
        f.file("parking-lot.md", "# Parking lot\n");
        f.file(".shift-armed", "");
        f.file("rules.json", TEMPLATE);
    };
    plain("dr-legacy", &legacy, &[]);
    let conflict = |f: &Fixture| {
        legacy(f);
        f.file("inbox/parking-lot.md", "# Other\n");
    };
    plain("dr-legacy-conflict", &conflict, &[]);
    plain(
        "dr-future",
        &|f: &Fixture| f.file("state-version", "9\n"),
        &[],
    );
    plain(
        "dr-malformed",
        &|f: &Fixture| f.file("state-version", "x\n"),
        &[],
    );
    let two = |f: &Fixture| {
        f.file("state-version", "5\n");
        f.file("rules.json", TEMPLATE);
        f.file("shifts/a/punch-list.md", "## Items\n\n- [ ] **1. a.**\n");
        f.file("shifts/b/punch-list.md", "## Items\n\n- [ ] **1. b.**\n");
        f.file("shifts/b/runtime/deadline", &format!("{}\n", now() + 600));
    };
    for (name, rest) in [
        ("dr-two", &[][..]),
        ("dr-two-b", &["--shift", "b"][..]),
        ("dr-two-c", &["--shift", "c"][..]),
    ] {
        plain(name, &two, rest);
    }
    let tracked = |f: &Fixture| {
        f.file("state-version", "5\n");
        f.file("shifts/night/punch-list.md", "## Items\n");
        f.file(".gitignore", "STOP\n");
        f.file("STOP", "");
        let git = |a: &[&str]| {
            let ok = std::process::Command::new("git")
                .args(a)
                .current_dir(&f.project)
                .status()
                .expect("git")
                .success();
            assert!(ok, "git {a:?}");
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["add", "-f", ".nightshift/STOP"]);
    };
    plain("dr-tracked", &tracked, &[]);
}

#[test]
fn doctor_refuses_as_the_shell_refuses() {
    let site = |f: &Fixture| f.file("punch-list.md", "## Items\n");
    plain(
        "dr-bad-link",
        &|f: &Fixture| f.file(".nightshift-link", "relative\n"),
        &[],
    );
    for (name, rest) in [
        ("dr-bogus", &["--bogus"][..]),
        ("dr-help", &["--help"][..]),
        ("dr-run-no-value", &["--shift"][..]),
    ] {
        plain(name, &site, rest);
    }
    compare_writes_as(
        "doctor",
        "dr-no-project",
        site,
        |p| vec!["--project".into(), p.join("x").display().to_string()],
        &normal,
    );
}

/// What `ns doctor` says of the project `f`, with `home` as the person's own.
fn doctor_at(f: &Fixture, home: &std::path::Path) -> String {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["doctor", "--project"])
        .arg(&f.project)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env_remove("NIGHTSHIFT_SHIFT");
    let (out, err, _) = crate::support::execute(command, None);
    format!("{out}{err}")
}

/// Doctor names, with what to write instead, a key of the tool selection that names no host whose
/// tools can be chosen and a name that is none of its host's families, whether the selection is on
/// or not, and a list that leaves out a needed tool while its selection is on.
#[test]
fn doctor_names_a_tool_selection_a_launch_cannot_follow() {
    let f = Fixture::new("dr-tool-selection");
    f.file("state-version", "5\n");
    f.file("runtime/.keep", "");
    let home = f.project.join("home");
    let with = |selection: serde_json::Value| {
        let mut rules: serde_json::Value =
            serde_json::from_str(TEMPLATE).expect("the template parses");
        rules["agents"]["toolSelection"] = selection;
        f.file("rules.json", &rules.to_string());
        doctor_at(&f, &home)
    };
    let said = with(serde_json::json!({
        "claude": { "enabled": true, "tools": ["Bash", "Read"] },
        "codex": { "enabled": false, "tools": ["websearch"] },
        "claud": { "enabled": true },
    }));
    for warned in [
        "rules.json agents.toolSelection.claude.tools leaves out Skill, PowerShell, which a worker on the claude host cannot run without",
        "rules.json agents.toolSelection.codex.tools names websearch, which is not a tool family of the codex host",
        "rules.json agents.toolSelection.claud names no host whose tools can be chosen",
    ] {
        assert!(said.contains(warned), "{warned}\n{said}");
    }
    for act in [
        "[confirm] add Skill, PowerShell to agents.toolSelection.claude.tools in ",
        "[confirm] use one of web_search, view_image, subagents, update_plan, request_user_input, apps, image_generation, goals, sleep_tool, tool_suggest in ",
        "[confirm] rename it to claude or codex, or take it out, in ",
    ] {
        assert!(
            said.lines()
                .any(|l| l.contains(act) && l.ends_with("rules.json")),
            "{act}\n{said}"
        );
    }
    let said = with(serde_json::json!({
        "codex": { "enabled": true, "tools": ["websearch"] },
        "claud": { "enabled": false },
    }));
    for warned in [
        "rules.json agents.toolSelection.codex.tools names websearch, which is not a tool family of the codex host",
        "rules.json agents.toolSelection.claud names no host whose tools can be chosen",
    ] {
        assert!(said.contains(warned), "{warned}\n{said}");
    }
    let said = with(serde_json::json!({
        "claude": { "enabled": false, "tools": ["Bash"] },
    }));
    assert!(said.contains("rules.json is a JSON object"), "{said}");
    assert!(!said.contains("agents.toolSelection"), "{said}");
}

#[test]
fn doctor_stops_the_shift_it_speaks_of_where_two_are_at_work() {
    let f = Fixture::new("dr-two-shifts");
    full(&f);
    f.file("shifts/night/STOP", "owner\n");
    f.file(
        "shifts/day/punch-list.md",
        "# Punch List — day\n\n## Items\n\n- [ ] **1. Day.** <!-- id: dd11 -->\n",
    );
    let project = f.project.display().to_string();
    let (out, err, _) =
        crate::support::native(&f, "doctor", &["--project", &project, "--shift", "night"]);
    assert!(
        out.contains(" stop-shift --shift night --project "),
        "{out}{err}"
    );
}

/// A launchd agent `name` in `agents` that runs `line` in a shell.
#[cfg(not(windows))]
fn shell_agent(agents: &std::path::Path, name: &str, line: &str) {
    crate::support::write_record(
        agents.join(format!("{name}.plist")),
        format!("<plist version=\"1.0\"><dict><key>Label</key><string>{name}</string><key>ProgramArguments</key><array><string>/bin/sh</string><string>-c</string><string>{}</string></array></dict></plist>", line.replace('&', "&amp;").replace('>', "&gt;")),
    )
    .expect("the agent is written");
}

/// Schedulers keep what they were given, so an entry made for an earlier version is named with
/// what to write in it, and one that still works is not.
#[cfg(not(windows))]
#[test]
fn doctor_names_only_the_registered_commands_that_no_longer_start() {
    let f = Fixture::new("dr-registered");
    f.file("state-version", "5\n");
    f.file("rules.json", TEMPLATE);
    f.file("runtime/.keep", "");
    let home = f.project.join("home");
    let agents = home.join("Library/LaunchAgents");
    let units = home.join(".config/systemd/user");
    for dir in [&agents, &units] {
        std::fs::create_dir_all(dir).expect("the folder is made");
    }
    let root = f.project.display().to_string();
    let agent = |name: &str, line: &str| shell_agent(&agents, name, line);
    agent(
        "old-verb",
        &format!("cd '{root}' && /opt/nightshift/runtime/ns start-run --plan night --background"),
    );
    agent("old-printed", &format!("cd '{root}' && NIGHTSHIFT_RUN='night' claude -p '/nightshift:start' >> '{root}/.nightshift/run/scheduled.log' 2>&1"));
    agent("current", &format!("cd '{root}' && NIGHTSHIFT_SHIFT='night' claude -p '/nightshift:start' >> '{root}/.nightshift/runtime/scheduled.log' 2>&1"));
    agent(
        "elsewhere",
        "cd '/somewhere/else' && ns start-run --plan night",
    );
    crate::support::write_record(
        units.join("old-flag.service"),
        format!(
            "[Service]\nWorkingDirectory={root}\nExecStart=/bin/sh -c 'ns status --run night'\n"
        ),
    )
    .expect("the unit is written");

    let said = doctor_at(&f, &home);
    let about = |name: &str| said.lines().find(|l| l.contains(name)).unwrap_or_default();
    assert!(about("old-verb").contains("`ns start-shift`"), "{said}");
    assert!(
        about("old-printed").contains("NIGHTSHIFT_SHIFT")
            && about("old-printed").contains(".nightshift/run/scheduled.log"),
        "{said}"
    );
    assert!(about("old-flag").contains("--shift"), "{said}");
    assert!(!said.contains("current.plist"), "{said}");
    assert!(!said.contains("elsewhere"), "{said}");
}

/// The same loss in each way an entry can be written, and two programs whose own words look like a
/// call.
#[cfg(not(windows))]
#[test]
fn doctor_reads_an_entry_however_it_is_written_and_leaves_other_programs_alone() {
    let f = Fixture::new("dr-registered-forms");
    f.file("state-version", "5\n");
    f.file("rules.json", TEMPLATE);
    f.file("runtime/.keep", "");
    let home = f.project.join("home");
    let agents = home.join("Library/LaunchAgents");
    let units = home.join(".config/systemd/user");
    for dir in [&agents, &units] {
        std::fs::create_dir_all(dir).expect("the folder is made");
    }
    let root = f.project.display().to_string();
    let agent = |name: &str, line: &str| shell_agent(&agents, name, line);
    let gone = f.project.join(".nightshift/run/scheduled.log");
    let linked = home.join("by-link");
    std::os::unix::fs::symlink(&f.project, &linked).expect("the link is made");
    let start = "claude -p '/nightshift:start'";
    agent(
        "relative-log",
        &format!("cd '{root}' && {start} >> .nightshift/run/scheduled.log"),
    );
    agent(
        "linked-log",
        &format!(
            "{start} >> '{}/.nightshift/run/scheduled.log'",
            linked.display()
        ),
    );
    agent(
        "copies-ns",
        &format!("cd '{root}' && cp -r /opt/ns workers"),
    );
    agent("reads-ns", &format!("cd '{root}' && git -C ns log --run"));
    crate::support::write_record(
        agents.join("own-log.plist"),
        format!("<plist version=\"1.0\"><dict><key>ProgramArguments</key><array><string>claude</string></array><key>StandardOutPath</key><string>{}</string></dict></plist>", gone.display()),
    )
    .expect("the agent is written");
    for (name, service) in [
        (
            "goes-on",
            format!("WorkingDirectory={root}\nExecStart=/bin/sh -c \\\n  'ns start-run'"),
        ),
        (
            "own-output",
            format!("ExecStart=claude\nStandardOutput=append:{}", gone.display()),
        ),
        (
            "joined-flag",
            format!("WorkingDirectory={root}\nExecStart=/opt/ns status --run=night"),
        ),
    ] {
        crate::support::write_record(
            units.join(format!("{name}.service")),
            format!("[Service]\n{service}\n"),
        )
        .expect("the unit is written");
    }

    let said = doctor_at(&f, &home);
    let about = |name: &str| said.lines().find(|l| l.contains(name)).unwrap_or_default();
    for (name, says) in [
        (
            "relative-log",
            "writes its output to .nightshift/run/scheduled.log",
        ),
        ("linked-log", "/by-link/.nightshift/run/scheduled.log"),
        ("own-output", ".nightshift/run/scheduled.log"),
        ("goes-on", "`ns start-shift`"),
        ("joined-flag", "--shift"),
    ] {
        assert!(about(name).contains(says), "{name}: {said}");
    }
    // launchd makes the folder of its own output file.
    assert!(!said.contains("own-log"), "{said}");
    assert!(!said.contains("copies-ns"), "{said}");
    assert!(!said.contains("reads-ns"), "{said}");
}

/// A filed shift's list that still holds its decisions reads well as it is, so the change is
/// offered, and nothing is said while a shift at work keeps it from being made.
#[test]
fn doctor_offers_files_to_old_decisions_only_when_they_can_be_written() {
    let f = Fixture::new("dr-old-decisions");
    f.file("state-version", "5\n");
    f.file(
        "archive/2026-01-08-night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- Keep the name? · answered by Ada: yes\n",
    );
    f.file(
        "shifts/day/punch-list.md",
        "# Punch List — Day\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    let home = f.project.join(".home");
    let offer = "give the decisions of 1 filed shift files of their own";
    let said = doctor_at(&f, &home);
    assert!(said.contains(offer), "{said}");
    f.file("shifts/day/runtime/.shift-armed", "");
    let said = doctor_at(&f, &home);
    assert!(!said.contains(offer), "{said}");
}
