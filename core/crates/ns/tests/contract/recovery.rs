//! Recovery through a block: work that moves after a headless worker was told to park keeps the
//! shift going, a shift that stands still is left, and the owner's next turn brings back one
//! watchman, which revives the same shift.

#![cfg(unix)]

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use nightshift_application::crew::agents;
use nightshift_application::project::site::Site;
use nightshift_application::shift::progress;
use nightshift_application::system::clock::epoch_now;

use crate::app_start::{until, App, Person, CLAUDE_COPY, CODEX_COPY, SHIFT};
use crate::support::{set_modified, sleeper, system_path, without_worker_marks};

const RULES: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
const LIST: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. Fix it.** <!-- id: aa11 -->\n";
const BEHIND: &str = "- [ ] **2. Next.** <!-- id: bb22 -->\n  - After item 1.\n";
const FREE: &str = "- [ ] **3. Free.** <!-- id: cc33 -->\n";
const SESSION: &str = "0e6b6f0e-1111-4222-8333-444455556666";
const NONCE: &str = "claude.1.n";
const NIGHT: &str = "shifts/night";
const RECEIPT: &str = "shifts/night/receipts/01-fix-it-aa11.md";
/// An agent's CLI that answers probes, logs each launch, binds its conversation through the hooks
/// of its own plugin copy and stays at work.
const AGENT: &str = r#"#!/bin/sh
case "$*" in
  agents*) echo '[]' ;;
  *' -p'*|exec*)
    me=$(basename "$0")
    echo "$me $(echo "$*" | tr '\n' ' ')" >> "$HOME/launches"
    env > "$HOME/worker-env"
    say="{\"session_id\":\"0e6b6f0e-1111-4222-8333-444455556666\",\"tool_name\":\"Bash\",\"tool_input\":{\"command\":\"true\"}}"
    for hook in hardhat pulse; do
      echo "$say" | "$HOME/.$me/plugins/cache/nightshift/nightshift/9.9.9/bin/ns" hook "$me" $hook >/dev/null
    done
    exec sleep 60 ;;
esac
"#;

/// Start `command` with `say` on its input.
fn begin(mut command: Command, say: &[u8]) -> Child {
    without_worker_marks(&mut command);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("it starts");
    // A command that ends without reading its input has closed it.
    let _ = child.stdin.take().expect("its input").write_all(say);
    child
}

