//! A background worker starts detached: the lease is taken and the process attached, the shift's
//! worker-result names the host and the choice, and the trampoline records how it ended.

use std::time::{Duration, Instant};

use nightshift_infra::site::Site;
use nightshift_infra::worker::{start_background, Spec};

use crate::support::{Fixture, POLICY};

#[test]
fn a_background_worker_runs_detached_and_records_its_end() {
    let f = Fixture::new("worker-start");
    f.file("state-version", "4\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file(
        "rules.json",
        &format!("{{\"watchAgent\": \"{}\"}}\n", says("worker said")),
    );
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let out = f
        .project
        .join(".nightshift/shifts/night/runtime/worker-output.log");
    let spec = Spec {
        ns: std::path::Path::new(env!("CARGO_BIN_EXE_ns")),
        host: "claude",
        work: &f.project,
        project_env: "CLAUDE_PROJECT_DIR",
        output: &out,
        scope: "host-default",
        prompt: &"resume the list".to_owned().into(),
        model: "opus",
        effort: "high",
        extra: &[],
        env: &[],
        connection: "",
    };
    let pid = start_background(&site, &spec).expect("the worker starts");
    assert!(pid > 0);
    let result = f
        .project
        .join(".nightshift/shifts/night/runtime/worker-result");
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
    let log = echoed(&std::fs::read_to_string(&out).expect("the worker's output"));
    assert!(
        log.contains("worker said --model opus --effort high resume the list"),
        "{log}"
    );
    let lease = std::fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/.shift-lease"),
    )
    .expect("the lease");
    let lines: Vec<&str> = lease.lines().collect();
    assert_eq!(lines.get(1), Some(&"claude"));
    assert_eq!(lines.get(2), Some(&"1"));
    assert_eq!(lines.get(4), Some(&pid.to_string().as_str()));
}

/// What a worker launched with `model` and `effort` was handed on its command line.
fn launched_with(name: &str, model: &str, effort: &str) -> String {
    let f = Fixture::new(name);
    f.file("state-version", "4\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file(
        "rules.json",
        &format!("{{\"watchAgent\": \"{}\"}}\n", says("worker said")),
    );
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let out = f
        .project
        .join(".nightshift/shifts/night/runtime/worker-output.log");
    let spec = Spec {
        ns: std::path::Path::new(env!("CARGO_BIN_EXE_ns")),
        host: "claude",
        work: &f.project,
        project_env: "CLAUDE_PROJECT_DIR",
        output: &out,
        scope: "host-default",
        prompt: &"resume the list".to_owned().into(),
        model,
        effort,
        extra: &[],
        env: &[],
        connection: "",
    };
    start_background(&site, &spec).expect("the worker starts");
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut log = String::new();
    while Instant::now() < deadline {
        log = std::fs::read_to_string(&out).unwrap_or_default();
        if log.contains("resume the list") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    echoed(&log)
}

#[test]
fn a_part_the_destination_leaves_out_is_left_out_of_the_launch() {
    let effort_only = launched_with("worker-effort-only", "", "high");
    assert!(
        effort_only.contains("worker said --effort high resume the list"),
        "{effort_only}"
    );
    assert!(!effort_only.contains("--model"), "{effort_only}");
    let model_only = launched_with("worker-model-only", "opus", "");
    assert!(
        model_only.contains("worker said --model opus resume the list"),
        "{model_only}"
    );
    assert!(!model_only.contains("--effort"), "{model_only}");
    let neither = launched_with("worker-defaults", "", "");
    assert!(neither.contains("worker said resume the list"), "{neither}");
}

/// A stand-in agent that says `words`, as a command line: Windows has no `echo` program, only its
/// command shell's.
fn says(words: &str) -> String {
    if cfg!(windows) {
        format!("cmd /c echo {words}")
    } else {
        format!("echo {words}")
    }
}

/// The words a stand-in agent echoed: Windows' `echo` also prints the quotes around an argument
/// with spaces in it.
fn echoed(log: &str) -> String {
    log.replace('"', "")
}

/// A stand-in agent that ends with `code` at once, as a command line: Windows has no `true` or
/// `false` program, only its command shell's `exit`.
fn ends(code: u8) -> String {
    match (cfg!(windows), code) {
        (true, code) => format!("cmd /c exit {code}"),
        (false, 0) => "true".to_owned(),
        (false, _) => "false".to_owned(),
    }
}

/// Start a background worker for agent `night-h1` of parent `night`, with `agent` as the
/// worker, and wait for the trampoline to record its end.
fn agent_worker(name: &str, agent: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "4\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file(
        "shifts/night-h1/punch-list.md",
        "# Punch List — night-h1\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night-h1/runtime/agent", "parent=night\nitem=aa11\n");
    f.file("shifts/night-h1/runtime/.shift-armed", "");
    f.file("rules.json", &format!("{{\"watchAgent\": \"{agent}\"}}\n"));
    let site = Site::open(&f.project, Some("night-h1".to_owned())).expect("the site opens");
    let out = f
        .project
        .join(".nightshift/shifts/night-h1/runtime/worker-output.log");
    let spec = Spec {
        ns: std::path::Path::new(env!("CARGO_BIN_EXE_ns")),
        host: "claude",
        work: &f.project,
        project_env: "CLAUDE_PROJECT_DIR",
        output: &out,
        scope: "host-default",
        prompt: &"work the item".to_owned().into(),
        model: "",
        effort: "",
        extra: &[],
        env: &[],
        connection: "",
    };
    start_background(&site, &spec).expect("the worker starts");
    let result = f
        .project
        .join(".nightshift/shifts/night-h1/runtime/worker-result");
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline
        && !std::fs::read_to_string(&result)
            .unwrap_or_default()
            .contains("ended=")
    {
        std::thread::sleep(Duration::from_millis(100));
    }
    f
}

