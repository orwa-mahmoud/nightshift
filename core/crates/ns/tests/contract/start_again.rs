//! Start on a shift that was started before: one agent works it however many Starts come, it goes on
//! from its own commits, a passed deadline does not keep it, and a finished one stays finished.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_infra::clock::epoch_now;
use nightshift_infra::deadline;
use nightshift_infra::lease::{claim_initial, Claimant};
use nightshift_infra::process::{end_group, pid_alive, Alive, Signal};
use nightshift_infra::shift_records::coordinator_seat;
use nightshift_infra::site::Site;

use crate::support::{execute, plugin_root, without_worker_marks, Fixture};

const RULES: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
const SESSION: &str = "0e6b6f0e-1111-4222-8333-444455556666";
const HOUR: i64 = 3_600;
const PLAN: &str = "# Punch List — Night Work\n\n## Shift contract\n\nWork it.\n\n## Run\n\n- Length: 2 hours\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n";
/// An agent's CLI that names its process and stays at work.
const AGENT: &str = "#!/bin/sh\necho $$ >> \"$HOME/workers\"\nexec sleep 60\n";

/// A project in Git with the plan `night-work`, and a stand-in agent.
struct Project(Fixture);

impl Project {
    fn new(name: &str) -> Self {
        let f = Fixture::new(name);
        f.file("state-version", "4\n");
        let home = f.project.join(".home");
        let agent = home.join("cli/agent");
        std::fs::create_dir_all(home.join("cli")).expect("the CLI's folder");
        crate::support::fake_program(&home.join("cli"), "agent", &[]);
        std::fs::write(&agent, AGENT).expect("the CLI");
        let mut rules: serde_json::Value = serde_json::from_str(RULES).expect("the template");
        rules["watchAgent"] = agent.display().to_string().into();
        rules["watchMinutes"] = 0.into();
        rules["recovery"]["launchScope"] = "host-default".into();
        f.file("rules.json", &rules.to_string());
        f.file("plans/night-work/punch-list.md", PLAN);
        std::fs::write(f.project.join(".gitignore"), ".nightshift/\n.home/\n").expect("an ignore");
        let p = Self(f);
        p.git(&p.0.project, &["init", "-q", "-b", "main"]);
        p.git(&p.0.project, &["add", ".gitignore"]);
        p.git(&p.0.project, &["commit", "-q", "-m", "start"]);
        p
    }

    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(dir)
            .env("HOME", self.0.project.join(".home"))
            .output()
            .expect("git runs");
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .current_dir(&self.0.project)
            .env("HOME", self.0.project.join(".home"))
            .env("XDG_CONFIG_HOME", self.0.project.join(".home/.config"))
            .env("CLAUDE_PROJECT_DIR", &self.0.project)
            .env("NIGHTSHIFT_HOST", "claude")
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
            .env("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "1")
            .env_remove("CODEX_PROJECT_DIR")
            .env_remove("NIGHTSHIFT_SHIFT");
        without_worker_marks(&mut command);
        command
    }

