//! An agent whose process is gone is told as gone to whoever reads the run, before anyone logs it.

use nightshift_application::crew::agents::{dropped_out, gone_unsaid, of};
#[cfg(unix)]
use nightshift_application::crew::agents::{surely_ended, worker_result};
use nightshift_application::project::site::Site;

use crate::support::{agent_at_work, Fixture};

const STARTED: &str = "2026-12-17 00:55:59 (UTC+04:00) · Builder of item bb22 started (pid 1)\n";

#[test]
fn an_agent_is_told_as_gone_once_its_process_is_and_only_until_the_log_says_so() {
    let fixture = Fixture::new("helper-gone");
    fixture.file("state-version", "5\n");
    fixture.file("shifts/night/punch-list.md", "# Punch List — night\n");
    let mut sleeper = agent_at_work(&fixture);
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let agent = of(&site, "night").into_iter().next().expect("the helper");
    let run = site.for_shift(&agent);
    for key in ["armed", "worker-output"] {
        crate::support::write_record(run.path(key).expect("its path"), "x\n").expect("written");
    }
    assert!(
        gone_unsaid(&site, "night", STARTED).is_empty(),
        "still at work"
    );
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
    // It wrote nothing after its launch, so it is gone a second later, never in the same one.
    crate::support::write_record(
        run.path("worker-result").expect("its path"),
        "host=codex\nstarted=2099-01-01 10:00:00 (UTC+00:00)\n",
    )
    .expect("written");
    let said = gone_unsaid(&site, "night", STARTED);
    assert_eq!(said.len(), 1);
    let at =
        nightshift_domain::scheduled::parse_stamp(said[0].1.split(" · ").next().expect("a time"));
    assert_eq!(at, Some(4_070_944_801));
    let (gone, line) = &said[0];
    assert_eq!((&gone.agent, gone.item.as_str()), (&agent, "bb22"));
    assert!(line.contains("Builder of item bb22 left: crashed"));
    let told = format!("{STARTED}{line}\n");
    assert!(
        gone_unsaid(&site, "night", &told).is_empty(),
        "the log says it now"
    );
    assert!(!dropped_out(STARTED, &agent) && dropped_out(&told, &agent));
    let taken = format!("{told}{}", STARTED.replace(" started ", " resumed "));
    assert!(!dropped_out(&taken, &agent), "somebody took it over");
}

#[test]
fn a_shift_and_an_agent_whose_process_is_gone_are_not_at_work() {
    let f = Fixture::new("gone-in-the-app");
    f.file("state-version", "5\n");
    let list = "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: bb22 -->\n";
    f.file("shifts/night/punch-list.md", list);
    f.file("shifts/night/runtime/.shift-armed", "");
    let mut builder = agent_at_work(&f);
    let of_builder = "shifts/night/agents/builder-bb22";
    f.file(&format!("{of_builder}/punch-list.md"), list);
    f.file(&format!("{of_builder}/runtime/.shift-armed"), "");
    f.file(
        &format!("{of_builder}/runtime/worker-result"),
        "host=claude\n",
    );
    let gone = || -> Vec<bool> {
        nightshift_application::app::shifts::all(&f.project)
            .expect("the shifts read")
            .iter()
            .map(|shift| shift.gone.is_some())
            .collect()
    };
    assert_eq!(gone(), [false, false]);
    builder.kill().expect("it stops");
    builder.wait().expect("it is reaped");
    f.file(
        "shifts/night/runtime/worker-result",
        "host=claude\nexit=137\nsignal=KILL\n",
    );
    assert_eq!(gone(), [true, true]);
}

#[test]
fn the_coordinator_is_told_once_who_takes_over() {
    let fixture = Fixture::new("helper-takes-over");
    fixture.file("state-version", "5\n");
    fixture.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **One.** <!-- id: bb22 -->\n  - Worker: antigravity model hydrogen\n  - Fallback: cursor model grok-4.7-low; codex\n",
    );
    let mut sleeper = agent_at_work(&fixture);
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let agent = of(&site, "night").into_iter().next().expect("the helper");
    let run = site.for_shift(&agent);
    let put = |site: &Site, key: &str, text: &str| {
        let path = site.path(key).expect("its path");
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        crate::support::write_record(path, text).expect("written");
    };
    put(&run, "armed", "");
    put(&run, "worker-result", "host=antigravity\n");
    put(&site, "armed", "");
    put(&site, "session", "s1\nclaude\n");
    put(&site, "shift-log", STARTED);
    let told = || nightshift_application::host::pulse::notices_for(&site, "s1", "claude");
    assert!(!told().contains("is gone"), "still at work");
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
    assert!(told().contains("ns start-agent --item bb22 --host cursor --model grok-4.7-low"));
    assert!(!told().contains("is gone"), "said once");
}

