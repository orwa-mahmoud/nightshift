//! A helper whose process is gone is told as gone to whoever reads the run, before anyone logs it.

use nightshift_infra::helpers::{dropped_out, gone_unsaid, of};
use nightshift_infra::site::Site;

use crate::support::{helper_at_work, Fixture};

const STARTED: &str =
    "2026-12-17 00:55:59 (UTC+04:00) · helper helper-bb22 started on item bb22 (pid 1)\n";

#[test]
fn a_helper_is_told_as_gone_once_its_process_is_and_only_until_the_log_says_so() {
    let fixture = Fixture::new("helper-gone");
    fixture.file("state-version", "4\n");
    fixture.file("shifts/night/punch-list.md", "# Punch List — night\n");
    let mut sleeper = helper_at_work(&fixture);
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let helper = of(&site, "night").into_iter().next().expect("the helper");
    let run = site.for_shift(&helper);
    for key in ["armed", "worker-output"] {
        std::fs::write(run.path(key).expect("its path"), "x\n").expect("written");
    }
    let started = STARTED.replace("helper helper-bb22", &format!("helper {helper}"));
    assert!(
        gone_unsaid(&site, "night", &started).is_empty(),
        "still at work"
    );
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
    // It wrote nothing after its launch, so it is gone a second later, never in the same one.
    std::fs::write(
        run.path("worker-result").expect("its path"),
        "host=codex\nstarted=2099-01-01 10:00:00 (UTC+00:00)\n",
    )
    .expect("written");
    let said = gone_unsaid(&site, "night", &started);
    assert_eq!(said.len(), 1);
    let at =
        nightshift_domain::scheduled::parse_stamp(said[0].1.split(" · ").next().expect("a time"));
    assert_eq!(at, Some(4_070_944_801));
    let (gone, line) = &said[0];
    assert_eq!((&gone.helper, gone.item.as_str()), (&helper, "bb22"));
    assert!(line.contains(&format!("helper {helper} left item bb22")));
    let told = format!("{started}{line}\n");
    assert!(
        gone_unsaid(&site, "night", &told).is_empty(),
        "the log says it now"
    );
    assert!(!dropped_out(&started, &helper) && dropped_out(&told, &helper));
    let taken = format!("{told}{}", started.replace(" started ", " resumed "));
    assert!(!dropped_out(&taken, &helper), "somebody took it over");
}

#[test]
fn the_coordinator_is_told_once_who_takes_over() {
    let fixture = Fixture::new("helper-takes-over");
    fixture.file("state-version", "4\n");
    fixture.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **One.** <!-- id: bb22 -->\n  - Worker: antigravity model hydrogen\n  - Fallback: cursor model grok-4.7-low; codex\n",
    );
    let mut sleeper = helper_at_work(&fixture);
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let helper = of(&site, "night").into_iter().next().expect("the helper");
    let run = site.for_shift(&helper);
    let put = |site: &Site, key: &str, text: &str| {
        let path = site.path(key).expect("its path");
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(path, text).expect("written");
    };
    put(&run, "armed", "");
    put(&run, "worker-result", "host=antigravity\n");
    put(&site, "armed", "");
    put(&site, "session", "s1\nclaude\n");
    put(
        &site,
        "shift-log",
        &STARTED.replace("helper helper-bb22", &format!("helper {helper}")),
    );
    let told = || nightshift_infra::pulse::notices_for(&site, "s1", "claude");
    assert!(!told().contains("is gone"), "still at work");
    sleeper.kill().expect("the sleeper is stopped");
    sleeper.wait().expect("the sleeper is reaped");
    assert!(told().contains("ns start-helper --item bb22 --host cursor --model grok-4.7-low"));
    assert!(!told().contains("is gone"), "said once");
}

#[cfg(unix)]
#[test]
fn an_agent_that_exits_at_once_is_told_as_gone_with_who_takes_its_item_over() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = crate::attempts::shift(
        "helper-exits-at-once",
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Worker: claude\n  - Fallback: cursor model grok\n",
    );
    let bin = fixture.project.join(".home/bin");
    std::fs::create_dir_all(&bin).expect("a folder");
    let cli = bin.join("claude");
    std::fs::write(&cli, "#!/bin/sh\necho 'Error: Not logged in' >&2\nexit 1\n").expect("a CLI");
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).expect("runnable");
    let plugins = fixture.project.join(".home/.claude/plugins");
    std::fs::create_dir_all(&plugins).expect("a folder");
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../plugins/nightshift");
    std::fs::write(
        plugins.join("installed_plugins.json"),
        format!("{{\"plugins\": {{\"nightshift@here\": [{{\"installPath\": \"{root}\"}}]}}}}"),
    )
    .expect("the installs");
    let path = std::env::var("PATH").unwrap_or_default();
    let (out, err, code) = crate::attempts::ns_with(
        &fixture,
        &["start-helper", "--item", "aa11", "--host", "claude"],
        &[("PATH", format!("{}:{path}", bin.display()))],
    );
    assert_ne!(code, 0, "{out}{err}");
    assert!(
        out.contains("ns start-helper --item aa11 --host cursor --model grok;"),
        "{out}{err}"
    );
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let log = std::fs::read_to_string(site.path("shift-log").expect("its path")).expect("the log");
    assert_eq!(
        log.matches("left item aa11: signed out").count(),
        1,
        "{log}"
    );
}