    fn ns(&self, args: &[&str], say: Option<&[u8]>) -> (String, i32) {
        let mut command = self.command(args);
        if args[0] != "start-shift" {
            command.env("NIGHTSHIFT_SHIFT", "night-work");
        }
        let before = self.workers().0;
        let (out, err, code) = execute(command, say);
        if out.contains("ok worker started") {
            // On a busy computer the agent takes a moment to come up and name its process.
            let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while self.workers().0 == before {
                assert!(std::time::Instant::now() < end, "the agent came up: {out}");
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        (format!("{out}{err}"), code)
    }

    fn start(&self, more: &[&str]) -> (String, i32) {
        let mut args = vec!["start-shift", "--shift", "night-work", "--host", "claude"];
        args.extend(more);
        self.ns(&args, None)
    }

    /// The plan becomes a shift; nobody works it yet.
    fn placed(&self) {
        let (said, code) = self.ns(
            &["start-shift", "--plan", "night-work", "--host", "claude"],
            None,
        );
        assert_eq!(code, 0, "{said}");
    }

    /// A conversation with no process on record arms the shift and makes a tool call.
    fn converse(&self) {
        self.0.file("shifts/night-work/runtime/.shift-armed", "");
        self.0.file(
            "shifts/night-work/runtime/.shift-session",
            &format!("{SESSION}\n\n\n\nclaude\n"),
        );
        self.hook("pulse");
    }

    /// The same for the open conversation `open`, whose process is on record and whose transcript
    /// ends in `last`.
    fn converse_in(&self, open: &Open, last: &str) {
        let pid = open.0.id().to_string();
        let start = nightshift_infra::process::start_time(&pid);
        let transcript = self.transcript();
        std::fs::write(&transcript, format!("{last}\n")).expect("a transcript");
        self.0.file("shifts/night-work/runtime/.shift-armed", "");
        self.0.file(
            "shifts/night-work/runtime/.shift-session",
            &format!(
                "{SESSION}\n{}\n{pid}\n{start}\nclaude\n",
                transcript.display()
            ),
        );
        let who = Claimant {
            session: SESSION,
            host: "claude",
            pid: &pid,
            start: &start,
            ..Claimant::default()
        };
        claim_initial(&self.site(), &who).expect("the shift is its own");
        self.hook("pulse");
    }

    fn transcript(&self) -> PathBuf {
        self.0.project.join(".home/t.jsonl")
    }

    /// The command `said` gives that opens with `starts`, run word for word.
    fn as_printed(&self, said: &str, starts: &str) -> (String, i32) {
        let from = said
            .find(starts)
            .unwrap_or_else(|| panic!("no {starts} in {said}"));
        let words = said[from..].lines().next().unwrap_or_default().split(' ');
        // The verb, then each option with its value.
        let mut words = words.skip(1).peekable();
        let mut args = vec![words.next().expect("a verb")];
        while let Some(option) = words.next_if(|w| w.starts_with("--")) {
            args.push(option);
            args.push(words.next().expect("its value").trim_matches('"'));
        }
        self.ns(&args, None)
    }

    fn payload(&self) -> String {
        serde_json::json!({
            "session_id": SESSION, "transcript_path": self.transcript(),
            "hook_event_name": "PostToolUse", "tool_name": "Bash",
            "tool_input": { "command": "true" },
        })
        .to_string()
    }

    fn hook(&self, name: &str) -> String {
        let say = self.payload();
        let (out, code) = self.ns(&["hook", "claude", name], Some(say.as_bytes()));
        assert_eq!(code, 0, "{out}");
        out
    }

    /// The worker that holds the shift ends its turn: its host runs the stop hook in its name.
    fn worker_ends_its_turn(&self) {
        let lease = nightshift_infra::lease::load(&self.site()).expect("a worker holds it");
        let mut hook = self.command(&["hook", "claude", "clock-out-gate"]);
        hook.env("NIGHTSHIFT_SHIFT", "night-work")
            .env("NIGHTSHIFT_REVIVAL", "1")
            .env("NIGHTSHIFT_LEASE_GENERATION", lease.generation.to_string())
            .env("NIGHTSHIFT_LEASE_NONCE", &lease.nonce);
        let (out, err, code) = execute(hook, Some(self.payload().as_bytes()));
        assert_eq!(code, 0, "{out}{err}");
        assert!(
            nightshift_infra::lease::load(&self.site()).is_none(),
            "the shift is let go: {out}{err}"
        );
    }

    fn stop(&self) {
        let (out, code) = self.ns(&["stop-shift", "--project", &self.named()], None);
        assert_eq!(code, 0, "{out}");
    }

    fn named(&self) -> String {
        self.0.project.display().to_string()
    }

    fn site(&self) -> Site {
        Site::open(&self.0.project, Some("night-work".to_owned())).expect("the site opens")
    }

    fn id(&self) -> String {
        nightshift_infra::work_target::policy_shift_id(&self.site()).unwrap_or_default()
    }

    fn worktree(&self) -> PathBuf {
        nightshift_infra::work_target::shift_worktree_current(&self.site()).expect("its worktree")
    }

    /// Every process the stand-in agent ran as, and those still alive.
    fn workers(&self) -> (usize, Vec<String>) {
        let all = std::fs::read_to_string(self.0.project.join(".home/workers")).unwrap_or_default();
        let alive = all
            .lines()
            .filter(|pid| pid_alive(pid) == Alive::Yes)
            .map(str::to_owned)
            .collect();
        (all.lines().count(), alive)
    }

    fn end_workers(&self) {
        for pid in self.workers().1 {
            let parent = nightshift_infra::process::parent(&pid).unwrap_or_default();
            for pid in [parent, pid].iter().filter_map(|p| p.parse::<u32>().ok()) {
                if pid > 1 {
                    let _ = end_group(pid, Signal::Kill);
                }
            }
        }
        for _ in 0..50 {
            if self.workers().1.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(self.workers().1.is_empty(), "the stand-in agents end");
    }

    /// `n` Starts in the background at the same instant, each by `by`.
    fn at_once(&self, n: usize, by: [&str; 2]) -> Vec<(String, i32)> {
        std::thread::scope(|s| {
            let all: Vec<_> = (0..n)
                .map(|_| {
                    s.spawn(|| {
                        let args = [
                            "start-shift",
                            by[0],
                            by[1],
                            "--host",
                            "claude",
                            "--background",
                        ];
                        self.ns(&args, None)
                    })
                })
                .collect();
            all.into_iter()
                .map(|h| h.join().expect("a Start ends"))
                .collect()
        })
    }
}

/// The process of a conversation that stays open, ended when dropped.
struct Open(std::process::Child);

impl Open {
    fn new() -> Self {
        Self(Command::new("sleep").arg("600").spawn().expect("it runs"))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.kill().expect("it stops");
        self.0.wait().expect("it is reaped");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        for pid in self.workers().1 {
            if let Ok(pid) = pid.parse() {
                let _ = end_group(pid, Signal::Kill);
                let _ = nightshift_infra::process::signal(pid, Signal::Kill);
            }
        }
    }
}

/// One of the Starts `said` started the only worker, and every other names its process.
fn one_works_it(p: &Project, before: usize, said: &[(String, i32)]) {
    let (launched, alive) = p.workers();
    assert_eq!(launched, before + 1, "{said:#?}");
    assert_eq!(alive.len(), 1, "{said:#?}");
    let started: Vec<&str> = said
        .iter()
        .filter_map(|(text, _)| {
            text.lines()
                .find_map(|l| l.strip_prefix("ok worker started for night-work (pid "))
        })
        .collect();
    assert_eq!(started.len(), 1, "{said:#?}");
    let others = said
        .iter()
        .filter(|(text, code)| {
            *code == 0
                && text.contains(&format!(
                    "ok worker already running for night-work (pid {}",
                    started[0]
                ))
        })
        .count();
    assert_eq!(others, said.len() - 1, "{said:#?}");
}

#[cfg(unix)]
#[test]
fn starts_at_the_same_instant_leave_one_agent_and_say_who_it_is() {
    let p = Project::new("again-race");
    let said = p.at_once(4, ["--plan", "night-work"]);
    one_works_it(&p, 0, &said);

    p.stop();
    // It was told to stop and has not left: nobody joins it.
    let (said, code) = p.start(&["--background"]);
    assert!(
        code == 1 && said.contains("still works night-work"),
        "{said}"
    );
    p.end_workers();
    let said = p.at_once(4, ["--shift", "night-work"]);
    one_works_it(&p, 1, &said);
    p.end_workers();
}

#[cfg(unix)]
#[test]
fn a_worker_that_ended_its_turn_is_gone_before_another_starts() {
    let p = Project::new("again-leaving");
    let (said, code) = p.ns(
        &[
            "start-shift",
            "--plan",
            "night-work",
            "--host",
            "claude",
            "--background",
        ],
        None,
    );
    assert_eq!(code, 0, "{said}");
    p.stop();
    p.worker_ends_its_turn();
    assert_eq!(p.workers().1.len(), 1, "its process goes on for a moment");
    std::thread::scope(|s| {
        let next = s.spawn(|| p.start(&["--background"]));
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert_eq!(p.workers().0, 1, "nobody starts beside it");
        p.end_workers();
        let (said, code) = next.join().expect("the Start ends");
        assert_eq!(code, 0, "{said}");
    });
    let (launched, alive) = p.workers();
    assert_eq!((launched, alive.len()), (2, 1));
    p.end_workers();
}

#[cfg(unix)]
#[test]
fn a_shift_worked_in_a_conversation_is_neither_joined_nor_taken() {
    let p = Project::new("again-conversation");
    p.placed();
    p.converse();
    for more in [&["--background"][..], &[]] {
        let (said, code) = p.start(more);
        assert!(
            code == 1 && said.contains("a conversation on claude works night-work"),
            "{said}"
        );
    }
    let (said, code) = p.ns(&["start-preflight", "--host", "claude"], None);
    assert!(code == 1 && said.contains("refuse session "), "{said}");
    assert_eq!(p.workers().0, 0);
    assert!(
        p.hook("clock-out-gate").contains("block"),
        "the conversation still has it"
    );

    // Once it was told to stop and its turn ended, the shift can go on elsewhere.
    p.stop();
    p.hook("clock-out-gate");
    let (said, code) = p.start(&["--background"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(p.workers().1.len(), 1);
    // The conversation that had it cannot act on it beside the worker.
    p.hook("clock-out-gate");
    assert_eq!(p.workers().1.len(), 1);
    p.end_workers();
}

/// A host whose process no hook records, as Codex is, ends in the middle of a tool call: nothing
/// ever says that the call ended.
#[cfg(unix)]
#[test]
fn a_conversation_that_died_in_a_tool_call_leaves_its_shift() {
    let p = Project::new("again-crashed");
    p.placed();
    p.0.file("shifts/night-work/runtime/.shift-armed", "");
    p.0.file(
        "shifts/night-work/runtime/.shift-session",
        &format!("{SESSION}\n\n\n\ncodex\n"),
    );
    p.0.file(
        "shifts/night-work/runtime/.shift-pulse",
        &format!("{} {SESSION}\n", epoch_now()),
    );
    let home = p.0.project.join(".home/host");
    std::fs::create_dir_all(&home).expect("a folder");
    std::os::unix::fs::symlink("/bin/sh", home.join("codex")).expect("linked");
    std::fs::write(home.join("payload"), p.payload()).expect("the payload");
    let mut host = Command::new(home.join("codex"));
    host.args([
        "-c",
        "\"$NS\" hook codex hardhat < payload; echo done; read wait",
    ]);
    for (name, value) in p.command(&[]).get_envs() {
        match value {
            Some(value) => host.env(name, value),
            None => host.env_remove(name),
        };
    }
    let mut host = host
        .env("NS", env!("CARGO_BIN_EXE_ns"))
        .env("NIGHTSHIFT_SHIFT", "night-work")
        .env("CODEX_PROJECT_DIR", &p.0.project)
        .current_dir(&home)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("the host opens");
    let mut said = String::new();
    let out = host.stdout.take().expect("its output");
    std::io::BufRead::read_line(&mut std::io::BufReader::new(out), &mut said).expect("it says so");

    let (refused, code) = p.start(&["--background"]);
    assert!(
        code == 1 && refused.contains("a conversation on codex works night-work"),
        "{said}{refused}"
    );
    host.kill().expect("the host dies");
    host.wait().expect("it ended");
    let (started, code) = p.start(&["--background"]);
    assert_eq!(code, 0, "{started}");
    assert_eq!(p.workers().1.len(), 1);
    p.end_workers();
}

const INTERRUPTED: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#;
const CALLS: &str = r#"{"type":"assistant","message":{"stop_reason":"tool_use","content":[{"type":"tool_use","name":"Bash"}]}}"#;

#[cfg(unix)]
#[test]
fn an_open_conversation_keeps_its_shift_while_its_turn_goes_on() {
    let p = Project::new("again-in-turn");
    p.placed();
    let open = Open::new();
    p.converse_in(&open, CALLS);
    // It works: nobody joins it, and the answer names it and no worker.
    let (said, code) = p.start(&["--background"]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("a conversation on claude works night-work")
            && said.contains(&format!("process {}", open.0.id())),
        "{said}"
    );

    // Told to stop from elsewhere with a call under way, it is still there, and the way out that
    // the refusal names works.
    p.hook("hardhat");
    p.stop();
    for more in [&[][..], &["--background"]] {
        let (said, code) = p.start(more);
        assert!(code == 1 && said.contains("its turn goes on"), "{said}");
    }
    let (said, _) = p.start(&["--background"]);
    let (out, code) = p.as_printed(&said, "ns reset-shift");
    assert_eq!(code, 0, "{out}");
    let (said, code) = p.start(&["--background"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(p.workers().1.len(), 1);
    p.end_workers();
}

#[cfg(unix)]
#[test]
fn an_open_conversation_with_no_turn_gives_up_a_stopped_shift() {
    for (name, last, more) in [
        ("here", INTERRUPTED, &[][..]),
        ("background", INTERRUPTED, &["--background"]),
        ("told", "", &["--background"]),
    ] {
        let p = Project::new(&format!("again-open-{name}"));
        p.placed();
        let open = Open::new();
        p.converse_in(&open, last);
        if last.is_empty() {
            // With no transcript to read, the stop hook said that the turn ended.
            nightshift_infra::turn::ended(&p.site(), SESSION).expect("it is recorded");
        } else {
            // It was cut off in the middle of a call, whose end no hook tells.
            p.hook("hardhat");
        }
        p.stop();
        let (said, code) = p.start(more);
        assert_eq!(code, 0, "{name}: {said}");
        assert_eq!(p.workers().1.len(), more.len(), "{name}");
        p.end_workers();
    }
}

#[cfg(unix)]
#[test]
fn a_conversation_that_was_closed_does_not_keep_its_shift() {
    let p = Project::new("again-closed");
    p.placed();
    p.converse();
    let say = format!(
        r#"{{"session_id":"{SESSION}","hook_event_name":"SessionEnd","reason":"prompt_input_exit"}}"#
    );
    let (out, code) = p.ns(&["hook", "claude", "session-end"], Some(say.as_bytes()));
    assert_eq!(code, 0, "{out}");
    let (said, code) = p.start(&["--background"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(p.workers().1.len(), 1);
    p.end_workers();
}

#[cfg(unix)]
#[test]
fn a_start_lock_whose_process_id_another_program_has_does_not_block_the_shift() {
    let p = Project::new("again-lock");
    p.placed();
    let other = Open::new();
    p.0.file("runtime/starting/night-work/pid", &other.0.id().to_string());
    let from = std::time::Instant::now();
    let (said, code) = p.start(&["--background"]);
    assert_eq!(code, 0, "{said}");
    assert!(from.elapsed().as_secs() < 35, "it waited for nobody");
    p.end_workers();
}

#[cfg(unix)]
#[test]
fn a_start_beside_a_running_worker_says_what_it_did_not_apply() {
    let p = Project::new("again-options");
    p.placed();
    let (said, code) = p.start(&["--background", "--hours", "3"]);
    assert_eq!(code, 0, "{said}");
    let until = deadline::in_force(&p.site()).expect("a deadline");

    let (said, code) = p.start(&["--background"]);
    assert!(code == 0 && !said.contains("warn "), "{said}");
    let (said, code) = p.start(&["--background", "--hours", "9", "--effort", "high"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("ok worker already running"), "{said}");
    assert!(
        said.contains("warn length ") && said.contains("effort high was not applied"),
        "{said}"
    );
    assert_eq!(deadline::in_force(&p.site()), Some(until));
    // The command it gives is the one that moves the end, once its owner runs it.
    let (out, _) = p.as_printed(&said, "ns extend");
    assert!(
        out.contains("runs this in a terminal of their own"),
        "{out}"
    );
    let to = said.split("--until ").nth(1).expect("the new end");
    let to: i64 = to
        .lines()
        .next()
        .unwrap_or_default()
        .parse()
        .expect("a moment");
    assert!((to - until - 6 * HOUR).abs() < 60, "{to} after {until}");
    p.end_workers();
}

#[cfg(unix)]
#[test]
fn a_stopped_shift_goes_on_with_the_model_it_was_worked_on() {
    let p = Project::new("again-model");
    p.placed();
    let named = ["--background", "--model", "haiku", "--effort", "low"];
    let (said, code) = p.start(&named);
    assert_eq!(code, 0, "{said}");
    p.stop();
    p.end_workers();
    let (said, code) = p.ns(
        &["start-shift", "--shift", "night-work", "--background"],
        None,
    );
    assert_eq!(code, 0, "{said}");
    let runs_on = coordinator_seat(&p.site()).expect("who works it");
    assert_eq!(
        (runs_on.host.as_str(), runs_on.model, runs_on.effort),
        ("claude", Some("haiku".to_owned()), Some("low".to_owned()))
    );
    p.end_workers();
}

#[cfg(unix)]
#[test]
fn a_conversation_that_starts_as_a_worker_is_launched_leaves_the_shift_to_it() {
    let p = Project::new("again-late-bind");
    p.placed();
    let preflight = ["start-preflight", "--host", "claude"];
    let (said, code) = p.ns(&preflight, None);
    assert_eq!(code, 0, "{said}");
    // Before the conversation arms, another Start launches a worker.
    let (said, code) = p.start(&["--background"]);
    assert_eq!(code, 0, "{said}");
    p.hook("pulse");
    let (said, code) = p.ns(
        &["start-preflight", "--host", "claude", "--phase", "bind"],
        None,
    );
    assert!(
        code == 1 && said.contains("a headless worker works this shift"),
        "{said}"
    );
    assert!(p.site().is_live(), "the worker keeps the shift");
    assert_eq!(p.workers().1.len(), 1);
    p.end_workers();
}

#[cfg(unix)]
#[test]
fn a_shift_whose_worktree_is_gone_goes_on_from_its_own_commits_or_not_at_all() {
    let p = Project::new("again-worktree");
    p.placed();
    p.converse();
    let wt = p.worktree();
    let branch = p.git(&wt, &["branch", "--show-current"]);
    std::fs::write(wt.join("done.txt"), "done\n").expect("the work");
    p.git(&wt, &["add", "done.txt"]);
    p.git(&wt, &["commit", "-q", "-m", "one"]);
    let head = p.git(&wt, &["rev-parse", "HEAD"]);
    p.stop();
    p.hook("clock-out-gate");
    let path = wt.display().to_string();
    let goes_on = |how: &str| {
        let (said, code) = p.start(&[]);
        assert_eq!(code, 0, "{how}: {said}");
        assert_eq!(p.worktree(), wt, "{how}: {said}");
        assert_eq!(p.git(&wt, &["rev-parse", "HEAD"]), head, "{how}");
        assert_eq!(p.git(&wt, &["branch", "--show-current"]), branch, "{how}");
    };
    p.git(&p.0.project, &["worktree", "remove", "--force", &path]);
    goes_on("taken away by Git");
    std::fs::remove_dir_all(&wt).expect("removed");
    goes_on("deleted by hand");

    // Its branch is worked elsewhere, then not there at all.
    let top = p.0.project.clone();
    let refused = |why: &str| {
        p.stop();
        let before = p.git(&top, &["branch", "--list"]);
        let (said, code) = p.start(&["--background"]);
        assert!(code == 1 && said.contains(why), "{said}");
        assert!(!wt.exists());
        assert_eq!(p.git(&top, &["branch", "--list"]), before, "no new branch");
        assert_eq!(p.workers().0, 0);
        assert!(
            nightshift_infra::shift_history::paused(&p.site()),
            "still paused: {said}"
        );
    };
    p.git(&top, &["worktree", "remove", "--force", &path]);
    p.git(&top, &["switch", "-q", &branch]);
    refused("is checked out in");
    p.git(&top, &["switch", "-q", "main"]);
    p.git(&top, &["branch", "-m", &branch, "elsewhere"]);
    refused("and so is its branch");
    p.git(&top, &["branch", "-m", "elsewhere", &branch]);
    goes_on("its branch is back");
}

#[cfg(unix)]
#[test]
fn a_passed_deadline_is_said_and_never_keeps_a_shift_or_comes_back() {
    let p = Project::new("again-deadline");
    p.placed();
    let given = deadline::in_force(&p.site()).expect("the plan names a length");
    assert!((given - epoch_now() - 2 * HOUR).abs() < 60);
    p.converse();
    let id = p.id();
    assert_ne!(id, "");

    // It passes after Stop, before the session clocked out.
    p.stop();
    deadline::give(&p.site(), epoch_now() - HOUR).expect("the time passes");
    let (said, code) = p.start(&[]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("warn passed-deadline it passed at "),
        "{said}"
    );
    assert_eq!(p.id(), id, "the same shift");
    assert_eq!(
        deadline::in_force(&p.site()),
        None,
        "it goes on without one"
    );

    // The plan's length was its first one: the next resume does not bring it back.
    for _ in 0..2 {
        p.converse();
        p.stop();
        p.hook("clock-out-gate");
        let (said, code) = p.start(&[]);
        assert!(code == 0 && !said.contains("the plan ends this"), "{said}");
        assert_eq!(deadline::in_force(&p.site()), None, "{said}");
    }

    // Its owner names a new one.
    p.converse();
    p.stop();
    let (said, code) = p.start(&["--hours", "3"]);
    assert_eq!(code, 0, "{said}");
    let now = deadline::in_force(&p.site()).expect("a new deadline");
    assert!((now - epoch_now() - 3 * HOUR).abs() < 60, "{said}");
    assert_eq!(deadline::in_policy(&p.site()), Some(now));
    assert_eq!(p.id(), id);
    p.converse();
    p.stop();
    let (said, code) = p.start(&["--until", "1000000000"]);
    assert!(code == 1 && said.contains("a time still to come"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_shift_stopped_with_every_item_done_is_not_started_again() {
    let p = Project::new("again-done");
    p.placed();
    p.converse();
    p.0.file(
        "shifts/night-work/punch-list.md",
        &PLAN.replace("- [ ]", "- [x]"),
    );
    p.stop();
    for more in [&["--background"][..], &[]] {
        let (said, code) = p.start(more);
        assert!(code == 1 && said.contains("is finished"), "{said}");
    }
    assert_eq!(p.workers().0, 0);
    // As the refusal says, it can be filed as it is.
    let (said, code) = p.ns(
        &[
            "archive-receipts",
            "--project",
            &p.named(),
            "--shift",
            "night-work",
        ],
        None,
    );
    assert_eq!(code, 0, "{said}");
    assert!(
        !p.0.project.join(".nightshift/shifts/night-work").exists(),
        "{said}"
    );
}

#[test]
fn a_shift_goes_on_under_a_title_of_any_script() {
    let p = Project::new("again-script");
    let title = "Исправить вход";
    let list = PLAN.replace("Night Work", title);
    p.0.file("plans/waiting/punch-list.md", &list);
    // One an earlier release named by its date, for it could name no folder after the title.
    p.0.file(
        "shifts/2026-11-18/punch-list.md",
        &list.replace(title, "登录"),
    );
    let (said, code) = p.ns(&["start-shift", "--plan", title, "--host", "claude"], None);
    assert_eq!(code, 0, "{said}");
    for shift in ["исправить-вход", "2026-11-18"] {
        let (said, code) = p.ns(&["start-shift", "--shift", shift, "--host", "claude"], None);
        assert_eq!(code, 0, "{shift}: {said}");
    }
}

#[test]
fn a_plan_is_started_by_its_own_name_and_never_in_place_of_another() {
    let p = Project::new("again-named");
    let list = |title: &str| PLAN.replace("Night Work", title);
    for (folder, title) in [("c", "C#"), ("c-2", "C++"), ("old", "Old")] {
        p.0.file(&format!("plans/{folder}/punch-list.md"), &list(title));
    }
    let start = |by: &str, name: &str| p.ns(&["start-shift", by, name, "--host", "claude"], None);
    let starts = |by: &str, name: &str, shift: &str| {
        let (said, code) = start(by, name);
        assert_eq!(code, 0, "{name}: {said}");
        assert!(
            said.contains(&format!("ok shift {shift}\n")),
            "{name}: {said}"
        );
    };
    // The second Start of a plan goes on with its shift, by its folder and by its title.
    for name in ["c", "c", "C#"] {
        starts("--plan", name, "c");
    }
    assert!(p.0.project.join(".nightshift/plans/c-2").is_dir());
    for name in ["c-2", "c-2", "C++"] {
        starts("--plan", name, "c-shift-2");
    }
    starts("--plan", "c", "c");
    // What named a plan by the folder it had, as a schedule does, still starts it.
    let (said, code) = p.ns(&["plan", "rename", "old", "--to", "Café"], None);
    assert_eq!(code, 0, "{said}");
    starts("--plan", "old", "café");
    starts("--shift", "cafe\u{301}", "café");
}
