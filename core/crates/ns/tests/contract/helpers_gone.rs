//! A helper whose process is gone is told as gone to whoever reads the run, before anyone logs it.

use nightshift_infra::helpers::{gone_unsaid, of};
use nightshift_infra::site::Site;

use crate::support::{helper_at_work, Fixture};

const STARTED: &str =
    "2026-12-17 00:55:59 (UTC+04:00) · helper helper-bb22 started on item bb22 (pid 1)\n";

#[test]
fn a_helper_is_told_as_gone_once_its_process_is_and_only_until_the_log_says_so() {
    let fixture = Fixture::new("helper-gone");
    fixture.file("state-version", "3\n");
    fixture.file("runs/night/punch-list.md", "# Punch List — night\n");
    let mut sleeper = helper_at_work(&fixture);
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let helper = of(&site, "night").into_iter().next().expect("the helper");
    let run = site.for_run(&helper);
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
    let said = gone_unsaid(&site, "night", &started);
    assert_eq!(said.len(), 1);
    assert!(said[0].contains(&format!("helper {helper} left item bb22")));
    let told = format!("{started}{}\n", said[0]);
    assert!(
        gone_unsaid(&site, "night", &told).is_empty(),
        "the log says it now"
    );
}

#[test]
fn the_coordinator_is_told_once_who_takes_over() {
    let fixture = Fixture::new("helper-takes-over");
    fixture.file("state-version", "3\n");
    fixture.file(
        "runs/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **One.** <!-- id: bb22 -->\n  - Worker: antigravity model hydrogen\n  - Fallback: cursor model grok-4.7-low; codex\n",
    );
    let mut sleeper = helper_at_work(&fixture);
    let site = Site::open(&fixture.project, Some("night".to_owned())).expect("the site opens");
    let helper = of(&site, "night").into_iter().next().expect("the helper");
    let run = site.for_run(&helper);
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
