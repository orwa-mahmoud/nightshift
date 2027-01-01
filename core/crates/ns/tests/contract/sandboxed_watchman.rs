//! A watchman and the sandbox an agent runs its commands in: one started inside is replaced by one
//! outside at the conversation's next hook, a command inside, which the sandbox lets see no process
//! outside, takes none for gone, and a conversation brought back finds the folder its sandbox opened.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use nightshift_application::system::process::{pid_alive, Alive};

use crate::start_watchman::RULES;
use crate::support::{
    end_all_in, execute, native_hook, native_watchman, plugin_root, Fixture, HookCall, WatchCall,
};

const SESSION: &str = "0e6b6f0e-1111-4222-8333-444455556666";

/// A program `name` in the folder `dir` that runs the shell lines `body`.
fn program(dir: &Path, name: &str, body: &str) {
    fs::create_dir_all(dir).expect("the folder is made");
    let file = dir.join(name);
    crate::support::write_record(&file, format!("#!/bin/sh\n{body}"))
        .expect("the program is written");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("it is made runnable");
}

/// What Codex's sandbox refuses a command that looks for a process outside it: a signal, even the
/// empty one that only asks whether it is there.
#[cfg(target_os = "macos")]
const SANDBOX: &str =
    "(version 1) (allow default) (deny signal) (allow signal (target same-sandbox))";

/// `ns` as a command in Codex's sandbox runs it. Only macOS has that sandbox: elsewhere the command
/// says that it runs in one, and sees every process.
fn ns_inside() -> Command {
    #[cfg(target_os = "macos")]
    {
        let mut ns = Command::new("/usr/bin/sandbox-exec");
        ns.args(["-p", SANDBOX, env!("CARGO_BIN_EXE_ns")]);
        ns
    }
    #[cfg(not(target_os = "macos"))]
    Command::new(env!("CARGO_BIN_EXE_ns"))
}

/// A project whose armed shift `night` a Codex conversation owns.
struct Night {
    f: Fixture,
}

impl Night {
    fn new(name: &str) -> Self {
        let f = Fixture::new(name);
        f.file("state-version", "5\n");
        f.file("rules.json", RULES);
        f.file("runtime/work-mode", "artifact\n");
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [ ] **1. Fix it.** <!-- id: aa11 -->\n",
        );
        f.file("shifts/night/runtime/.shift-armed", "");
        f.file(
            "shifts/night/runtime/.shift-session",
            &format!("{SESSION}\n\n\n\ncodex\n"),
        );
        Self { f }
    }

    /// What `ns` answers in the project and its status, run by a command in Codex's sandbox when
    /// `inside`.
    fn ns(&self, inside: bool, args: &[&str]) -> (String, i32) {
        let mut ns = if inside {
            ns_inside()
        } else {
            Command::new(env!("CARGO_BIN_EXE_ns"))
        };
        ns.args(args)
            .arg("--project")
            .arg(&self.f.project)
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
            .env("HOME", self.f.project.join(".home"))
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("CODEX_SANDBOX_NETWORK_DISABLED")
            .env("CODEX_SANDBOX", if inside { "seatbelt" } else { "" });
        let (out, err, code) = execute(ns, None);
        (format!("{out}{err}"), code)
    }

    /// Start the watchman; its pid.
    fn watched(&self, inside: bool) -> String {
        let (said, code) = self.ns(inside, &["start-watchman", "--host", "codex"]);
        assert_eq!(code, 0, "{said}");
        self.watchman()
            .unwrap_or_else(|| panic!("none is recorded: {said}"))
    }

    /// The pid of the recorded watchman.
    fn watchman(&self) -> Option<String> {
        let file = ".nightshift/shifts/night/runtime/.watchman";
        let text = crate::support::read_record(self.f.project.join(file)).ok()?;
        text.lines().next().map(str::to_owned)
    }

    /// What the conversation `session` is told after a tool call, by the hook Codex runs outside
    /// its sandbox.
    fn hook(&self, session: &str) -> String {
        let payload = format!(
            r#"{{"session_id":"{session}","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{{"command":"true"}},"cwd":"<project>"}}"#
        );
        let call = HookCall {
            host: "codex",
            hook: "pulse",
            payload: &payload,
            env: &|_| {
                ["CODEX_SANDBOX", "CODEX_SANDBOX_NETWORK_DISABLED"]
                    .map(|name| (name.to_owned(), String::new()))
                    .to_vec()
            },
        };
        let (told, err, code) = native_hook(&self.f, &call);
        assert_eq!(code, 0, "{err}");
        told
    }
}

impl Drop for Night {
    fn drop(&mut self) {
        end_all_in(&self.f.project);
    }
}

#[test]
fn the_next_hook_replaces_a_watchman_the_sandbox_holds_with_one_outside() {
    let n = Night::new("sandbox-moved");
    let inside = n.watched(true);
    n.hook("another-conversation");
    assert_eq!(n.watchman().as_ref(), Some(&inside));

    let told = n.hook(SESSION);
    assert!(told.contains("outside the sandbox"), "{told}");
    let outside = n.watchman().expect("one watches");
    assert_ne!(outside, inside);
    assert_eq!(pid_alive(&outside), Alive::Yes);
    assert_ne!(pid_alive(&inside), Alive::Yes, "the first one ended");

    assert!(!n.hook(SESSION).contains("sandbox"), "it is said once");
    assert_eq!(n.watchman(), Some(outside));
}