/// What `child` printed, its errors and its status, once it ended.
fn ended(child: Child) -> (String, String, i32) {
    let out = child.wait_with_output().expect("it ends");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

fn execute(command: Command, say: Option<&[u8]>) -> (String, String, i32) {
    ended(begin(command, say.unwrap_or_default()))
}

/// A person whose project holds the armed shift `night`, owned by a Claude conversation.
struct Night(Person);

impl Night {
    fn new(name: &str, list: &str) -> Self {
        let person = Person::new(name, &[CLAUDE_COPY]);
        agents(&person);
        let night = Self(person);
        for (rel, text) in [
            ("punch-list.md", list.to_owned()),
            ("runtime/.shift-armed", String::new()),
            (
                "runtime/.shift-session",
                format!("{SESSION}\n\n\n\nclaude\n"),
            ),
            (
                "runtime/.shift-lease",
                format!("{SESSION}\nclaude\n1\n\n\n\n"),
            ),
        ] {
            night.file(rel, &text);
        }
        night
    }

    fn file(&self, rel: &str, text: &str) {
        self.0.f.file(&format!("{NIGHT}/{rel}"), text);
    }

    fn at(&self, rel: &str) -> PathBuf {
        self.0.state(&format!("{NIGHT}/{rel}"))
    }

    fn text(&self, rel: &str) -> String {
        crate::support::read_record(self.at(rel)).unwrap_or_default()
    }

    fn rule(&self, key: &str, value: serde_json::Value) {
        let mut rules: serde_json::Value = serde_json::from_str(RULES).expect("the template");
        rules[key] = value;
        self.0.f.file("rules.json", &rules.to_string());
    }

    fn site(&self) -> Site {
        Site::open(&self.0.f.project, Some("night".into())).expect("the site opens")
    }

    /// A headless worker, whose process is this test's, was launched as the work stands now.
    fn launched(&self) {
        let me = std::process::id();
        self.file(
            "runtime/.shift-lease",
            &format!("{SESSION}\nclaude\n1\n{NONCE}\n{me}\n\n"),
        );
        progress::mark_launch(&self.site(), NONCE);
    }

    /// That worker was let go as blocked, and its lease handed back.
    fn let_go(&self) {
        self.launched();
        self.file("runtime/.worker-blocked", &format!("{NONCE}\n"));
        self.file(
            "runtime/.shift-lease",
            &format!("{SESSION}\nclaude\n2\n\n\n\n"),
        );
    }

    fn ns(&self, args: &[&str], env: &[(&str, &str)]) -> Command {
        let home = &self.0.home;
        let mut c = Command::new(home.join(CLAUDE_COPY).join("bin/ns"));
        c.args(args)
            .current_dir(&self.0.f.project)
            .env_clear()
            .env("PATH", system_path(&home.join("cli")))
            .env("HOME", home)
            .env("NIGHTSHIFT_PLUGIN_ROOT", home.join(CLAUDE_COPY))
            .env("CLAUDE_PROJECT_DIR", &self.0.f.project)
            .env("NIGHTSHIFT_WATCH_SLEEP", "1")
            .env("NIGHTSHIFT_WATCH_RETRY", "0")
            .envs(env.iter().copied());
        c
    }

    fn call(&self, hook: &str, env: &[(&str, &str)]) -> Child {
        let say = format!(
            r#"{{"session_id":"{SESSION}","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{{"command":"true"}}}}"#
        );
        begin(self.ns(&["hook", "claude", hook], env), say.as_bytes())
    }

    fn hook(&self, hook: &str, env: &[(&str, &str)]) -> String {
        let (out, err, code) = ended(self.call(hook, env));
        assert_eq!(code, 0, "{err}");
        out
    }

    /// The worker tries to stop; what the gate says.
    fn stop(&self) -> String {
        self.hook(
            "clock-out-gate",
            &[
                ("NIGHTSHIFT_LEASE_NONCE", NONCE),
                ("NIGHTSHIFT_LEASE_GENERATION", "1"),
                ("NIGHTSHIFT_REVIVAL", "1"),
            ],
        )
    }

    /// Run a watchman for at most `wakes` wakes; its exit status.
    fn watch(&self, wakes: &str) -> i32 {
        let project = self.0.f.project.display().to_string();
        let c = self.ns(
            &[
                "watchman",
                "--host",
                "claude",
                "--project",
                &project,
                "--shift",
                "night",
                "--max-wakes",
                wakes,
                "--agent",
                "touch revived",
            ],
            &[("NIGHTSHIFT_WATCH_SLEEP", "0")],
        );
        execute(c, None).2
    }

    fn revived(&self) -> bool {
        self.0.f.project.join("revived").exists()
    }

    /// The live watchmen of this project, by their command lines.
    fn watchmen(&self) -> Vec<u32> {
        watchmen(&self.0.f.project)
    }

    /// The process `child` is the Builder of item 1, with a worker result that says `result`.
    fn builder(&self, item: &str, pid: &str, result: &str) -> String {
        let at = format!("agents/builder-{item}/runtime");
        self.file(
            &format!("{at}/agent"),
            &format!("parent=night\nitem={item}\n"),
        );
        self.file(&format!("{at}/.shift-armed"), "");
        self.file(
            &format!("{at}/.shift-lease"),
            &format!("h\nclaude\n1\nh.1.n\n{pid}\n\n"),
        );
        self.file(
            &format!("{at}/worker-result"),
            &format!("host=claude\nstarted=2026-12-20 01:00:00 (UTC+04:00)\n{result}"),
        );
        at
    }
}

impl Drop for Night {
    fn drop(&mut self) {
        for pid in self.watchmen() {
            let _ = nightshift_application::system::process::signal(
                pid,
                nightshift_application::system::process::Signal::Kill,
            );
        }
    }
}

fn watchmen(project: &Path) -> Vec<u32> {
    let named = nightshift_application::system::fs::resolved(project)
        .expect("the project")
        .display()
        .to_string();
    nightshift_application::system::process::commands()
        .expect("the processes are read")
        .into_iter()
        .filter(|(_, c)| {
            c.contains(&named)
                && nightshift_application::shift::watchman_start::is_watchman_command(c)
        })
        .map(|(pid, _)| pid)
        .collect()
}

fn agents(person: &Person) {
    for cli in ["claude", "codex"] {
        crate::support::write_record(person.home.join("cli").join(cli), AGENT).expect("the CLI");
    }
}

fn end(mut child: Child) {
    child.kill().expect("it stops");
    child.wait().expect("it is reaped");
}

#[test]
fn work_after_the_warning_keeps_the_worker_and_standing_still_lets_it_go() {
    let told = |name: &str| {
        let n = Night::new(name, LIST);
        n.rule("stallWarnEvery", serde_json::json!(2));
        n.launched();
        assert!(warned(&n), "{}", n.text("runtime/shift-log.md"));
        n
    };
    let n = told("recovery-gate");
    n.0.f
        .file(RECEIPT, "# 1. Fix it.\n\nHalf of it is in place.\n");
    assert!(n.stop().contains("block"), "the work moved: it is held");
    assert!(
        !n.at("runtime/.worker-blocked").exists(),
        "the block is gone"
    );
    let attempts = n.text("runtime/.stall");
    assert_eq!(attempts.lines().nth(1), Some("1"), "counted from here");

    // It did something since its launch, as one that was never told had.
    assert!(!warned(&n), "{}", n.text("runtime/shift-log.md"));
    assert!(n.stop().contains("block"), "it keeps its place");

    let still = told("recovery-gate-still");
    assert!(!still.stop().contains("block"), "it is let go");
    assert!(still.at("runtime/.worker-blocked").exists());
}

/// Whether the worker of `n` is told, within three stops, that nothing moved.
fn warned(n: &Night) -> bool {
    (0..3).any(|_| n.stop().contains("Nothing has moved"))
}

#[test]
fn work_after_the_release_is_revived_and_a_shift_that_stands_still_is_left() {
    let moved = Night::new("recovery-moved", LIST);
    moved.let_go();
    moved.file("inbox/snag-log.md", "- The parser drops a line · open\n");
    assert_eq!(moved.watch("2"), 7, "it watches on");
    assert!(moved.revived(), "{}", moved.text("runtime/shift-log.md"));
    assert!(!moved.at("runtime/.worker-blocked").exists());

    let still = Night::new("recovery-still", LIST);
    still.let_go();
    assert_eq!(still.watch("3"), 0, "it stands down");
    assert!(!still.revived());
    assert!(
        still.at("runtime/.shift-armed").exists(),
        "the shift stays armed"
    );
    assert!(!still.at("runtime/.watchman").exists());

    // Its Builder is at work: the watch goes on, and nobody is started meanwhile.
    let building = Night::new("recovery-building", &format!("{LIST}{FREE}"));
    building.let_go();
    let builder = sleeper();
    let record = building.builder("aa11", &builder.id().to_string(), "");
    assert_eq!(building.watch("3"), 7);
    assert!(!building.revived());
    end(builder);
    building.file(&format!("{record}/.ended"), "");
    assert_eq!(building.watch("3"), 0, "it ended with nothing done");
}

/// One launch of a headless worker that can do nothing and leaves `line` in the shift log: it tries
/// to stop until it is let go.
fn idle_launch(n: &Night, line: &str) -> bool {
    n.launched();
    let log = n.text("runtime/shift-log.md");
    n.file("runtime/shift-log.md", &format!("{log}{line}\n"));
    (0..12).any(|_| !n.stop().contains("block"))
}

#[test]
fn a_worker_that_only_leaves_a_line_in_the_shift_log_is_not_revived() {
    let n = Night::new("recovery-log-line", LIST);
    n.rule("stallWarnEvery", serde_json::json!(2));
    assert!(
        idle_launch(&n, "2026-12-20 01:00 · handover: nothing could be done"),
        "it is let go: {}",
        n.text("runtime/shift-log.md")
    );
    // The line it leaves as it goes is no work either.
    let log = n.text("runtime/shift-log.md");
    n.file(
        "runtime/shift-log.md",
        &format!("{log}2026-12-20 01:05 · handover: still nothing\n"),
    );
    nightshift_application::shift::lease::restore_to(&n.site(), "", None, |_| true)
        .expect("it is handed back");
    assert_eq!(n.watch("3"), 0, "the watchman stands down");
    assert!(!n.revived(), "{}", n.text("runtime/shift-log.md"));
}

#[test]
fn a_block_of_an_earlier_launch_stops_nobody() {
    let n = Night::new("recovery-outdated", LIST);
    n.let_go();
    n.file(
        "runtime/.shift-lease",
        &format!("{SESSION}\nclaude\n3\nclaude.3.n\n\n\n"),
    );
    n.watch("1");
    assert!(n.revived(), "{}", n.text("runtime/shift-log.md"));
}

/// The owner answers in the shift's conversation: two tool calls of one turn, at the same time.
/// Both are started from one thread, so the watchman one of them starts holds no pipe of the other.
fn owner_turn(n: &Night) -> String {
    let calls = [n.call("pulse", &[]), n.call("pulse", &[])];
    calls.map(|c| ended(c).0).concat()
}

#[test]
fn the_owners_next_turn_brings_back_one_watchman_that_revives_the_same_shift() {
    let n = Night::new("recovery-owner", LIST);
    n.let_go();
    assert_eq!(n.watch("3"), 0, "it stood down");

    let told = owner_turn(&n);
    assert!(told.contains("watches this shift again"), "{told}");
    assert_eq!(n.watchmen().len(), 1);
    let watchman = n.watchmen();
    owner_turn(&n);
    assert_eq!(n.watchmen(), watchman, "a later turn changes nothing");
    let log = n.text("runtime/shift-log.md");
    assert_eq!(log.matches("watchman armed").count(), 2, "{log}");

    // The session stops again, its last tool call long ago.
    n.file("runtime/.shift-pulse", &format!("1000000000 {SESSION}\n"));
    let launches = || crate::support::read_record(n.0.home.join("launches")).unwrap_or_default();
    until("the shift is not revived", || !launches().is_empty());
    until("the worker does not hold the shift", || {
        nightshift_application::host::pulse::owner_ok(&n.site(), SESSION)
            && n.text("runtime/.shift-pulse") != format!("1000000000 {SESSION}\n")
    });
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(launches().lines().count(), 1, "{}", launches());
    assert!(launches().contains(&format!("--resume {SESSION}")));
    assert_eq!(
        fs::read_dir(n.0.state("shifts"))
            .expect("the shifts")
            .count(),
        1,
        "no second shift"
    );
    end_worker(&n.0, NIGHT);
}

/// End the worker the shift's lease names.
fn end_worker(person: &Person, shift: &str) {
    assert!(end_worker_left(person, shift), "a worker holds the lease");
}

/// End the worker the shift's lease names, when it still names one: a stopped shift lets its worker
/// go by itself. Says whether there was one.
pub(crate) fn end_worker_left(person: &Person, shift: &str) -> bool {
    let lease = person.text(&format!("{shift}/runtime/.shift-lease"));
    let Some(pid) = lease.lines().nth(4).and_then(|p| p.parse::<u32>().ok()) else {
        return false;
    };
    let _ = nightshift_application::system::process::end_group(
        pid,
        nightshift_application::system::process::Signal::Kill,
    );
    let _ = nightshift_application::system::process::signal(
        pid,
        nightshift_application::system::process::Signal::Kill,
    );
    true
}

#[test]
fn a_shift_that_is_over_or_unwatched_by_choice_gets_no_watchman() {
    let left_alone = |name: &str, change: &dyn Fn(&Night)| {
        let n = Night::new(&format!("recovery-{name}"), LIST);
        n.let_go();
        change(&n);
        let told = n.hook("pulse", &[]);
        assert!(!told.contains("watch"), "{name}: {told}");
        assert!(n.watchmen().is_empty(), "{name}");
    };
    left_alone("stopped", &|n| n.file("STOP", "stopped by owner\n"));
    left_alone("expired", &|n| n.file("runtime/deadline", "1000000000\n"));
    left_alone("finished", &|n| {
        n.file("punch-list.md", &LIST.replace("[ ]", "[x]"));
    });
    left_alone("ended", &|n| n.file("runtime/.ended", "shiftId=x\n"));
    left_alone("closed", &|n| n.file("runtime/.session-end", "exit\n"));
    left_alone("unwatched", &|n| n.rule("watchMinutes", 0.into()));
    // A worker's own call is no owner's turn.
    let n = Night::new("recovery-headless", LIST);
    n.let_go();
    n.hook("pulse", &[("NIGHTSHIFT_LEASE_NONCE", NONCE)]);
    assert_eq!(n.watchmen(), [] as [u32; 0]);
}

#[test]
fn a_watchman_that_cannot_come_back_is_named_with_the_command_that_works() {
    let n = Night::new("recovery-command", LIST);
    n.let_go();
    fs::create_dir_all(n.at("runtime/watchman.log")).expect("a folder in the log's place");
    let told = n.hook("pulse", &[]);
    let doc: serde_json::Value = serde_json::from_str(&told).expect("a reply");
    let told = doc["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .expect("the conversation is told");
    let (_, command) = told.split_once("with: ").expect("the command");
    assert_eq!(n.watchmen(), [] as [u32; 0]);

    // Status and Doctor say the same, and the command works as printed.
    let says = |verb: &str| execute(n.ns(&[verb], &[]), None).0;
    assert!(
        says("status").contains("nothing is watching it"),
        "{}",
        says("status")
    );
    assert!(says("doctor").contains("no watchman"), "{}", says("doctor"));
    fs::remove_dir(n.at("runtime/watchman.log")).expect("the place is free");
    // Started by somebody in another language and time zone, it is the same watchman.
    let mut shell = Command::new("sh");
    shell
        .args(["-c", command.lines().next().expect("one line")])
        .env("LC_ALL", "ru_RU.UTF-8")
        .env("TZ", "Asia/Tokyo");
    for (k, v) in n.ns(&[], &[]).get_envs() {
        shell.env(k, v.expect("a value"));
    }
    let (out, err, code) = execute(shell, None);
    assert_eq!(code, 0, "{command}: {out}{err}");
    assert_eq!(n.watchmen().len(), 1);
    let pid = n.watchmen()[0];
    let status = says("status");
    assert!(
        status.contains(&format!("watchman alive (pid {pid})")),
        "{pid}: {status}"
    );
    assert!(says("doctor").contains(&format!("watchman pid {pid} is alive")));
}

#[test]
fn a_coordinator_that_waits_is_revived_only_once_an_agent_ended() {
    let n = Night::new("recovery-waits", &format!("{LIST}{BEHIND}"));
    let builder = sleeper();
    let record = n.builder("aa11", &builder.id().to_string(), "");
    assert_eq!(n.watch("3"), 7);
    assert!(!n.revived(), "{}", n.text("runtime/shift-log.md"));
    end(builder);
    n.file(&format!("{record}/.ended"), "");
    n.watch("1");
    assert!(n.revived(), "{}", n.text("runtime/shift-log.md"));
}

#[test]
fn a_coordinator_whose_subagents_have_their_items_is_held_for_one_that_can_start() {
    let held = |name: &str, list: &str| {
        let n = Night::new(name, list);
        let transcript = n.0.f.project.join("t.jsonl");
        crate::support::write_record(&transcript, "{\"type\":\"user\"}\n").expect("the transcript");
        let beside = n.0.f.project.join("t/subagents");
        fs::create_dir_all(&beside).expect("the subagents' folder");
        crate::support::write_record(
            beside.join("agent-a1.jsonl"),
            "{\"type\":\"assistant\",\"isSidechain\":true,\"message\":{\"stop_reason\":\"tool_use\"}}\n",
        )
        .expect("its transcript");
        n.file(
            "runtime/.shift-session",
            &format!("{SESSION}\n{}\n\n\nclaude\n", transcript.display()),
        );
        n.builder("aa11", "", "subagent=a1\n");
        let say = serde_json::json!({ "session_id": SESSION, "transcript_path": transcript });
        let c = n.ns(&["hook", "claude", "clock-out-gate"], &[]);
        let (out, err, code) = execute(c, Some(say.to_string().as_bytes()));
        assert_eq!(code, 0, "{err}");
        out.contains("block")
    };
    assert!(held("gate-subagent-free", &format!("{LIST}{FREE}")));
    assert!(!held("gate-subagent-behind", &format!("{LIST}{BEHIND}")));
}

/// `ns wait-agents`, left to run.
fn waiting(n: &Night) -> Child {
    n.ns(&["dispatch", "wait-agents", "--shift", "night"], &[])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("it starts")
}

fn line(child: Child) -> String {
    let out = child.wait_with_output().expect("it ends");
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).expect("text");
    assert_eq!(text.lines().count(), 1, "one line: {text}");
    text
}

#[test]
fn a_wait_ends_with_each_change_of_the_agents_once() {
    let n = Night::new("recovery-wait", &format!("{LIST}{BEHIND}{FREE}"));
    let ids = ["aa11", "bb22", "cc33", "dd44"];
    let mut at_work: Vec<Child> = ids.iter().map(|_| sleeper()).collect();
    let records: Vec<String> = ids
        .iter()
        .zip(&at_work)
        .map(|(id, child)| n.builder(id, &child.id().to_string(), ""))
        .collect();

    let mut wait = waiting(&n);
    std::thread::sleep(Duration::from_millis(500));
    assert!(wait.try_wait().expect("asked").is_none(), "all are at work");
    // As an agent does it: its ending is on record before its process goes.
    n.file(&format!("{}/.ended", records[0]), "");
    end(at_work.remove(0));
    let said = line(wait);
    assert!(said.contains("Builder of item aa11 finished"), "{said}");

    // Ended before the next wait began, with its words kept in the shift log.
    end(at_work.remove(0));
    n.file("runtime/shift-log.md", "2026-12-20 02:00:00 (UTC+04:00) · helper night-builder-bb22 left item bb22: out of usage · “resets at 3am”\n");
    n.builder("bb22", "", "exit=1\n");
    let said = line(waiting(&n));
    assert!(
        said.contains("item bb22 failed (out of usage: resets at 3am)") && !said.contains("aa11"),
        "{said}"
    );

    // One that runs and writes nothing, told once and still quiet after.
    let long_ago = SystemTime::now() - Duration::from_hours(2);
    for file in [".shift-lease", "worker-result"] {
        set_modified(&n.at(&format!("{}/{file}", records[2])), long_ago);
    }
    let said = line(waiting(&n));
    assert!(said.contains("item cc33 still runs"), "{said}");
    // One that slept with the computer until a moment ago is not silent since before it slept.
    for file in [".shift-lease", "worker-result"] {
        set_modified(&n.at(&format!("{}/{file}", records[3])), long_ago);
    }
    agents::woke(&n.site(), epoch_now());
    let wait = waiting(&n);
    std::thread::sleep(Duration::from_millis(500));
    n.file("STOP", "stopped by owner\n");
    assert!(line(wait).contains("was told to stop"));
    at_work.into_iter().for_each(end);
}

/// Whether the pulse `text` is of a tool call the revived worker has made and ended.
fn made_a_call(text: &str) -> bool {
    !text.starts_with("1000000000") && text.split_whitespace().count() == 2
}

/// The worker of a shift started from an app opened with another agent's copy dies; its own
/// agent's watchman brings the same conversation back.
fn revived_from_another_agents_app(name: &str, app_copy: &str, host: &str, resumes: &str) {
    let person = Person::new(name, &[CLAUDE_COPY, CODEX_COPY]);
    agents(&person);
    let app = App::opened_with(
        &person,
        app_copy,
        &[
            ("NIGHTSHIFT_WATCH_SLEEP", "1"),
            ("NIGHTSHIFT_WATCH_RETRY", "0"),
        ],
    );
    let (status, answer) = app.start(host);
    assert_eq!(status, 200, "{answer}");
    assert!(answer["unwatched"].is_null(), "{answer}");
    let pulse = format!("{SHIFT}/runtime/.shift-pulse");
    until("the worker did not bind its conversation", || {
        person.text(&pulse).contains(SESSION)
    });
    let shift = format!("{}/night-work", app.shifts());
    let shown = app.call("GET", &shift, &().into()).1;
    assert_eq!(shown["watch"], "watched");
    assert_eq!(shown["watchman"]["host"], host, "{shown}");
    assert!(shown["watchman"]["everyMinutes"].is_u64(), "{shown}");

    end_worker(&person, SHIFT);
    person.f.file(&pulse, &format!("1000000000 {SESSION}\n"));
    let launches = || crate::support::read_record(person.home.join("launches")).unwrap_or_default();
    until("the worker was not revived", || {
        launches().lines().count() > 1
    });
    let again = launches().lines().nth(1).unwrap_or_default().to_owned();
    assert!(
        again.starts_with(host) && again.contains(resumes) && again.contains(SESSION),
        "{again}"
    );
    until("the revived worker did not take the shift", || {
        made_a_call(&person.text(&pulse))
    });

    let watchman = person.watchman().expect("a watchman");
    let _ = nightshift_application::system::process::signal(
        watchman.parse().expect("a pid"),
        nightshift_application::system::process::Signal::Kill,
    );
    until("the watchman outlived its end", || {
        person.watchman().is_none()
    });
    assert_eq!(app.call("GET", &shift, &().into()).1["watch"], "unwatched");
    // While a Start goes on, its watchman is still to come.
    let site = Site::open(&person.f.project, Some("night-work".into())).expect("the site opens");
    let start = nightshift_application::planning::starting::hold(&site);
    assert!(app.call("GET", &shift, &().into()).1["watch"].is_null());
    drop(start);
}

#[test]
fn a_claude_worker_is_revived_whichever_agents_copy_opened_the_app() {
    revived_from_another_agents_app("revive-claude", CODEX_COPY, "claude", "--resume");
}

#[test]
fn a_codex_worker_is_revived_whichever_agents_copy_opened_the_app() {
    revived_from_another_agents_app("revive-codex", CLAUDE_COPY, "codex", "exec resume");
}

#[test]
fn a_shift_is_revived_and_resumed_on_the_connection_it_was_started_on() {
    let person = Person::new("revive-connection", &[CLAUDE_COPY]);
    agents(&person);
    crate::support::write_record(
        person.home.join("config/nightshift/agents.json"),
        r#"{"version":1,"hosts":{"claude":{"connections":{"work":{"environment":{"WORK_REGION":"eu"}}}}}}"#,
    )
    .expect("the connection");
    let app = App::opened_with(
        &person,
        CLAUDE_COPY,
        &[
            ("NIGHTSHIFT_WATCH_SLEEP", "1"),
            ("NIGHTSHIFT_WATCH_RETRY", "0"),
        ],
    );
    let (status, answer) = app.call(
        "POST",
        &app.shifts(),
        &serde_json::json!({ "plan": "night-work", "host": "claude", "background": true, "connection": "work" }),
    );
    assert_eq!(status, 200, "{answer}");
    let pulse = format!("{SHIFT}/runtime/.shift-pulse");
    until("the worker did not bind its conversation", || {
        person.text(&pulse).contains(SESSION)
    });
    let watchman = person.watchman().expect("a watchman");
    let _ = nightshift_application::system::process::signal(
        watchman.parse().expect("a pid"),
        nightshift_application::system::process::Signal::Kill,
    );
    until("the watchman outlived its end", || {
        person.watchman().is_none()
    });
    let env = person.home.join("worker-env");
    fs::remove_file(&env).expect("the first worker's environment");

    // The request names no connection: the shift's own record does.
    let watch = format!("{}/night-work/watchman", app.shifts());
    let (status, answer) = app.call("POST", &watch, &serde_json::json!({}));
    assert_eq!(status, 200, "{answer}");
    end_worker(&person, SHIFT);
    person.f.file(&pulse, &format!("1000000000 {SESSION}\n"));
    until("the worker was not revived", || env.is_file());
    let on_its_connection = || {
        until("its environment is whole", || {
            crate::support::read_record(&env).is_ok_and(|t| t.contains("WORK_REGION=eu"))
        });
    };
    on_its_connection();
    until("the revived worker did not take the shift", || {
        made_a_call(&person.text(&pulse))
    });

    // Paused, it goes on there too when the person picks no other agent.
    let shift = format!("{}/night-work", app.shifts());
    let (status, answer) = app.call("POST", &format!("{shift}/stop"), &serde_json::json!({}));
    assert_eq!(status, 200, "{answer}");
    end_worker(&person, SHIFT);
    until("the watchman outlived the stop", || {
        person.watchman().is_none()
    });
    fs::remove_file(&env).expect("the revived worker's environment");
    let (status, answer) = app.call("POST", &format!("{shift}/resume"), &serde_json::json!({}));
    assert_eq!(status, 200, "{answer}");
    on_its_connection();
}