#[test]
fn an_agent_whose_worker_finishes_is_clocked_out_to_its_parent() {
    let f = agent_worker("worker-agent-done", &ends(0));
    let run = f.project.join(".nightshift/shifts/night-h1/runtime");
    assert!(run.join(".ended").is_file(), "the agent ended");
    assert!(!run.join(".shift-armed").exists(), "the agent is disarmed");
    let parent_log = std::fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default();
    assert!(
        parent_log.contains("night-h1 clocked out: its process finished"),
        "{parent_log}"
    );
}

#[test]
fn an_agent_whose_worker_fails_stays_open() {
    let f = agent_worker("worker-agent-failed", &ends(1));
    let run = f.project.join(".nightshift/shifts/night-h1/runtime");
    let result = std::fs::read_to_string(run.join("worker-result")).unwrap_or_default();
    assert!(result.contains("\nexit=1\n"), "{result}");
    assert!(
        !run.join(".ended").exists(),
        "a failed worker leaves its agent open"
    );
    assert!(
        run.join(".shift-armed").exists(),
        "a failed worker leaves its agent armed"
    );
}

/// Whether a shift on Cursor with `items` is over once its own worker has ended. Item 1's receipt
/// holds what the worker wrote.
fn over_after_its_worker(name: &str, items: &str) -> bool {
    let f = Fixture::new(name);
    f.file("state-version", "4\n");
    f.file(
        "shifts/night/punch-list.md",
        &format!("# Punch List — night\n\n## Items\n\n{items}"),
    );
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        "# 1. One.\n\nShipped the one item.\n",
    );
    f.file(
        "rules.json",
        &format!("{{\"watchAgent\": \"{}\"}}\n", ends(0)),
    );
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let at = |key: &str| site.path(key).expect("the layout keeps it");
    let out = at("worker-output");
    std::fs::create_dir_all(out.parent().expect("a folder")).expect("the shift's folder");
    std::fs::write(at("armed"), "").expect("the shift is armed");
    std::fs::write(at("shift-policy"), POLICY).expect("the shift's policy");
    let spec = Spec {
        ns: std::path::Path::new(env!("CARGO_BIN_EXE_ns")),
        host: "cursor",
        work: &f.project,
        project_env: "CURSOR_PROJECT_DIR",
        output: &out,
        scope: "host-default",
        prompt: &"resume the list".to_owned().into(),
        model: "",
        effort: "",
        extra: &[],
        env: &[],
        connection: "",
    };
    start_background(&site, &spec).expect("the worker starts");
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let result = std::fs::read_to_string(at("worker-result")).unwrap_or_default();
        if result.contains("\nended=") {
            let over = at("ended").is_file() && !at("armed").exists();
            let log = std::fs::read_to_string(at("shift-log")).unwrap_or_default();
            assert!(!over || !log.contains("failed"), "{log}");
            return over;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the worker's end was not recorded");
}

#[test]
fn a_finished_shift_on_cursor_ends_with_its_worker() {
    let done = "- [x] **1. One.** <!-- id: aa11 -->\n";
    assert!(over_after_its_worker("worker-finished", done));
    let open = format!("{done}- [ ] **2. Two.** <!-- id: bb22 -->\n");
    assert!(!over_after_its_worker("worker-left-work", &open));
}