#[cfg(target_os = "macos")]
#[test]
fn a_command_in_the_sandbox_takes_no_watchman_outside_for_gone() {
    let n = Night::new("sandbox-blind");
    let pid = n.watched(false);
    assert_eq!(n.watched(true), pid, "no second one is started");

    let (status, _) = n.ns(true, &["status"]);
    assert!(!status.contains("nothing is watching it"), "{status}");
    assert!(!status.contains(&format!("stale (pid {pid})")), "{status}");
    let (doctor, _) = n.ns(true, &["doctor", "--json"]);
    assert!(doctor.contains("\"watchmanUnseen\""), "{doctor}");
    assert!(!doctor.contains("\"noWatchmanArmed\""), "{doctor}");
}

#[test]
fn a_stop_from_inside_the_sandbox_is_obeyed_and_start_goes_on() {
    let n = Night::new("sandbox-stop");
    let pid = n.watched(false);
    let start = ["start-preflight", "--host", "codex"];
    let (refused, code) = n.ns(true, &start);
    assert_eq!(code, 1, "{refused}");
    assert!(refused.contains("refuse watchman"), "{refused}");

    let (stopped, code) = n.ns(true, &["stop-shift"]);
    assert_eq!(code, 0, "{stopped}");
    let end = Instant::now() + Duration::from_secs(40);
    while n.watchman().is_some() || pid_alive(&pid) == Alive::Yes {
        assert!(Instant::now() < end, "the watchman sleeps on");
        std::thread::sleep(Duration::from_millis(200));
    }
    let (goes_on, _) = n.ns(true, &start);
    assert!(!goes_on.contains("refuse watchman"), "{goes_on}");
}

#[cfg(target_os = "macos")]
#[test]
fn a_shift_is_not_filed_from_inside_the_sandbox_while_its_agent_may_still_work() {
    let n = Night::new("sandbox-filing");
    let list = n.f.project.join(".nightshift/shifts/night/contract.md");
    let done = crate::support::read_record(&list).expect("the list is read");
    crate::support::write_record(&list, done.replace("- [ ]", "- [x]")).expect("its item is done");
    n.f.file("shifts/night/STOP", "stopped by owner\n");
    fs::remove_file(list.with_file_name("runtime/.shift-armed")).expect("it is off shift");
    let mut worker = crate::support::sleeper();
    let lease = format!("s1\ncodex\n1\nn1\n{}\n\n", worker.id());
    n.f.file("shifts/night/runtime/.shift-lease", &lease);

    let filing = ["archive-receipts", "--shift", "night"];
    let (said, code) = n.ns(true, &filing);
    worker.kill().expect("the worker ends");
    worker.wait().expect("the worker ended");
    assert_ne!(code, 0, "{said}");
    assert!(said.contains("cannot be checked"), "{said}");
    assert!(list.is_file(), "it stays where it is: {said}");

    let (said, code) = n.ns(false, &filing);
    assert_eq!(code, 0, "{said}");
    assert!(!list.exists(), "{said}");
}

#[test]
fn clean_leaves_what_the_watchman_at_work_writes() {
    let n = Night::new("sandbox-clean");
    n.watched(false);
    n.f.file("shifts/night/runtime/.watchman-tick", "1\n");
    for inside in [false, true] {
        let (said, code) = n.ns(inside, &["clean", "--preview"]);
        assert_eq!(code, 0, "{said}");
        let tick = said.lines().find(|l| l.contains(".watchman-tick"));
        assert!(tick.is_some_and(|l| l.starts_with("skipped")), "{said}");
    }
}

/// The folder a conversation of the shift goes on in when it was started in `started`, relative to
/// the project, and the shift works in the project's `app`.
fn goes_on_in(name: &str, started: &str) -> PathBuf {
    let n = Night::new(name);
    let project = &n.f.project;
    fs::create_dir_all(project.join("app")).expect("the work target is made");
    n.f.file("runtime/work-target", "app\n");
    let rollout = project.join("rollout.jsonl");
    let cwd = project.join(started);
    let first = serde_json::json!({"type": "session_meta", "payload": {"cwd": cwd}});
    crate::support::write_record(&rollout, format!("{first}\n")).expect("the rollout is written");
    n.f.file(
        "shifts/night/runtime/.shift-session",
        &format!("{SESSION}\n{}\n\n\ncodex\n", rollout.display()),
    );
    // Its last tool call was long ago.
    n.f.file(
        "shifts/night/runtime/.shift-pulse",
        &format!("1000000000 {SESSION}\n"),
    );
    let cli = project.join(".cli");
    program(
        &cli,
        "codex",
        "[ \"$2\" = resume ] && pwd -P > \"$HOME/went-on\"\n",
    );
    // The whole path of the test: the watchman looks for live sessions with what is on it.
    let path = format!(
        "{}:{}",
        cli.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let env = [
        ("PATH".to_owned(), path),
        ("NIGHTSHIFT_WATCH_RETRY".to_owned(), "0".to_owned()),
    ];
    let args = ["--shift", "night", "--max-wakes", "1"];
    let call = WatchCall {
        host: "codex",
        args: &args,
        env: &env,
    };
    let (_, err, _) = native_watchman(&n.f, &call);
    let went_on = crate::support::read_record(project.join(".home/went-on"))
        .unwrap_or_else(|e| panic!("the conversation is not resumed: {e}: {err}"));
    Path::new(went_on.trim())
        .strip_prefix(project)
        .expect("it goes on in the project")
        .to_path_buf()
}

#[test]
fn a_conversation_brought_back_goes_on_in_the_folder_it_was_started_in() {
    assert_eq!(goes_on_in("resumed-project", ""), Path::new(""));
    assert_eq!(goes_on_in("resumed-gone", "gone"), Path::new("app"));
}
