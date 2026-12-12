//! A background worker starts detached: the lease is taken and the process attached, the run's
//! worker-result names the host and the choice, and the trampoline records how it ended.

use std::time::{Duration, Instant};

use nightshift_infra::site::Site;
use nightshift_infra::worker::{start_background, Spec};

use crate::support::Fixture;

#[test]
fn a_background_worker_runs_detached_and_records_its_end() {
    let f = Fixture::new("worker-start");
    f.file("state-version", "3\n");
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("rules.json", "{\"watchAgent\": \"echo worker said\"}\n");
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let out = f
        .project
        .join(".nightshift/runs/night/run/worker-output.log");
    let spec = Spec {
        ns: std::path::Path::new(env!("CARGO_BIN_EXE_ns")),
        host: "claude",
        work: &f.project,
        project_env: "CLAUDE_PROJECT_DIR",
        output: &out,
        scope: "host-default",
        prompt: "resume the list",
        model: "opus",
        effort: "high",
        extra: &[],
    };
    let pid = start_background(&site, &spec).expect("the worker starts");
    assert!(pid > 0);
    let result = f.project.join(".nightshift/runs/night/run/worker-result");
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut text = String::new();
    while Instant::now() < deadline {
        text = std::fs::read_to_string(&result).unwrap_or_default();
        if text.contains("ended=") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        text.starts_with("host=claude\nmodel=opus\neffort=high\noutput="),
        "{text}"
    );
    assert!(
        text.contains("\nexit=0\n") && text.contains("\nended="),
        "{text}"
    );
    let log = std::fs::read_to_string(&out).expect("the worker's output");
    assert!(
        log.contains("worker said --model opus --effort high resume the list"),
        "{log}"
    );
    let lease = std::fs::read_to_string(f.project.join(".nightshift/runs/night/run/.shift-lease"))
        .expect("the lease");
    let lines: Vec<&str> = lease.lines().collect();
    assert_eq!(lines.get(1), Some(&"claude"));
    assert_eq!(lines.get(2), Some(&"1"));
    assert_eq!(lines.get(4), Some(&pid.to_string().as_str()));
}
