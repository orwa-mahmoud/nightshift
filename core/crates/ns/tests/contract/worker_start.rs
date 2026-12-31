//! A background worker starts detached: the lease is taken and the process attached, the shift's
//! worker-result names the host and the choice, and the trampoline records how it ended. Each
//! worker that starts its own host's CLI is handed the tools the rules choose for that host, with
//! any tool it cannot run without that the list leaves out added, which the shift log says once.

use std::time::{Duration, Instant};

use nightshift_application::crew::worker::{start_background, Spec};
use nightshift_application::project::site::Site;

use crate::support::{Fixture, POLICY};

#[test]
fn a_background_worker_runs_detached_and_records_its_end() {
    let f = Fixture::new("worker-start");
    f.file("state-version", "5\n");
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
        text = crate::support::read_record(&result).unwrap_or_default();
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
    let log = echoed(&crate::support::read_record(&out).expect("the worker's output"));
    assert!(
        log.contains("worker said --model opus --effort high resume the list"),
        "{log}"
    );
    let lease = crate::support::read_record(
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
    let rules = format!("{{\"watchAgent\": \"{}\"}}\n", says("worker said"));
    launched(name, &rules, "claude", model, effort, &[])
}

/// What a worker on `host` was handed on its command line, launched under `rules` with `model`,
/// `effort`, and `extra` after `--`.
fn launched(
    name: &str,
    rules: &str,
    host: &str,
    model: &str,
    effort: &str,
    extra: &[String],
) -> String {
    let f = night(name);
    f.file("rules.json", rules);
    handed(&f, host, model, effort, extra)
}

/// The shift `night`, its one item done, with no rules file yet.
fn night(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    f
}

/// What a worker of `f`'s shift `night` on `host` was handed on its command line, launched with
/// `model`, `effort`, and `extra` after `--`.
fn handed(f: &Fixture, host: &str, model: &str, effort: &str, extra: &[String]) -> String {
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let out = f
        .project
        .join(".nightshift/shifts/night/runtime/worker-output.log");
    let project_env = format!("{}_PROJECT_DIR", host.to_uppercase());
    let spec = Spec {
        ns: std::path::Path::new(env!("CARGO_BIN_EXE_ns")),
        host,
        work: &f.project,
        project_env: &project_env,
        output: &out,
        scope: "host-default",
        prompt: &"resume the list".to_owned().into(),
        model,
        effort,
        extra,
        env: &[],
        connection: "",
    };
    start_background(&site, &spec).expect("the worker starts");
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut log = String::new();
    while Instant::now() < deadline {
        log = crate::support::read_record(&out).unwrap_or_default();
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

/// A tool selection that is on for both hosts that can select: a claude list that holds every tool
/// its worker cannot run without, and a codex list that keeps web search, whose switch-off word is
/// the one with quotes in it, which Windows' `echo` prints otherwise than it was given.
const SELECTION_ON: &str = r#"{"claude": {"enabled": true, "tools": ["Bash", "PowerShell", "Skill"]}, "codex": {"enabled": true, "tools": ["web_search"]}}"#;

/// A stand-in program named `name`, on no `PATH`, that says what it was handed; its path, for a
/// watch agent's first word. Named as a host's descriptor names its CLI, it is that host's CLI. On
/// Windows it is `<name>.cmd`, which PowerShell runs for the path without its extension.
fn stand_in_program(f: &Fixture, name: &str) -> std::path::PathBuf {
    let bin = f.project.join(".home/bin");
    std::fs::create_dir_all(&bin).expect("a folder");
    let program = bin.join(name);
    #[cfg(unix)]
    crate::agents_gone::stand_in(f, &program, "echo \"$@\"\n");
    #[cfg(windows)]
    {
        let help = matches!(name, "agent" | "cursor-agent")
            .then_some(
                "if \"%~1\"==\"--help\" (\r\necho Start the Cursor Agent\r\nexit /b 0\r\n)\r\n",
            )
            .unwrap_or("");
        crate::support::write_record(
            bin.join(format!("{name}.cmd")),
            format!("@echo off\r\n{help}echo %*\r\n"),
        )
        .expect("a CLI");
    }
    program
}

/// Rules whose `watchAgent` is the stand-in program `name` saying `words`, then what it was
/// handed, under `selection`.
fn watched_saying(f: &Fixture, name: &str, words: &str, selection: &str) -> String {
    format!(
        "{{\"watchAgent\": \"{} {words}\", \"agents\": {{\"toolSelection\": {selection}}}}}\n",
        crate::support::json_path(&stand_in_program(f, name))
    )
}

/// Rules whose `watchAgent` is a stand-in for `host`'s CLI that says what it was handed, under
/// `selection`.
fn watched(f: &Fixture, host: &str, selection: &str) -> String {
    watched_saying(f, host, "worker said", selection)
}

/// What a worker on `host` was handed on its command line, under `selection` with a stand-in for
/// the host's CLI as the owner's watch agent, launched with `extra` after `--`.
fn launched_under(name: &str, host: &str, selection: &str, extra: &[String]) -> String {
    let f = night(name);
    f.file("rules.json", &watched(&f, host, selection));
    handed(&f, host, "", "", extra)
}

#[test]
fn the_owners_watch_agent_is_started_with_the_tools_its_host_is_given() {
    let claude = launched_under("tools-watch-claude", "claude", SELECTION_ON, &[]);
    assert!(
        claude.contains("worker said --tools=Bash,PowerShell,Skill resume the list"),
        "{claude}"
    );
    let codex = launched_under("tools-watch-codex", "codex", SELECTION_ON, &[]);
    let off = "--disable view_image --no-subagents --disable multi_agent_v2 --disable multi_agent -c tools.update_plan.enabled=false -c tools.experimental_request_user_input.enabled=false --disable apps --disable image_generation --disable goals --disable sleep_tool --disable tool_suggest";
    assert!(
        codex.contains(&format!("worker said {off} resume the list")),
        "{codex}"
    );
    let owner = ["--tools=Read".to_owned()];
    let theirs = launched_under("tools-watch-owner", "claude", SELECTION_ON, &owner);
    assert!(
        theirs.contains("worker said --tools=Read resume the list"),
        "{theirs}"
    );
    let selection_off = SELECTION_ON.replace("true", "false");
    let plain = launched_under("tools-watch-off", "claude", &selection_off, &[]);
    assert!(plain.contains("worker said resume the list"), "{plain}");
}

/// The owner's watch agent, the CLI of a host other than its shift's, is handed none of either
/// host's tool flags at a fresh launch: its command line is the owner's to make.
#[test]
fn an_owners_watch_agent_that_starts_another_hosts_cli_is_handed_no_tools_at_a_fresh_launch() {
    let f = night("tools-watch-other-cli-claude");
    f.file("rules.json", &watched(&f, "codex", SELECTION_ON));
    let claude = handed(&f, "claude", "", "", &[]);
    assert!(claude.contains("worker said resume the list"), "{claude}");
    let f = night("tools-watch-other-cli-codex");
    f.file("rules.json", &watched(&f, "claude", SELECTION_ON));
    let codex = handed(&f, "codex", "", "", &[]);
    assert!(codex.contains("worker said resume the list"), "{codex}");
}

/// The owner's watch agent, a script of the owner's that is no host's CLI, is handed no tool flags
/// at a fresh launch.
#[test]
fn an_owners_wrapper_script_is_handed_no_tools_at_a_fresh_launch() {
    let f = night("tools-watch-wrapper");
    f.file(
        "rules.json",
        &watched_saying(&f, "run-claude", "worker said", SELECTION_ON),
    );
    let wrapped = handed(&f, "claude", "", "", &[]);
    assert!(wrapped.contains("worker said resume the list"), "{wrapped}");
}

#[test]
fn the_tools_go_before_the_owners_own_arguments() {
    let owner = ["--add-dir".to_owned(), "tools".to_owned()];
    let claude = launched_under("tools-before-owner", "claude", SELECTION_ON, &owner);
    assert!(
        claude
            .contains("worker said --tools=Bash,PowerShell,Skill --add-dir tools resume the list"),
        "{claude}"
    );
}

/// The rules of a shift's own file under `selection`, which name no watch agent.
fn own_rules(selection: &str) -> String {
    format!("{{\"agents\": {{\"toolSelection\": {selection}}}}}\n")
}

#[test]
fn the_shifts_own_selection_turns_off_the_teams() {
    let f = night("tools-shift-off");
    f.file("rules.json", &watched(&f, "claude", SELECTION_ON));
    let shift_off = own_rules(r#"{"claude": {"enabled": false}}"#);
    f.file("shifts/night/rules.json", &shift_off);
    let plain = handed(&f, "claude", "", "", &[]);
    assert!(plain.contains("worker said resume the list"), "{plain}");
}

#[test]
fn the_shifts_own_selection_turns_on_one_the_team_leaves_off() {
    let f = night("tools-shift-on");
    let team_off = watched(&f, "claude", &SELECTION_ON.replace("true", "false"));
    f.file("rules.json", &team_off);
    let shift_on = own_rules(
        r#"{"claude": {"enabled": true, "tools": ["Bash", "PowerShell", "Read", "Skill"]}}"#,
    );
    f.file("shifts/night/rules.json", &shift_on);
    let chosen = handed(&f, "claude", "", "", &[]);
    assert!(
        chosen.contains("worker said --tools=Bash,PowerShell,Read,Skill resume the list"),
        "{chosen}"
    );
}

#[test]
fn a_linked_team_rules_file_gives_the_worker_its_tools() {
    let f = night("tools-linked-rules");
    let shared = f.project.join("shared-rules.json");
    crate::support::write_record(&shared, watched(&f, "claude", SELECTION_ON))
        .expect("the shared rules");
    crate::support::symlink(&shared, &f.project.join(".nightshift/rules.json"));
    let claude = handed(&f, "claude", "", "", &[]);
    assert!(
        claude.contains("worker said --tools=Bash,PowerShell,Skill resume the list"),
        "{claude}"
    );
}

/// The shift-log line that says `Skill` was added to the list of a worker on Claude Code.
pub(crate) const SKILL_ADDED: &str = "tools added for a worker on the claude host: Skill, which it cannot run without; rules.json still leaves it out";

/// What the shift log of `f`'s shift `night` says.
fn shift_log(f: &Fixture) -> String {
    crate::support::read_record(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default()
}

#[test]
fn a_claude_list_that_leaves_out_a_tool_its_worker_needs_gets_it_and_the_log_says_so_once() {
    let f = night("tools-added");
    let leaves_out_skill =
        r#"{"claude": {"enabled": true, "tools": ["Bash", "PowerShell", "Read"]}}"#;
    f.file("rules.json", &watched(&f, "claude", leaves_out_skill));
    for _ in 0..2 {
        let claude = handed(&f, "claude", "", "", &[]);
        assert!(
            claude.contains("worker said --tools=Bash,PowerShell,Read,Skill resume the list"),
            "{claude}"
        );
    }
    let log = shift_log(&f);
    assert_eq!(log.matches(SKILL_ADDED).count(), 1, "{log}");
}

#[test]
fn an_empty_claude_list_that_is_on_gets_every_tool_its_worker_needs() {
    let f = night("tools-added-to-none");
    f.file(
        "rules.json",
        &watched(
            &f,
            "claude",
            r#"{"claude": {"enabled": true, "tools": []}}"#,
        ),
    );
    let claude = handed(&f, "claude", "", "", &[]);
    assert!(
        claude.contains("worker said --tools=Skill,Bash,PowerShell resume the list"),
        "{claude}"
    );
    let all = "tools added for a worker on the claude host: Skill, Bash, PowerShell, which it cannot run without; rules.json still leaves them out";
    let log = shift_log(&f);
    assert_eq!(log.matches(all).count(), 1, "{log}");
}

#[test]
fn a_codex_list_that_names_no_family_gets_nothing_added() {
    let f = night("tools-added-codex");
    f.file(
        "rules.json",
        &watched(&f, "codex", r#"{"codex": {"enabled": true, "tools": []}}"#),
    );
    let codex = handed(&f, "codex", "", "", &[]);
    assert!(codex.contains("--disable view_image"), "{codex}");
    let log = shift_log(&f);
    assert!(!log.contains("tools added"), "{log}");
}

#[test]
fn an_owners_own_tools_option_gets_nothing_added() {
    let f = night("tools-added-owners-own");
    let leaves_out_skill =
        r#"{"claude": {"enabled": true, "tools": ["Bash", "PowerShell", "Read"]}}"#;
    f.file("rules.json", &watched(&f, "claude", leaves_out_skill));
    let owner = ["--tools=Read".to_owned()];
    let theirs = handed(&f, "claude", "", "", &owner);
    assert!(
        theirs.contains("worker said --tools=Read resume the list"),
        "{theirs}"
    );
    let log = shift_log(&f);
    assert!(!log.contains("tools added"), "{log}");
}

#[test]
fn a_tools_option_in_the_owners_watch_agent_gets_no_list_and_nothing_added() {
    let f = night("tools-in-watch-agent");
    let leaves_out_skill =
        r#"{"claude": {"enabled": true, "tools": ["Bash", "PowerShell", "Read"]}}"#;
    f.file(
        "rules.json",
        &watched_saying(&f, "claude", "worker said --tools Read", leaves_out_skill),
    );
    let theirs = handed(&f, "claude", "", "", &[]);
    assert!(
        theirs.contains("worker said --tools Read resume the list"),
        "{theirs}"
    );
    let log = shift_log(&f);
    assert!(!log.contains("tools added"), "{log}");
}

#[test]
fn a_family_the_owners_watch_agent_turns_on_stays_on() {
    let f = night("tools-watch-agent-apps");
    f.file(
        "rules.json",
        &watched_saying(&f, "codex", "worker said --enable apps", SELECTION_ON),
    );
    let codex = handed(&f, "codex", "", "", &[]);
    let off = "--disable view_image --no-subagents --disable multi_agent_v2 --disable multi_agent -c tools.update_plan.enabled=false -c tools.experimental_request_user_input.enabled=false --disable image_generation --disable goals --disable sleep_tool --disable tool_suggest";
    assert!(
        codex.contains(&format!("worker said --enable apps {off} resume the list")),
        "{codex}"
    );
}

/// The owner's words are the watch agent's after its program, then the passthrough arguments, read
/// together and in that order: a `--tools` in the watch agent wins beside a passthrough, and a `--`
/// in the passthrough, which ends the reading, comes after it.
#[test]
fn a_tools_option_in_the_owners_watch_agent_wins_beside_the_passthrough_and_before_its_dashes() {
    for (name, passed) in [
        ("tools-agent-then-passthrough", "--add-dir x"),
        ("tools-agent-then-passthrough-dashes", "--add-dir x -- y"),
    ] {
        let f = night(name);
        f.file(
            "rules.json",
            &watched_saying(&f, "claude", "--tools Read -p", SELECTION_ON),
        );
        let extra: Vec<String> = passed.split_whitespace().map(str::to_owned).collect();
        let theirs = handed(&f, "claude", "", "", &extra);
        assert!(
            theirs.contains(&format!("--tools Read -p {passed} resume the list")),
            "{passed}: {theirs}"
        );
    }
}

/// The owner's own watch agent, a Codex command that resumes a thread, is handed the words of
/// `codex exec resume` at a fresh launch too, as at every revival: the command it runs says it
/// resumes, an option before `resume` or before `exec` too, and Codex refuses a fresh launch's
/// `--no-subagents` there.
#[test]
fn an_owners_codex_command_that_resumes_is_handed_the_resume_switches_at_a_fresh_launch() {
    let off = "--disable view_image --disable multi_agent_v2 --disable multi_agent -c agents.enabled=false -c tools.update_plan.enabled=false -c tools.experimental_request_user_input.enabled=false --disable apps --disable image_generation --disable goals --disable sleep_tool --disable tool_suggest";
    for (name, words) in [
        ("tools-watch-agent-resumes", "exec resume --last"),
        (
            "tools-watch-agent-resumes-config-first",
            "-c model=o3 exec resume --last",
        ),
        (
            "tools-watch-agent-resumes-option-between",
            "exec --skip-git-repo-check resume --last",
        ),
    ] {
        let f = night(name);
        f.file(
            "rules.json",
            &watched_saying(&f, "codex", words, SELECTION_ON),
        );
        let codex = handed(&f, "codex", "", "", &[]);
        assert!(
            codex.contains(&format!("{words} {off} resume the list")),
            "{words}: {codex}"
        );
        assert!(!codex.contains("--no-subagents"), "{words}: {codex}");
    }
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
    f.file("state-version", "5\n");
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
        && !crate::support::read_record(&result)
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
    let parent_log = crate::support::read_record(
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
    let result = crate::support::read_record(run.join("worker-result")).unwrap_or_default();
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
    f.file("state-version", "5\n");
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
    crate::support::write_record(at("armed"), "").expect("the shift is armed");
    crate::support::write_record(at("shift-policy"), POLICY).expect("the shift's policy");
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
        let result = crate::support::read_record(at("worker-result")).unwrap_or_default();
        if result.contains("\nended=") {
            let over = at("ended").is_file() && !at("armed").exists();
            let log = crate::support::read_record(at("shift-log")).unwrap_or_default();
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

/// The words that turn all ten of Codex's tool families off on `codex exec`, in its descriptor's
/// order: what a Codex worker is handed under an empty list.
#[cfg(unix)]
pub(crate) const EVERY_CODEX_FAMILY_OFF: [&str; 23] = [
    "-c",
    "web_search=\"disabled\"",
    "--disable",
    "view_image",
    "--no-subagents",
    "--disable",
    "multi_agent_v2",
    "--disable",
    "multi_agent",
    "-c",
    "tools.update_plan.enabled=false",
    "-c",
    "tools.experimental_request_user_input.enabled=false",
    "--disable",
    "apps",
    "--disable",
    "image_generation",
    "--disable",
    "goals",
    "--disable",
    "sleep_tool",
    "--disable",
    "tool_suggest",
];

/// The template's claude list, as the one argument a Claude Code worker is handed.
#[cfg(unix)]
pub(crate) const CLAUDE_TOOLS: &str =
    "--tools=Bash,Read,Edit,Write,Skill,ToolSearch,PowerShell,Monitor";

/// Item aa11's Builder works on Codex and item bb22's Reviewer on Cursor.
#[cfg(unix)]
const MIXED_ITEMS: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n  - Builder: codex\n- [ ] **2. Two.** <!-- id: bb22 -->\n  - Review: cursor\n";

/// A stand-in host CLI: it answers a version probe, opens a chat when Cursor's start asks for one,
/// and as a worker records its command line, one word to a line, under its own name and its
/// shift's, then stays at work a moment, as one that starts does.
#[cfg(unix)]
const RECORDS_ITS_LINE: &str = r#"[ "$1" = --version ] && exit 0
[ "$1" = create-chat ] && { echo chat-1; exit 0; }
printf '%s\n' "$@" > "$HOME/args.$(basename "$0").$NIGHTSHIFT_SHIFT"
cat > /dev/null
sleep 3
"#;

/// The shift `night` with `MIXED_ITEMS`, the plan `later` whose coordinator works on Claude Code,
/// a stand-in for each of the three hosts' CLIs and Codex's own Nightshift copy. With `on`, the
/// rules turn on the template's tool selection for both hosts that can select.
#[cfg(unix)]
fn mixed_hosts(name: &str, on: bool) -> Fixture {
    let f = crate::competition::shift(name, MIXED_ITEMS);
    let home = f.project.join(".home");
    std::fs::create_dir_all(home.join("bin")).expect("a folder");
    for cli in ["claude", "codex", "agent"] {
        crate::agents_gone::stand_in(&f, &home.join("bin").join(cli), RECORDS_ITS_LINE);
    }
    let copy = home.join(crate::app_start::CODEX_COPY);
    crate::support::copy_tree(&crate::support::plugin_root(), &copy, &|_| false);
    std::fs::create_dir_all(copy.join("bin")).expect("the core's folder");
    crate::support::symlink(env!("CARGO_BIN_EXE_ns").as_ref(), &copy.join("bin/ns"));
    crate::support::write_record(
        home.join(".codex/config.toml"),
        "[plugins.\"nightshift@nightshift\"]\nenabled = true\n",
    )
    .expect("Codex's record");
    if on {
        turn_tool_selection_on(&f);
    }
    f.file(
        "plans/later/punch-list.md",
        "# Punch List — Later\n\n## Shift\n\n- Main: claude\n\n## Items\n\n- [ ] **1. Three.** <!-- id: cc33 -->\n",
    );
    f
}

/// Turns on, in the rules of `f`, the template's tool selection for both hosts that can select.
#[cfg(unix)]
pub(crate) fn turn_tool_selection_on(f: &Fixture) {
    let rules = f.project.join(".nightshift/rules.json");
    let text = crate::support::read_record(&rules).expect("the rules");
    let off = "\"enabled\": false,\n";
    assert_eq!(
        text.matches(off).count(),
        2,
        "the template's two selections"
    );
    crate::support::write_record(&rules, text.replace(off, "\"enabled\": true,\n"))
        .expect("turned on");
    // The shift `night` has started, so it is told for itself.
    for host in ["claude", "codex"] {
        let enabled = ["agents", "toolSelection", host, "enabled"];
        crate::support::shift_rule(f, "night", &enabled, true.into());
    }
}

/// `ns` on the shift `night`, with the stand-ins first on the `PATH`.
#[cfg(unix)]
fn run(f: &Fixture, args: &[&str]) -> (String, i32) {
    let home = f.project.join(".home");
    let path = std::env::var("PATH").unwrap_or_default();
    let env = [
        ("PATH", format!("{}:{path}", home.join("bin").display())),
        ("NS_BIN", env!("CARGO_BIN_EXE_ns").to_owned()),
        ("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "1".to_owned()),
        ("CODEX_HOME", home.join(".codex").display().to_string()),
    ];
    let (out, err, code) = crate::competition::ns_with(f, args, &env);
    (format!("{out}{err}"), code)
}

/// The command line the stand-in `cli` was handed as the worker of `shift`, word by word.
#[cfg(unix)]
fn recorded(f: &Fixture, cli: &str, shift: &str) -> Vec<String> {
    let file = f.project.join(format!(".home/args.{cli}.{shift}"));
    let deadline = Instant::now() + Duration::from_secs(20);
    while !file.is_file() {
        assert!(Instant::now() < deadline, "{cli} never worked {shift}");
        std::thread::sleep(Duration::from_millis(100));
    }
    crate::support::read_record(&file)
        .expect("its command line")
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Starts item aa11's Builder, item bb22's Reviewer and the coordinator of plan `later` in the
/// background, and gives back the command line each was handed: Codex's, Cursor's and Claude
/// Code's.
#[cfg(unix)]
fn started_on_each_host(f: &Fixture) -> [Vec<String>; 3] {
    for args in [
        &["start-agent", "--item", "aa11"][..],
        &["start-agent", "--item", "bb22", "--review"],
        &[
            "start-shift",
            "--plan",
            "later",
            "--host",
            "claude",
            "--background",
        ],
    ] {
        let (said, code) = run(f, args);
        assert_eq!(code, 0, "{args:?}: {said}");
    }
    let lines = [
        recorded(f, "codex", "night-builder-aa11"),
        recorded(f, "agent", "night-review-bb22"),
        recorded(f, "claude", "later"),
    ];
    let (said, code) = run(f, &["stop-shift", "--shift", "later", "--reason", "done"]);
    assert_ne!(code, 2, "{said}");
    lines
}

/// The words of `line` a tool selection puts there: a list flag, or the words that turn a Codex
/// family off but the two options they follow.
#[cfg(unix)]
pub(crate) fn selection_words(line: &[String]) -> Vec<&String> {
    let switch = |w: &&String| {
        w.starts_with("--tools")
            || (EVERY_CODEX_FAMILY_OFF.contains(&w.as_str())
                && !["-c", "--disable"].contains(&w.as_str()))
    };
    line.iter().filter(switch).collect()
}

/// That no word of a Codex worker's whole command line names its shell.
#[cfg(unix)]
pub(crate) fn keeps_its_shell(codex: &[String]) {
    assert!(!codex.iter().any(|w| w.contains("shell_tool")), "{codex:?}");
}

#[cfg(unix)]
#[test]
fn each_worker_is_started_with_the_tools_its_own_host_is_given() {
    let f = mixed_hosts("tools-each-host", true);
    let [codex, cursor, claude] = started_on_each_host(&f);
    assert!(
        codex.windows(23).any(|w| w == EVERY_CODEX_FAMILY_OFF),
        "{codex:?}"
    );
    keeps_its_shell(&codex);
    assert_eq!(selection_words(&cursor), [] as [&String; 0], "{cursor:?}");
    assert_eq!(selection_words(&claude), [CLAUDE_TOOLS], "{claude:?}");
}

#[cfg(unix)]
#[test]
fn with_tool_selection_off_no_worker_is_given_a_tool_flag() {
    let f = mixed_hosts("tools-each-host-off", false);
    let [codex, cursor, claude] = started_on_each_host(&f);
    keeps_its_shell(&codex);
    for line in [&codex, &cursor, &claude] {
        assert_eq!(selection_words(line), [] as [&String; 0], "{line:?}");
    }
}

/// The file the layout keeps under `key` for `f`'s shift `shift`.
#[cfg(unix)]
fn kept(f: &Fixture, shift: &str, key: &str) -> std::path::PathBuf {
    let site = Site::open(&f.project, Some(shift.to_owned())).expect("the site opens");
    site.path(key).expect("the layout keeps it")
}

/// Waits until the worker of `shift` has ended and its end is recorded.
#[cfg(unix)]
fn worker_ended(f: &Fixture, shift: &str) {
    let result = kept(f, shift, "worker-result");
    let deadline = Instant::now() + Duration::from_secs(20);
    while !crate::support::read_record(&result)
        .unwrap_or_default()
        .contains("\nended=")
    {
        assert!(
            Instant::now() < deadline,
            "the worker of {shift} never ended"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// As [`RECORDS_ITS_LINE`], and as a worker it leaves a new file in its folder: work of its own.
#[cfg(unix)]
const LEAVES_WORK: &str = r#"[ "$1" = --version ] && exit 0
printf '%s\n' "$@" > "$HOME/args.$(basename "$0").$NIGHTSHIFT_SHIFT"
cat > /dev/null
printf 'built\n' > built.txt
sleep 3
"#;

#[cfg(unix)]
#[test]
fn an_agent_resumed_after_the_team_rules_go_missing_keeps_the_tools_of_its_shift() {
    let f = mixed_hosts("tools-rules-missing", true);
    let codex_cli = f.project.join(".home/bin/codex");
    crate::agents_gone::stand_in(&f, &codex_cli, LEAVES_WORK);
    let agent = "night-builder-aa11";
    let (said, code) = run(&f, &["start-agent", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    let first = recorded(&f, "codex", agent);
    assert!(
        first.windows(23).any(|w| w == EVERY_CODEX_FAMILY_OFF),
        "{first:?}"
    );
    worker_ended(&f, agent);
    std::fs::remove_file(f.project.join(format!(".home/args.codex.{agent}")))
        .expect("the first command line");
    std::fs::remove_file(f.project.join(".nightshift/rules.json")).expect("the team's rules");
    let (said, code) = run(&f, &["start-agent", "--item", "aa11"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("resumed the Builder of item aa11"), "{said}");
    let again = recorded(&f, "codex", agent);
    assert!(
        again.windows(23).any(|w| w == EVERY_CODEX_FAMILY_OFF),
        "{again:?}"
    );
    let log = crate::support::read_record(kept(&f, agent, "shift-log")).expect("the shift log");
    assert!(!log.contains("could not be read"), "{log}");
}

/// With another program called `agent` first on PATH and Cursor installed elsewhere, a Reviewer
/// on Cursor starts and the real CLI is the one that works.
#[cfg(unix)]
#[test]
fn a_cursor_worker_starts_when_another_program_called_agent_is_first_on_path() {
    let f = mixed_hosts("cursor-real-cli", false);
    let home = f.project.join(".home");
    let first = home.join("first");
    let later = home.join("later");
    std::fs::create_dir_all(&first).expect("a folder");
    std::fs::create_dir_all(&later).expect("a folder");
    crate::support::write_record(
        first.join("agent"),
        "#!/bin/sh\n[ \"$1\" = --help ] && { echo 'Start the other agent'; exit 0; }\necho impostor >> \"$HOME/impostor-ran\"\nexit 1\n",
    )
    .expect("the impostor");
    std::fs::set_permissions(
        first.join("agent"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .expect("runnable");
    crate::agents_gone::stand_in(&f, &later.join("cursor-agent"), RECORDS_ITS_LINE);
    let env = [
        (
            "PATH",
            format!(
                "{}:{}",
                first.display(),
                crate::support::system_path(&later)
            ),
        ),
        ("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "1".to_owned()),
        ("NS_BIN", env!("CARGO_BIN_EXE_ns").to_owned()),
    ];
    let (out, err, code) =
        crate::competition::ns_with(&f, &["start-agent", "--item", "bb22", "--review"], &env);
    let said = format!("{out}{err}");
    assert_eq!(code, 0, "{said}");
    let line = recorded(&f, "cursor-agent", "night-review-bb22");
    assert!(!line.is_empty(), "{line:?}");
    assert!(
        !home.join("impostor-ran").is_file(),
        "the impostor was started"
    );
}

/// With no real Cursor, starting a worker on Cursor names the program found instead and what to do.
#[cfg(unix)]
#[test]
fn with_no_real_cursor_start_agent_names_the_program_found_instead() {
    let f = mixed_hosts("cursor-no-real", false);
    let home = f.project.join(".home");
    let first = home.join("first");
    std::fs::create_dir_all(&first).expect("a folder");
    crate::support::write_record(
        first.join("agent"),
        "#!/bin/sh\necho 'Start the other agent'\nexit 0\n",
    )
    .expect("the impostor");
    std::fs::set_permissions(
        first.join("agent"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .expect("runnable");
    // The mixed-hosts stand-in is Cursor; take it off PATH so only the impostor is found.
    std::fs::remove_file(home.join("bin/agent")).expect("the stand-in");
    let path = crate::support::system_path(&first);
    let (out, err, code) = crate::competition::ns_with(
        &f,
        &["start-agent", "--item", "bb22", "--review"],
        &[("PATH", path)],
    );
    let said = format!("{out}{err}");
    assert_ne!(code, 0, "{said}");
    assert!(said.contains("is not Cursor"), "{said}");
    assert!(said.contains("ns hosts cursor --program"), "{said}");
}