/// Puts a `claude` that runs the shell `script` at `cli`, with this plugin as its Nightshift copy.
#[cfg(unix)]
pub fn stand_in(fixture: &Fixture, cli: &std::path::Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;

    let help = matches!(
        cli.file_name().and_then(|n| n.to_str()),
        Some("agent" | "cursor-agent")
    )
    .then_some("[ \"$1\" = --help ] && { echo 'Start the Cursor Agent'; exit 0; }\n")
    .unwrap_or("");
    crate::support::write_record(cli, format!("#!/bin/sh\n{help}{script}")).expect("a CLI");
    std::fs::set_permissions(cli, std::fs::Permissions::from_mode(0o755)).expect("runnable");
    let plugins = fixture.project.join(".home/.claude/plugins");
    std::fs::create_dir_all(&plugins).expect("a folder");
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../plugins/nightshift");
    crate::support::write_record(
        plugins.join("installed_plugins.json"),
        format!("{{\"plugins\": {{\"nightshift@here\": [{{\"installPath\": \"{root}\"}}]}}}}"),
    )
    .expect("the installs");
}

#[cfg(unix)]
#[test]
fn an_agent_that_exits_at_once_is_told_as_gone_with_who_takes_its_item_over() {
    let fixture = crate::competition::shift(
        "helper-exits-at-once",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Worker: claude\n  - Fallback: cursor model grok\n",
    );
    let bin = fixture.project.join(".home/bin");
    std::fs::create_dir_all(&bin).expect("a folder");
    let cli = bin.join("claude");
    stand_in(&fixture, &cli, "echo 'Error: Not logged in' >&2\nexit 1\n");
    let path = std::env::var("PATH").unwrap_or_default();
    let (out, err, code) = crate::competition::ns_with(
        &fixture,
        &["start-agent", "--item", "aa11", "--host", "claude"],
        &[("PATH", format!("{}:{path}", bin.display()))],
    );
    assert_ne!(code, 0, "{out}{err}");
    assert!(
        out.contains("ns start-agent --item aa11 --host cursor --model grok;"),
        "{out}{err}"
    );
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let log =
        crate::support::read_record(site.path("shift-log").expect("its path")).expect("the log");
    assert_eq!(
        log.matches("Builder of item aa11 left: signed out").count(),
        1,
        "{log}"
    );
}

/// What a headless `claude` prints when the account's weekly usage is spent, word for word.
#[cfg(unix)]
const WEEKLY_LIMIT: &str = "You've hit your weekly limit · resets 9am (Asia/Dubai)";

