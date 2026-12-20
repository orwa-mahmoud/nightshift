//! Start on a shift that was started before: one agent works it however many Starts come, it goes on
//! from its own commits, a passed deadline does not keep it, and a finished one stays finished.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_infra::clock::epoch_now;
use nightshift_infra::deadline;
use nightshift_infra::process::{end_group, pid_alive, Alive, Signal};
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
        let (out, err, code) = execute(command, say);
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

    fn hook(&self, name: &str) -> String {
        let say = format!(
            r#"{{"session_id":"{SESSION}","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{{"command":"true"}}}}"#
        );
        let (out, code) = self.ns(&["hook", "claude", name], Some(say.as_bytes()));
        assert_eq!(code, 0, "{out}");
        out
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
        code == 1 && said.contains("a headless worker already works this shift"),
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