/// What a headless `claude` prints when the account's weekly usage is spent, word for word.
#[cfg(unix)]
const WEEKLY_LIMIT: &str = "You've hit your weekly limit · resets 9am (Asia/Dubai)";

/// A shift whose item `aa11` goes to a stand-in `claude` that waits `delay` seconds, prints the
/// weekly limit as its result, and exits 1; the helper's timeline once that worker has ended.
#[cfg(unix)]
fn spent_helper(name: &str, delays: &[u32]) -> Vec<nightshift_domain::run_timeline::Moment> {
    use std::os::unix::fs::PermissionsExt;

    let fixture = crate::attempts::shift(
        name,
        "- [ ] **1. One.** <!-- id: aa11 -->\n  - Worker: claude\n",
    );
    let bin = fixture.project.join(".home/bin");
    std::fs::create_dir_all(&bin).expect("a folder");
    let cli = bin.join("claude");
    let result = serde_json::json!({ "type": "result", "subtype": "success", "is_error": true, "result": WEEKLY_LIMIT });
    let said = bin.join("result.json");
    std::fs::write(&said, format!("{result}\n")).expect("its result");
    std::fs::write(
        &cli,
        // It leaves a file behind, so the helper has work and a second start resumes it.
        format!(
            "#!/bin/sh\nsleep \"$(cat '{}')\"\necho left > probe.out\ncat '{}'\nexit 1\n",
            bin.join("delay").display(),
            said.display()
        ),
    )
    .expect("a CLI");
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).expect("runnable");
    let plugins = fixture.project.join(".home/.claude/plugins");
    std::fs::create_dir_all(&plugins).expect("a folder");
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../plugins/nightshift");
    std::fs::write(
        plugins.join("installed_plugins.json"),
        format!("{{\"plugins\": {{\"nightshift@here\": [{{\"installPath\": \"{root}\"}}]}}}}"),
    )
    .expect("the installs");
    let path = std::env::var("PATH").unwrap_or_default();
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let log = site.path("shift-log").expect("its path");
    for (time, delay) in delays.iter().enumerate() {
        std::fs::write(bin.join("delay"), delay.to_string()).expect("its delay");
        let (out, err, _) = crate::attempts::ns_with(
            &fixture,
            &["start-helper", "--item", "aa11", "--host", "claude"],
            &[
                ("PATH", format!("{}:{path}", bin.display())),
                ("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "2".to_owned()),
            ],
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::fs::read_to_string(&log)
            .unwrap_or_default()
            .matches("left item aa11")
            .count()
            <= time
        {
            assert!(
                std::time::Instant::now() < deadline,
                "the helper never left: {out}{err}\n{}",
                std::fs::read_to_string(&log).unwrap_or_default()
            );
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        // The worker's own record of its end lands just after the line.
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    nightshift_application::app::timeline::of(&fixture.project, "night")
        .expect("the timeline reads")
        .1
}

/// A helper whose `claude` says the weekly limit is spent leaves its item out of usage, in its own
/// words, whether it exits before `ns start-helper` has stopped watching it or after.
#[cfg(unix)]
#[test]
fn a_helper_that_hits_the_weekly_limit_leaves_out_of_usage_however_soon_it_exits() {
    use nightshift_domain::leaving::Why;
    use nightshift_domain::run_timeline::Kind;

    for (name, delays) in [
        ("spent-at-once", &[0][..]),
        ("spent-after-watch", &[4]),
        ("spent-on-resume", &[4, 0]),
    ] {
        let moments = spent_helper(name, delays);
        let ends: Vec<_> = moments
            .iter()
            .filter(|m| m.kind == Kind::HelperEnded)
            .collect();
        assert_eq!(ends.len(), delays.len(), "{name}: {moments:#?}");
        for end in ends {
            assert_eq!(end.left, Some(Why::OutOfUsage), "{name}: {moments:#?}");
            assert_eq!(end.said.as_deref(), Some(WEEKLY_LIMIT), "{name}");
        }
        assert!(
            moments.iter().any(|m| m.kind == Kind::HelperJoined),
            "{name}: its desk turn"
        );
    }
}