/// A shift whose item `aa11` goes to a stand-in `claude` that waits `delay` seconds, prints the
/// weekly limit as its result, and exits 1; the agent's timeline once that worker has ended.
#[cfg(unix)]
fn spent_agent(name: &str, delays: &[u32]) -> Vec<nightshift_domain::shift_timeline::Moment> {
    let fixture = crate::competition::shift(
        name,
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Worker: claude\n",
    );
    let bin = fixture.project.join(".home/bin");
    std::fs::create_dir_all(&bin).expect("a folder");
    let cli = bin.join("claude");
    let result = serde_json::json!({ "type": "result", "subtype": "success", "is_error": true, "result": WEEKLY_LIMIT });
    let said = bin.join("result.json");
    crate::support::write_record(&said, format!("{result}\n")).expect("its result");
    stand_in(
        &fixture,
        &cli,
        // It leaves a file behind, so the agent has work and a second start resumes it.
        &format!(
            "sleep \"$(cat '{}')\"\necho left > probe.out\ncat '{}'\nexit 1\n",
            bin.join("delay").display(),
            said.display()
        ),
    );
    let path = std::env::var("PATH").unwrap_or_default();
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let log = site.path("shift-log").expect("its path");
    for (time, delay) in delays.iter().enumerate() {
        crate::support::write_record(bin.join("delay"), delay.to_string()).expect("its delay");
        let (out, err, _) = crate::competition::ns_with(
            &fixture,
            &["start-agent", "--item", "aa11", "--host", "claude"],
            &[
                ("PATH", format!("{}:{path}", bin.display())),
                ("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "2".to_owned()),
            ],
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let said = || crate::support::read_record(&log).unwrap_or_default();
        let left = || said().matches("Builder of item aa11 left").count();
        // Its process goes last, after the record of how it ended.
        let gone = || {
            of(&site, "night").iter().all(|agent| {
                worker_result(&site, agent, "exit").is_some() && surely_ended(&site, agent)
            })
        };
        while left() <= time || !gone() {
            assert!(
                std::time::Instant::now() < deadline,
                "the agent never left: {out}{err}\n{}",
                said()
            );
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    nightshift_application::app::timeline::of(&fixture.project, "night")
        .expect("the timeline reads")
        .1
}

/// An agent whose `claude` says the weekly limit is spent leaves its item out of usage, in its own
/// words, whether it exits before `ns start-agent` has stopped watching it or after.
#[cfg(unix)]
#[test]
fn an_agent_that_hits_the_weekly_limit_leaves_out_of_usage_however_soon_it_exits() {
    use nightshift_domain::leaving::Why;
    use nightshift_domain::shift_timeline::Kind;

    for (name, delays) in [
        ("spent-at-once", &[0][..]),
        ("spent-after-watch", &[4]),
        ("spent-on-resume", &[4, 0]),
    ] {
        let moments = spent_agent(name, delays);
        let ends: Vec<_> = moments
            .iter()
            .filter(|m| m.kind == Kind::AgentEnded)
            .collect();
        assert_eq!(ends.len(), delays.len(), "{name}: {moments:#?}");
        for end in ends {
            assert_eq!(end.left, Some(Why::OutOfUsage), "{name}: {moments:#?}");
            assert_eq!(end.said.as_deref(), Some(WEEKLY_LIMIT), "{name}");
        }
        assert!(
            moments.iter().any(|m| m.kind == Kind::AgentJoined),
            "{name}: its desk turn"
        );
    }
}

/// A worker can be over before the process that starts it has written so: its end is told after its
/// start, and once.
#[test]
fn an_agent_that_ends_before_its_start_is_written_is_told_as_left_after_it() {
    let fixture = Fixture::new("agent-ends-first");
    fixture.file("state-version", "5\n");
    fixture.file("shifts/night/punch-list.md", "# Punch List — night\n");
    let mut starter = crate::support::sleeper();
    let record = format!("parent=night\nitem=aa11\nstarter={}\n", starter.id());
    let at = "shifts/night/agents/builder-aa11/runtime";
    fixture.file(&format!("{at}/agent"), &record);
    fixture.file(&format!("{at}/worker-result"), "host=claude\n");
    let state = fixture.project.join(".nightshift");
    let mut done = std::process::Command::new(env!("CARGO_BIN_EXE_ns"));
    done.arg("worker-done")
        .arg(state.join(at).join("worker-result"))
        .arg("1")
        .arg(&fixture.project)
        .arg("night-builder-aa11");
    crate::support::without_worker_marks(&mut done);
    let mut done = done.spawn().expect("it starts");
    std::thread::sleep(std::time::Duration::from_millis(500));
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    nightshift_application::shift::shift_log::append(&site, "Builder of item aa11 started (pid 1)")
        .expect("the start is written");
    assert!(done.wait().expect("it ends").success());
    starter.kill().expect("the starter is stopped");
    starter.wait().expect("the starter is reaped");
    let log =
        crate::support::read_record(site.path("shift-log").expect("its path")).expect("the log");
    let said: Vec<&str> = log.lines().filter(|l| l.contains("item aa11")).collect();
    assert_eq!(said.len(), 2, "{log}");
    assert!(
        said[0].contains("started") && said[1].contains("left"),
        "{log}"
    );
}

/// An agent of the owner's own making says it the same way: by its last words, not as a crash.
#[test]
fn a_custom_agent_out_of_usage_is_told_so() {
    let f = crate::competition::shift_with(
        "custom-spent",
        "- [ ] **1. One.** <!-- id: aa11 -->\n",
        &[(
            "spent",
            "echo \"You've hit your usage limit. Resets at 11pm\"\nexit 1\n",
        )],
    );
    crate::competition::ns_with(
        &f,
        &["start-agent", "--item", "aa11", "--custom", "spent"],
        &[],
    );
    let log = f
        .project
        .join(".nightshift/shifts/night/runtime/shift-log.md");
    let said = || crate::support::read_record(&log).unwrap_or_default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !said().contains("left: ") && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        said().contains("left: out of usage · “You've hit your usage limit."),
        "{}{}",
        said(),
        crate::voting::said(&f)
    );
}
