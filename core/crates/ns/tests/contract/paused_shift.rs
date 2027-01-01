//! A shift that leaves its work with items still to do is paused: its folder stays whole, whatever
//! is asked of Archive, until its owner files it for good; it goes on in place, under the same id;
//! and its history says when it was paused, why, and when its work went on.

use std::fs;
use std::process::Command;

use nightshift_application::app::{shifts, timeline};
use nightshift_application::project::site::Site;
use nightshift_application::shift::events;
use nightshift_application::shift::shift_history;
use nightshift_application::system::clock::epoch_now;
use nightshift_domain::events::Kind;
use nightshift_domain::shift_history::{History, PauseWhy};
use nightshift_domain::shift_records::ShiftState;

use crate::support::{execute, plugin_root, tree, without_worker_marks, Fixture};

const RULES: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
const SESSION: &str = "0e6b6f0e-1111-4222-8333-444455556666";
const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;
const LIST: &str = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n\
- [x] **1. One.** <!-- id: aa11 -->\n\
- [ ] **2. Two.** <!-- id: bb22 -->\n\
- [ ] **3. Three.** <!-- id: cc33 -->\n";

/// A project whose shift `night` is about to be armed, beside an armed shift of its own.
struct Night(Fixture);

impl Night {
    fn new(name: &str, list: &str) -> Self {
        let f = Fixture::new(name);
        f.file("state-version", "5\n");
        f.file("rules.json", RULES);
        f.file("runtime/work-mode", "artifact\n");
        f.file("shifts/night/punch-list.md", list);
        f.file("shifts/night/.plan-id", "id=0011223344556677\n");
        f.file(
            "shifts/night/receipts/01-one-aa11.md",
            "# 1. One\n\nDone.\n",
        );
        f.file(
            "shifts/night/inbox/snag-log.md",
            "# Snag Log\n\n---\n\n- a drip · open\n",
        );
        f.file("shifts/night/notes.txt", "my notes\n");
        f.file(
            "shifts/other/punch-list.md",
            &LIST.replace("List — night", "List — other"),
        );
        f.file("shifts/other/runtime/.shift-armed", "");
        Self(f)
    }

    fn text(&self, rel: &str) -> String {
        crate::support::read_record(self.0.project.join(".nightshift").join(rel))
            .unwrap_or_default()
    }

    fn there(&self, rel: &str) -> bool {
        fs::symlink_metadata(self.0.project.join(".nightshift").join(rel)).is_ok()
    }

    fn site(&self) -> Site {
        Site::open(&self.0.project, Some("night".to_owned())).expect("the site opens")
    }

    fn history(&self) -> History {
        shift_history::read(&self.site())
    }

    /// What `ns` answers, for the shift `night` unless the command names its own.
    fn ns(&self, args: &[&str]) -> (String, i32) {
        self.ns_with(args, None)
    }

    fn ns_with(&self, args: &[&str], say: Option<&[u8]>) -> (String, i32) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .current_dir(&self.0.project)
            .env("HOME", self.0.project.join(".home"))
            .env("XDG_CONFIG_HOME", self.0.project.join(".home/.config"))
            .env("CLAUDE_PROJECT_DIR", &self.0.project)
            .env("NIGHTSHIFT_HOST", "claude")
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
            .env_remove("CODEX_PROJECT_DIR");
        without_worker_marks(&mut command);
        if args.contains(&"--shift") || args.contains(&"--plan") {
            command.env_remove("NIGHTSHIFT_SHIFT");
        } else {
            command.env("NIGHTSHIFT_SHIFT", "night");
        }
        let (out, err, code) = execute(command, say);
        (format!("{out}{err}"), code)
    }

    fn project(&self) -> String {
        self.0.project.display().to_string()
    }

    fn hook(&self, name: &str) -> String {
        self.hook_with(name, &serde_json::json!({}))
    }

    /// The hook `name` as a shell call of the conversation fires it, with `more` in its payload.
    fn hook_with(&self, name: &str, more: &serde_json::Value) -> String {
        let mut say = serde_json::json!({
            "session_id": SESSION, "hook_event_name": "PostToolUse",
            "tool_name": "Bash", "tool_input": { "command": "true" },
        });
        for (key, value) in more.as_object().into_iter().flatten() {
            say[key] = value.clone();
        }
        let say = say.to_string();
        let (out, code) = self.ns_with(&["hook", "claude", name], Some(say.as_bytes()));
        assert_eq!(code, 0, "{out}");
        out
    }

    /// A call begins, or ends: `id` is the host's own, `agent` the subagent that makes it.
    fn call(&self, begins: bool, id: &str, agent: &str) {
        let name = if begins { "hardhat" } else { "pulse" };
        let mut more = serde_json::json!({});
        for (key, value) in [("tool_use_id", id), ("agent_id", agent)] {
            if !value.is_empty() {
                more[key] = value.into();
            }
        }
        self.hook_with(name, &more);
    }

    /// Start prepares the shift: its preflight, then its policy.
    fn prepare(&self) -> String {
        let project = self.project();
        let (said, code) = self.ns(&["start-preflight", "--project", &project, "--host", "claude"]);
        assert_eq!(code, 0, "{said}");
        let (out, code) = self.ns(&[
            "start-preflight",
            "--project",
            &project,
            "--phase",
            "snapshot",
        ]);
        assert_eq!(code, 0, "{out}");
        said
    }

    /// The conversation arms the shift and makes its first two tool calls.
    fn work(&self) {
        self.0.file("shifts/night/runtime/.shift-armed", "");
        self.0.file(
            "shifts/night/runtime/.shift-session",
            &format!("{SESSION}\n\n\n\nclaude\n"),
        );
        self.hook("pulse");
        self.hook("pulse");
    }

    fn stop(&self, reason: &str) -> String {
        let (out, code) = self.ns(&[
            "stop-shift",
            "--project",
            &self.project(),
            "--reason",
            reason,
        ]);
        assert_eq!(code, 0, "{out}");
        out
    }

    fn archive(&self, more: &[&str]) -> (String, i32) {
        let project = self.project();
        let mut args = vec![
            "archive-receipts",
            "--project",
            &project,
            "--shift",
            "night",
        ];
        args.extend(more);
        self.ns(&args)
    }

    /// Every record of the project under `folder`.
    fn records(&self, folder: &str) -> Vec<(String, String)> {
        let mut all = tree(
            &self.0.project.join(".nightshift").join(folder),
            &self.0.project,
        );
        // Reading the rules keeps a copy of them in the shift's runtime folder.
        all.retain(|(path, _)| !path.ends_with("last-rules.json"));
        // The links at the top of a page follow the plans there are.
        all.into_iter()
            .map(|(path, text)| (path, nightshift_domain::nav::without(&text)))
            .collect()
    }

    /// Archive while the shift is paused: it says so, and changes no record anywhere.
    fn archive_leaves_it_whole(&self) {
        // The figures of the session that stopped are finished in the background.
        nightshift_application::shift::gate_usage::wait_until_settled(&self.site());
        let before = self.records("");
        let (out, code) = self.archive(&[]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("nothing filed: night is paused"), "{out}");
        assert_eq!(self.records(""), before);
        assert!(!self.there("archive/night"), "nothing is split off");
    }

    /// `seconds` go by: every moment recorded so far is that much earlier.
    fn later(&self, seconds: i64) {
        let earlier = |at: &str| at.parse::<i64>().expect("an epoch") - seconds;
        for name in ["marks.tsv", "pauses.tsv", "resumes.tsv"] {
            let rel = format!("shifts/night/runtime/usage/{name}");
            let text = self.text(&rel);
            if text.is_empty() {
                continue;
            }
            let moved: String = text
                .lines()
                .map(|line| {
                    let (at, rest) = line
                        .split_once('\t')
                        .map_or((line, None), |(a, r)| (a, Some(r)));
                    rest.map_or_else(
                        || format!("{}\n", earlier(at)),
                        |rest| format!("{}\t{rest}\n", earlier(at)),
                    )
                })
                .collect();
            self.0.file(&rel, &moved);
        }
        let logs = self
            .site()
            .path("events")
            .expect("this layout keeps events");
        for log in fs::read_dir(logs).into_iter().flatten().flatten() {
            let moved = crate::support::read_record(log.path())
                .expect("an event log")
                .lines()
                .fold(String::new(), |all, line| {
                    let mut event: serde_json::Value =
                        serde_json::from_str(line).expect("an event");
                    let at = event["at"].as_i64().expect("an epoch");
                    event["at"] = (at - seconds).into();
                    all + &event.to_string() + "\n"
                });
            crate::support::write_record(log.path(), moved).expect("the event log");
        }
    }

    /// `seconds` go by in which nobody worked: the last tool call is that much earlier too.
    fn unworked(&self, seconds: i64) {
        self.later(seconds);
        let rel = "shifts/night/runtime/.shift-pulse";
        let text = self.text(rel);
        let (at, rest) = text.split_once(' ').expect("a tool call was made");
        let at: i64 = at.parse().expect("an epoch");
        self.0.file(rel, &format!("{} {rest}", at - seconds));
        let calls = "shifts/night/runtime/.open-calls";
        let dir = self.0.project.join(".nightshift").join(calls);
        for call in fs::read_dir(dir).into_iter().flatten().flatten() {
            let rel = format!("{calls}/{}", call.file_name().to_string_lossy());
            let text = self.text(&rel);
            let (at, rest) = text.split_once('\t').expect("a call on record");
            let at: i64 = at.parse().expect("an epoch");
            self.0.file(&rel, &format!("{}\t{rest}", at - seconds));
        }
    }

    /// The seconds `ns time-states` gives the shift in `state`.
    fn elapsed(&self, state: &str) -> i64 {
        let (out, code) = self.ns(&["time-states"]);
        assert_eq!(code, 0, "{out}");
        out.lines()
            .filter_map(|l| l.strip_prefix(&format!("elapsed\t{state}\t")))
            .filter_map(|n| n.parse::<i64>().ok())
            .sum()
    }

    fn set_item(&self, from: &str, to: &str) {
        let list = self.text("shifts/night/punch-list.md");
        assert!(list.contains(from), "{list}");
        self.0
            .file("shifts/night/punch-list.md", &list.replace(from, to));
    }

    /// The shift's id, as its policy records it.
    fn id(&self) -> String {
        nightshift_application::checkout::work_target::policy_shift_id(&self.site())
            .unwrap_or_default()
    }

    fn count(&self, kind: Kind) -> usize {
        events::read(&self.site())
            .events
            .iter()
            .filter(|e| e.kind == kind)
            .count()
    }

    /// The shift as the app reads it, from its live or its filed folder.
    fn in_app(&self) -> (shifts::Shift, History) {
        let run = shifts::all(&self.0.project)
            .expect("the shifts read")
            .into_iter()
            .find(|r| r.live_name == "night")
            .expect("night is listed");
        let history = shifts::history(&run)
            .expect("its history reads")
            .expect("a shift has one");
        (run, history)
    }
}

/// Whether `a` and `b` are the same moment, give or take what the commands between them took.
fn near(a: i64, b: i64) -> bool {
    (a - b).abs() < 60
}

#[test]
fn a_shift_paused_twice_goes_on_in_place_and_is_filed_once_it_is_done() {
    let n = Night::new("paused-twice", LIST);
    let other = n.records("shifts/other");
    n.prepare();
    n.work();
    let id = n.id();
    assert_ne!(id, "");

    // Its owner stops it an hour in, then again; its session clocks out.
    n.later(HOUR);
    let said = n.stop("lunch");
    assert!(said.contains("paused its folder stays whole"), "{said}");
    let log = n.text("shifts/night/runtime/usage/pauses.tsv");
    n.stop("still lunch");
    n.hook("clock-out-gate");
    assert!(!n.there("shifts/night/runtime/.shift-armed"), "it ended");
    assert_eq!(n.text("shifts/night/runtime/usage/pauses.tsv"), log);
    assert_eq!(n.count(Kind::OwnerStop), 1);
    n.archive_leaves_it_whole();
    assert_eq!(n.in_app().0.state, ShiftState::Stopped);

    // The next day Start prepares it twice. It goes on with its first tool call, not before.
    n.later(DAY);
    n.prepare();
    let said = n.prepare();
    assert!(
        said.contains("ok resume night goes on in its own folder, paused since ")
            && said.contains(": stopped by the owner\n"),
        "{said}"
    );
    assert!(n.history().open().is_some(), "nothing has worked yet");
    n.work();
    assert_eq!(n.id(), id, "the same shift");
    let first = n.history();
    assert_eq!(first.pauses.len(), 1, "{first:?}");
    assert_eq!(first.pauses[0].said.as_deref(), Some("lunch"));
    assert!(first.pauses[0].to.is_some_and(|to| near(to, epoch_now())));
    assert_eq!(n.count(Kind::Started), 2, "armed once, resumed once");

    // Two hours on, its deadline ends the session.
    n.later(2 * HOUR);
    n.set_item("- [ ] **2.", "- [x] **2.");
    n.0.file("shifts/night/runtime/deadline", "1700000000\n");
    n.hook("clock-out-gate");
    n.archive_leaves_it_whole();
    assert_eq!(n.id(), id, "its policy stays with it");
    assert_eq!(n.history().open().map(|p| p.why), Some(PauseWhy::Deadline));

    // Two days on it goes on without that deadline, and is not ended by it again.
    n.later(2 * DAY);
    n.prepare();
    n.work();
    let held = n.hook("clock-out-gate");
    assert!(held.contains("block"), "the open item holds it: {held}");
    assert!(n.there("shifts/night/runtime/.shift-armed"));
    assert_eq!(n.id(), id);

    // An hour later it is done, its receipts and diagram written, and the whole of it is filed as
    // one shift.
    n.later(HOUR);
    n.set_item("- [ ] **3.", "- [x] **3.");
    for (record, text) in [
        ("receipts/02-two-bb22.md", "# 2. Two\n\nDone.\n"),
        ("receipts/03-three-cc33.md", "# 3. Three\n\nDone.\n"),
        (
            "receipts/architecture.md",
            "# Architecture\n\nOne module.\n",
        ),
    ] {
        n.0.file(&format!("shifts/night/{record}"), text);
    }
    n.hook("pulse");
    n.hook("clock-out-gate");
    let (elapsed, paused) = n.history().seconds(epoch_now()).expect("it started");
    assert!(near(paused, 3 * DAY), "{paused}");
    assert!(near(elapsed, 3 * DAY + 4 * HOUR), "{elapsed}");
    let (out, code) = n.archive(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(!n.there("shifts/night") && n.there("archive/night/notes.txt"));
    let (run, filed) = n.in_app();
    assert_eq!(run.state, ShiftState::Ended);
    assert_eq!(filed, {
        let mut whole = filed.clone();
        whole.pauses.retain(|p| p.to.is_some());
        whole
    });
    assert_eq!(filed.pauses.len(), 2);
    assert!(near(
        filed.seconds(epoch_now() + DAY).expect("it started").0,
        elapsed
    ));
    let page = n.text("archive/night/README.md");
    assert!(
        page.contains("stopped by the owner: lunch") && page.contains("the deadline passed"),
        "{page}"
    );

    assert_eq!(
        n.records("shifts/other"),
        other,
        "the other shift is untouched"
    );
}

/// Stopped after `worked` hours of work and nine without any, the shift was paused for nine hours
/// on every surface.
fn nine_hours_paused(n: &Night, worked: i64) {
    n.stop("done for now");
    let (elapsed, paused) = n.history().seconds(epoch_now()).expect("it started");
    assert!(near(paused, 9 * HOUR), "the history: {paused}");
    assert!(near(elapsed, (worked + 9) * HOUR), "{elapsed}");
    for (state, seconds) in [("working", worked * HOUR), ("paused", 9 * HOUR)] {
        let said = n.elapsed(state);
        assert!(near(said, seconds), "time-states, {state}: {said}");
    }
    let receipt = n.text("shifts/night/receipts/02-two-bb22.md");
    // To the minute, give or take the seconds the commands between took.
    let hours = |minutes: i64| match (minutes / 60, minutes % 60) {
        (0, m) => format!("| working | {m}m"),
        (h, m) => format!("| working | {h}h {m}m"),
    };
    let minutes = worked * 60;
    assert!(
        [minutes, minutes - 1]
            .into_iter()
            .any(|m| receipt.contains(&hours(m))),
        "{receipt}"
    );
}

#[test]
fn hours_without_a_tool_call_in_one_conversation_are_a_pause_on_every_surface() {
    let n = Night::new("paused-quiet", LIST);
    n.prepare();
    n.work();
    n.later(HOUR);
    n.unworked(9 * HOUR);
    n.hook("pulse");
    assert_eq!(
        n.history().pauses.last().map(|p| p.why),
        Some(PauseWhy::Quiet)
    );
    n.hook("pulse");
    assert_eq!(n.history().pauses.len(), 1);
    n.later(HOUR);
    nine_hours_paused(&n, 2);
}

#[test]
fn an_item_still_in_hand_counts_up_to_now_and_once() {
    let n = Night::new("paused-in-hand", LIST);
    n.prepare();
    n.work();
    n.later(2 * HOUR);
    let counted = |hours: i64| {
        let in_app = n.in_app().0.working_seconds;
        let in_app = i64::try_from(in_app).expect("a number of seconds");
        for (place, said) in [("time-states", n.elapsed("working")), ("the app", in_app)] {
            assert!(near(said, hours * HOUR), "{place}: {said}");
        }
    };
    counted(2);
    n.set_item("- [ ] **2.", "- [x] **2.");
    n.hook("clock-out-gate");
    counted(2);
}

#[test]
fn an_item_in_hand_names_the_model_at_work_on_it() {
    let n = Night::new("paused-in-hand-model", LIST);
    n.prepare();
    n.work();
    // The conversation ran on another model before it took the item up, and spends on this one since.
    let usage = "shifts/night/runtime/usage";
    let marks = n.text(&format!("{usage}/marks.tsv"));
    let before = "input=5,cache_write=0,cache_read=0,output=5,reasoning=0";
    let none = "input=0,cache_write=0,cache_read=0,output=0,reasoning=0";
    let line = |id: &str, model: &str| {
        format!("/{id}.jsonl\tclaude\t{model}\ttranscript-incremental\t9\t{none}\t{before}\n")
    };
    let at = epoch_now() - HOUR;
    n.0.file(
        &format!("{usage}/marks.tsv"),
        &format!("{marks}{at}\t1. One.\t{before}\ttick\tclaude/claude-fable-5-2:{before}\n"),
    );
    n.0.file(
        &format!("{usage}/segments.tsv"),
        &(line("a", "claude-fable-5-2") + &line("b", "claude-opus-5-6")),
    );
    let told = timeline::counted(&n.0.project, "night").expect("the timeline reads");
    let held: Vec<_> = told
        .seats
        .iter()
        .filter(|s| s.item_id == "bb22")
        .map(|s| (s.model.as_str(), s.to))
        .collect();
    assert_eq!(held, [("claude-opus-5-6", None)]);
}

#[test]
fn a_shift_that_waits_out_a_usage_limit_counts_no_work_until_it_goes_on() {
    let n = Night::new("paused-limit", LIST);
    n.prepare();
    n.work();
    n.later(HOUR);
    let limit = epoch_now();
    n.0.file(
        "shifts/night/runtime/usage/pauses.tsv",
        &format!("{limit}\tusage limit\n"),
    );
    n.later(3 * HOUR);
    let run = n.in_app().0;
    let worked = i64::try_from(run.working_seconds).expect("a number of seconds");
    assert!(near(worked, HOUR), "{worked}");
    assert_eq!(run.idle_since, Some(limit - 3 * HOUR));
}

#[test]
fn a_long_tool_call_is_work() {
    let n = Night::new("paused-long-call", LIST);
    n.prepare();
    n.work();
    n.hook("hardhat");
    n.unworked(3 * HOUR);
    n.hook("pulse");
    assert_eq!(n.history().pauses, []);
    n.unworked(3 * HOUR);
    n.hook("hardhat");
    assert_eq!(n.history().pauses.len(), 1, "nothing ran before this call");
}

#[test]
fn a_long_call_is_work_whatever_ends_beside_it() {
    for (name, ids) in [("ids", ["build", "read"]), ("none", ["", ""])] {
        let n = Night::new(&format!("paused-beside-{name}"), LIST);
        n.prepare();
        n.work();
        n.call(true, ids[0], "");
        n.call(true, ids[1], "");
        n.call(false, ids[1], "");
        n.unworked(HOUR);
        n.call(false, ids[0], "");
        assert_eq!(n.history().pauses, [], "{name}");
        // Nothing is left under way: a silence counts again.
        n.unworked(HOUR);
        n.call(true, ids[1], "");
        assert_eq!(n.history().pauses.len(), 1, "{name}");
    }
}

#[test]
fn a_long_call_of_a_subagent_is_work_with_or_without_an_item() {
    let n = Night::new("paused-subagent", LIST);
    n.prepare();
    n.work();
    // A subagent with no item builds, alone and while the call that started it runs.
    for task in [false, true] {
        if task {
            n.call(true, "task", "");
        }
        n.call(true, "build", "a1");
        n.unworked(HOUR);
        n.call(true, "read", "");
        n.call(false, "read", "");
        n.unworked(HOUR);
        n.call(false, "build", "a1");
        if task {
            n.call(false, "task", "");
        }
        assert_eq!(n.history().pauses, [], "its Task call runs: {task}");
    }

    // One that works an item as the shift's agent.
    let agent = "shifts/night/agents/builder-bb22";
    for (rel, text) in [
        (
            "runtime/agent",
            "parent=night\nitem=bb22\nrole=builder\n".to_owned(),
        ),
        ("runtime/.shift-armed", String::new()),
        (
            "runtime/worker-result",
            format!("host=claude\nsubagent=b2\nsession={SESSION}\n"),
        ),
        (
            "punch-list.md",
            "# Punch List\n\n## Items\n\n- [ ] **2. Two.** <!-- id: bb22 -->\n".to_owned(),
        ),
    ] {
        n.0.file(&format!("{agent}/{rel}"), &text);
    }
    n.call(true, "its-build", "b2");
    n.unworked(HOUR);
    n.call(true, "look", "");
    n.call(false, "look", "");
    assert_eq!(n.history().pauses, []);
    n.call(false, "its-build", "b2");
}

#[test]
fn a_call_whose_end_never_came_does_not_hide_the_time_nobody_worked() {
    let prompt = serde_json::json!({ "hook_event_name": "UserPromptSubmit", "prompt": "go on" });
    let n = Night::new("paused-cut-off", LIST);
    n.prepare();
    n.work();
    // A person cut the turn off, and went on hours later.
    n.call(true, "cut", "");
    n.call(true, "its-own", "a1");
    n.unworked(HOUR);
    n.hook_with("prompt-submit", &prompt);
    n.call(true, "next", "");
    assert_eq!(n.history().pauses.len(), 1);
    n.call(false, "next", "");

    // A message that comes while a call runs does not end it: its own end says it ran.
    n.call(true, "build", "");
    n.hook_with("prompt-submit", &prompt);
    n.unworked(HOUR);
    n.call(false, "build", "");
    assert_eq!(n.history().pauses.len(), 1);

    // The process that made the call is gone.
    let mut gone = crate::support::sleeper();
    let pid = gone.id().to_string();
    let start = nightshift_application::system::process::start_time(&pid);
    gone.kill().expect("it stops");
    gone.wait().expect("it is reaped");
    n.call(true, "crashed", "");
    let call = "shifts/night/runtime/.open-calls/crashed";
    let text = n.text(call);
    let cells: Vec<&str> = text.trim_end_matches('\n').split('\t').collect();
    let of_it = [&cells[..4], &[pid.as_str(), start.as_str()]].concat();
    n.0.file(call, &format!("{}\n", of_it.join("\t")));
    n.unworked(HOUR);
    n.call(true, "after", "");
    assert_eq!(n.history().pauses.len(), 2);
}

#[test]
fn a_shift_that_broke_off_was_paused_since_its_last_work_on_every_surface() {
    let n = Night::new("paused-broke-off", LIST);
    n.prepare();
    n.work();
    n.later(HOUR);
    n.unworked(9 * HOUR);
    n.prepare();
    n.work();
    assert_eq!(
        n.history().pauses.last().map(|p| p.why),
        Some(PauseWhy::BrokeOff)
    );
    n.later(5);
    nine_hours_paused(&n, 1);
}

#[test]
fn what_a_budget_stopped_waits_whole_until_its_owner_opens_it_again_or_files_it_for_good() {
    let list = LIST.replace(
        "- [ ] **3. Three.** <!-- id: cc33 -->\n",
        "- [ ] **3. Three.** <!-- id: cc33 -->\n  - Budget: 1h hard\n",
    );
    let n = Night::new("paused-budget", &list);
    n.prepare();
    n.work();
    n.set_item("- [ ] **2.", "- [x] **2.");
    n.set_item("- [ ] **3.", "- [-] **3.");
    // Item 2 is finished: its receipt and the diagram are written.
    for (record, text) in [
        ("receipts/02-two-bb22.md", "# 2. Two\n\nDone.\n"),
        (
            "receipts/architecture.md",
            "# Architecture\n\nOne module.\n",
        ),
    ] {
        n.0.file(&format!("shifts/night/{record}"), text);
    }
    n.hook("pulse");
    n.hook("clock-out-gate");
    assert_eq!(n.history().open().map(|p| p.why), Some(PauseWhy::Budget));
    n.archive_leaves_it_whole();

    // With nothing open Start changes nothing and says what to do. It needs no host: the shift
    // goes on with the agent that worked it.
    let before = n.text("shifts/night/runtime/usage/marks.tsv");
    let project = n.project();
    let (out, code) = n.ns(&["start-shift", "--project", &project, "--shift", "night"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("raise the Budget line"), "{out}");
    let id = n.id();
    assert_eq!(n.text("shifts/night/runtime/usage/marks.tsv"), before);

    // Opened again, the first tool call works it.
    n.set_item("- [-] **3.", "- [ ] **3.");
    n.prepare();
    n.work();
    assert_eq!(n.id(), id);
    assert!(n.history().open().is_none());

    // Stopped once more, and filed for good by its owner before its session clocked out.
    n.later(HOUR);
    n.stop("not worth it");
    let (out, code) = n.archive(&["--carry-forward"]);
    assert_eq!(code, 0, "{out}");
    assert!(!n.there("shifts/night"));
    let filed = n.text("archive/night/punch-list.md");
    assert!(filed.contains("- [ ] **3. Three.**"), "{filed}");
    assert!(n.text("staging/drafting-table.md").contains("Three"));
    let (run, history) = n.in_app();
    assert_eq!(run.state, ShiftState::Stopped, "filed, and not done");
    assert_eq!(
        history.pauses.last().and_then(|p| p.said.as_deref()),
        Some("not worth it"),
        "{history:?}"
    );
}

#[test]
fn a_title_alone_never_chooses_the_shift_that_goes_on() {
    let n = Night::new("paused-title", LIST);
    n.0.file("shifts/night/STOP", "");
    n.0.file("plans/night/punch-list.md", LIST);
    let project = n.project();
    let start = |by: &str, name: &str| {
        n.ns(&[
            "start-shift",
            "--project",
            &project,
            by,
            name,
            "--host",
            "claude",
        ])
    };
    assert_eq!(n.ns(&["pages", "--project", &project]).1, 0);
    let first = n.records("shifts/night");
    let (out, code) = start("--plan", "night");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("ok shift night-shift-2\n"), "{out}");
    assert_eq!(n.records("shifts/night"), first, "{out}");

    let (out, code) = start("--plan", "night");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("night, night-shift-2"), "{out}");
    let (out, code) = start("--plan", "0011223344556677");
    assert!(code == 0 && out.contains("ok shift night\n"), "{out}");
    let (out, code) = start("--shift", "night-shift-2");
    assert!(
        code == 0 && out.contains("ok shift night-shift-2\n"),
        "{out}"
    );

    // Once it is finished it is not started again, under any name.
    n.0.file(
        "shifts/night/punch-list.md",
        &LIST.replace("- [ ]", "- [x]"),
    );
    n.0.file("shifts/night/runtime/.ended", "shiftId=ab12\n");
    let (out, code) = start("--shift", "night");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("night is finished"), "{out}");
    let (out, code) = start("--plan", "night");
    assert!(
        code == 0 && out.contains("ok shift night-shift-2\n"),
        "{out}"
    );
}

#[test]
fn a_shift_says_when_it_started_and_was_last_worked_on_once_it_was_at_work() {
    let n = Night::new("paused-worked", &LIST.replace("- [x]", "- [ ]"));
    let worked = || shifts::worked(&n.in_app().0).expect("its records read");
    assert_eq!(worked(), shifts::Worked::default(), "nobody started it");

    n.prepare();
    n.work();
    n.stop("lunch");
    let paused = worked();
    assert!(
        paused.started.is_some_and(|at| near(at, epoch_now())),
        "{paused:?}"
    );
    assert!(
        paused.last.is_some_and(|at| near(at, epoch_now())),
        "{paused:?}"
    );

    // An agent that worked on after the shift's own last call is the last at work on it.
    let earlier = epoch_now() - DAY;
    n.0.file(
        "shifts/night/runtime/.shift-pulse",
        &format!("{earlier} {SESSION}\n"),
    );
    n.0.file("shifts/night/runtime/usage/resumes.tsv", "");
    assert_eq!(worked().last, Some(earlier));
    n.0.file(
        "shifts/night/agents/builder-bb22/runtime/.shift-pulse",
        &format!("{} {SESSION}\n", earlier + HOUR),
    );
    assert_eq!(worked().last, Some(earlier + HOUR));
}

#[cfg(unix)]
#[test]
fn the_app_shows_when_a_shift_was_paused_and_when_its_work_went_on() {
    use crate::app_start::{until, App, Person, CLAUDE_COPY, SHIFT};
    use serde_json::Value;

    let person = Person::new("paused-app", &[CLAUDE_COPY]);
    let app = App::opened_from(&person, CLAUDE_COPY);
    let shift = format!("{}/night-work", app.shifts());
    let history = || app.call("GET", &shift, &Value::Null).1["history"].clone();
    // The worker's first tool call, in the conversation it binds.
    let works = || {
        person.f.file(
            &format!("{SHIFT}/runtime/.shift-session"),
            &format!("{SESSION}\n\n\n\nclaude\n"),
        );
        let site = Site::open(&person.f.project, Some("night-work".to_owned())).expect("the site");
        nightshift_application::host::pulse::marks(&site, SESSION, None)
            .expect("the call is recorded");
    };

    assert_eq!(app.start("claude").0, 200);
    works();
    let running = history();
    assert!(running["startedAt"].is_string(), "{running}");
    assert_eq!(running["pauses"], serde_json::json!([]));

    let (status, said) = app.call(
        "POST",
        &format!("{shift}/stop"),
        &serde_json::json!({ "reason": "for tonight" }),
    );
    assert_eq!(status, 200, "{said}");
    let paused = history();
    assert_eq!(paused["pauses"][0]["why"], "owner", "{paused}");
    assert_eq!(paused["pauses"][0]["said"], "for tonight");
    assert_eq!(paused["pauses"][0]["to"], Value::Null);
    assert_eq!(app.call("GET", &shift, &Value::Null).1["state"], "stopped");

    crate::recovery::end_worker_left(&person, SHIFT);
    until("the watchman outlived the stop", || {
        person.watchman().is_none()
    });
    let (status, said) = app.start("claude");
    assert_eq!(status, 200, "{said}");
    works();
    let resumed = history();
    assert_eq!(resumed["pauses"].as_array().map(Vec::len), Some(1));
    assert!(resumed["pauses"][0]["to"].is_string(), "{resumed}");
}

#[test]
fn a_shift_told_to_keep_merged_worktrees_still_does_when_it_goes_on() {
    use nightshift_application::checkout::worktree_cleanup::enabled;
    let n = Night::new("paused-keeps-worktrees", LIST);
    let keep = RULES.replace(
        "\"autoRemoveMergedWorktrees\": true",
        "\"autoRemoveMergedWorktrees\": false",
    );
    assert_ne!(keep, RULES, "the template names the setting");
    n.0.file("rules.json", &keep);
    n.prepare();
    n.work();
    assert_eq!(enabled(&n.site()), Ok(false));
    n.stop("lunch");
    n.hook("clock-out-gate");
    assert_eq!(enabled(&n.site()), Ok(false), "while it is paused");
    n.prepare();
    n.work();
    assert_eq!(enabled(&n.site()), Ok(false), "once it goes on");
}

#[test]
fn a_done_shift_keeps_its_settings_and_findings_until_it_is_filed() {
    let open = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";
    let n = Night::new("done-keeps-settings", open);
    let findings = "shifts/night/runtime/evidence/findings.jsonl";
    n.prepare();
    n.work();
    let policy = n.text("shifts/night/runtime/shift-policy.json");
    assert_ne!(policy, "");
    n.0.file(findings, "{\"id\":\"first\"}\n");
    n.0.file(
        "shifts/night/receipts/architecture.md",
        "# Architecture\n\nOne module.\n",
    );
    let ends = || {
        n.hook("pulse");
        n.hook("clock-out-gate");
        assert!(!n.there("shifts/night/runtime/.shift-armed"), "it ended");
        assert_eq!(n.text("shifts/night/runtime/shift-policy.json"), policy);
        assert_eq!(n.text(findings), "{\"id\":\"first\"}\n");
        assert!(!n.there("archive"), "nothing is filed yet");
    };
    n.set_item("- [ ] **1.", "- [x] **1.");
    ends();

    // More work is added, and the shift ends a second time.
    let list = n.text("shifts/night/punch-list.md");
    n.0.file(
        "shifts/night/punch-list.md",
        &format!("{list}- [ ] **2. Two.** <!-- id: bb22 -->\n"),
    );
    n.prepare();
    n.work();
    n.0.file(
        "shifts/night/receipts/02-two-bb22.md",
        "# 2. Two\n\nDone.\n",
    );
    n.set_item("- [ ] **2.", "- [x] **2.");
    ends();

    let (out, code) = n.archive(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(!n.there("shifts/night"));
    assert_eq!(n.text("archive/night/runtime/shift-policy.json"), policy);
    assert_eq!(
        n.text("archive/night/runtime/evidence/findings.jsonl"),
        "{\"id\":\"first\"}\n"
    );
}

fn paused(name: &str) -> Night {
    let n = Night::new(name, LIST);
    n.prepare();
    n.work();
    n.stop("lunch");
    n
}

#[test]
fn the_owner_marks_an_open_item_of_a_paused_shift_and_takes_it_back() {
    let n = paused("owner-marks-item");
    let (out, code) = n.ns(&["tick", "--already-done", "2"]);
    assert_eq!(code, 0, "{out}");
    let list = n.text("shifts/night/punch-list.md");
    assert!(list.contains("- [ ] **2. Two.**"), "{list}");
    assert!(
        list.contains("Closed as already done by the owner on "),
        "{list}"
    );
    assert!(!list.contains("- [x] **2. Two.**"), "{list}");
    let log = n.text("shifts/night/runtime/shift-log.md");
    assert!(
        log.contains("item 2 closed as already done by the owner"),
        "{log}"
    );
    let (shift, _) = n.in_app();
    let two = shift.items.iter().find(|i| i.id == "bb22").expect("item 2");
    assert!(two.owner_marked);
    assert_eq!(shift.count(nightshift_domain::punch::ItemState::Open), 1);
    let moments = nightshift_application::app::timeline::of(&n.0.project, &shift.id)
        .expect("the timeline")
        .1;
    assert!(
        moments.iter().any(|m| {
            m.kind == nightshift_domain::shift_timeline::Kind::ItemClosed
                && m.item_id.as_deref() == Some("bb22")
        }),
        "{moments:?}"
    );

    let (out, code) = n.ns(&["tick", "--take-back", "2"]);
    assert_eq!(code, 0, "{out}");
    let list = n.text("shifts/night/punch-list.md");
    assert!(
        !list.contains("Closed as already done by the owner"),
        "{list}"
    );
    let log = n.text("shifts/night/runtime/shift-log.md");
    assert!(log.contains("item 2 taken back from already done"), "{log}");
    let (shift, _) = n.in_app();
    let moments = nightshift_application::app::timeline::of(&n.0.project, &shift.id)
        .expect("the timeline")
        .1;
    assert!(
        moments.iter().any(|m| {
            m.kind == nightshift_domain::shift_timeline::Kind::ItemTakenBack
                && m.item_id.as_deref() == Some("bb22")
        }),
        "{moments:?}"
    );

    let (out, code) = n.ns(&["tick", "--already-done", "2"]);
    assert_eq!(code, 0, "{out}");
    let (out, code) = n.ns(&["tick", "--already-done", "3"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        shift_history::state(&n.site()),
        ShiftState::Ended,
        "the last open item marked finishes the shift"
    );
    let (shift, _) = n.in_app();
    assert_eq!(shift.count(nightshift_domain::punch::ItemState::Open), 0);
    assert_eq!(shift.closed(), 2);
    let left = nightshift_application::app::shift_actions::leaves(&n.0.project, &shift)
        .expect("what it leaves");
    assert!(left.as_ref().is_none_or(|l| l.items.is_empty()), "{left:?}");
    let (out, code) = n.archive(&[]);
    assert_eq!(code, 0, "{out}");
    assert!(!n.there("shifts/night"), "{out}");
}

#[test]
fn a_worked_shift_that_was_reset_names_what_it_leaves_open_and_is_archived() {
    let n = paused("archive-after-reset");
    let project = n.0.project.to_string_lossy().into_owned();
    let (out, code) = n.ns(&["reset-shift", "--project", &project, "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let (shift, _) = n.in_app();
    assert_eq!(shift.state, ShiftState::NotArmed);
    assert_eq!(shift.standing(), ShiftState::Stopped);
    let left = nightshift_application::app::shift_actions::leaves(&n.0.project, &shift)
        .expect("its records are read")
        .expect("a shift shown as paused can be archived");
    assert_eq!(left.items.len(), 2, "{left:?}");
    n.stop("over");
    let (out, code) = n.archive(&["--carry-forward"]);
    assert_eq!(code, 0, "{out}");
    assert!(!n.there("shifts/night"), "{out}");
}

#[test]
fn marking_an_item_is_refused_while_the_shift_is_at_work_or_the_item_is_not_the_owners() {
    let n = Night::new("mark-refused", LIST);
    n.prepare();
    n.work();
    let before = n.text("shifts/night/punch-list.md");
    let (out, code) = n.ns(&["tick", "--already-done", "2"]);
    assert_eq!(code, 2, "{out}");
    assert_eq!(n.text("shifts/night/punch-list.md"), before);

    n.stop("lunch");
    let (out, code) = n.ns(&["tick", "--take-back", "2"]);
    assert_eq!(code, 2, "{out}");
    assert_eq!(n.text("shifts/night/punch-list.md"), before);

    let (out, code) = n.ns(&["tick", "--already-done", "1"]);
    assert_eq!(code, 0, "{out}");
    let marked = n.text("shifts/night/punch-list.md");
    n.0.file(
        "shifts/night/punch-list.md",
        &marked.replace(
            "- [ ] **2. Two.** <!-- id: bb22 -->",
            "- [ ] **2. Two.** <!-- id: bb22 -->\n  - Closed as already done on 2026-12-12",
        ),
    );
    let closed = n.text("shifts/night/punch-list.md");
    let (out, code) = n.ns(&["tick", "--take-back", "2"]);
    assert_eq!(code, 2, "{out}");
    assert_eq!(n.text("shifts/night/punch-list.md"), closed);
    let (out, code) = n.ns(&["tick", "2"]);
    assert_eq!(code, 2, "{out}");
    assert_eq!(n.text("shifts/night/punch-list.md"), closed);
}

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "n")
        .env("GIT_AUTHOR_EMAIL", "n@n")
        .env("GIT_COMMITTER_NAME", "n")
        .env("GIT_COMMITTER_EMAIL", "n@n")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn with_worktree(name: &str) -> (Night, std::path::PathBuf, String) {
    let n = paused(name);
    let project = n.0.project.clone();
    git(&project, &["init", "-q"]);
    std::fs::write(project.join("README"), "owner\n").expect("the owner's file");
    git(&project, &["add", "README"]);
    git(&project, &["commit", "-q", "-m", "owner"]);
    let tree = project.parent().expect("the fixture folder").join(format!(
        "{}-wt",
        project.file_name().and_then(|n| n.to_str()).unwrap_or(name)
    ));
    if tree.exists() {
        std::fs::remove_dir_all(&tree).expect("a leftover worktree of an earlier run");
    }
    git(
        &project,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "shift/night",
            &tree.display().to_string(),
        ],
    );
    std::fs::write(tree.join("loose.txt"), "uncommitted\n").expect("uncommitted work");
    n.0.file("runtime/work-mode", "repository\n");
    n.0.file(
        "shifts/night/runtime/shift-worktree",
        &format!(
            "path={}\nbranch=shift/night\nbase={}\ncheckout={}\nshift=night\n",
            tree.display(),
            git(&project, &["rev-parse", "HEAD"]),
            project.display()
        ),
    );
    n.0.file(
        "decisions.md",
        "# Decisions\n\n[night](shifts/night/punch-list.md)\n",
    );
    (n, tree, "shift/night".to_owned())
}

#[test]
fn deleting_a_shift_is_refused_until_its_name_is_typed_and_while_it_is_at_work() {
    let n = Night::new("delete-refused", LIST);
    n.prepare();
    n.work();
    let (out, code) = n.ns(&["delete-shift", "--shift", "night", "--name", "night"]);
    assert_eq!(code, 2, "{out}");
    assert!(n.there("shifts/night"));

    n.stop("lunch");
    let (out, code) = n.ns(&["delete-shift", "--shift", "night", "--name", "other"]);
    assert_eq!(code, 2, "{out}");
    assert!(n.there("shifts/night"));
    let (out, code) = n.ns(&["delete-shift", "--shift", "night"]);
    assert_eq!(code, 1, "{out}");
    assert!(n.there("shifts/night"));
}

#[test]
fn deleting_a_paused_shift_takes_only_what_was_named_and_leaves_no_broken_link() {
    let (n, tree, branch) = with_worktree("delete-named");
    let project = n.0.project.clone();
    // Named as Git and the preview name it.
    let path = crate::support::fixture_path(&tree);
    let (out, code) = n.ns(&["delete-shift", "--shift", "night", "--check"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&path), "{out}");
    assert!(out.contains("loose.txt"), "{out}");
    assert!(out.contains(&branch), "{out}");

    let (out, code) = n.ns(&[
        "delete-shift",
        "--shift",
        "night",
        "--name",
        "night",
        "--worktree",
        &path,
    ]);
    assert_eq!(code, 2, "{out}");
    assert!(tree.is_dir(), "uncommitted work keeps the worktree");
    assert!(n.there("shifts/night"));

    let (out, code) = n.ns(&[
        "delete-shift",
        "--shift",
        "night",
        "--name",
        "night",
        "--worktree",
        &path,
        "--uncommitted",
        &path,
        "--shown-uncommitted",
        &path,
        "--shown-file",
        "other.txt",
    ]);
    assert_eq!(code, 2, "{out}");
    assert!(tree.join("loose.txt").is_file());
    assert!(n.there("shifts/night"));

    let (out, code) = n.ns(&["delete-shift", "--shift", "night", "--name", "night"]);
    assert_eq!(code, 0, "{out}");
    assert!(!n.there("shifts/night"));
    assert!(tree.is_dir(), "unticked worktree stays");
    assert!(
        tree.join("loose.txt").is_file(),
        "unticked uncommitted work stays"
    );
    assert!(
        git(&project, &["branch", "--list", &branch]).contains(&branch),
        "unticked branch stays"
    );
    let decisions = n.text("decisions.md");
    assert!(
        !decisions.contains("shifts/night/punch-list.md"),
        "{decisions}"
    );
    assert!(
        project.join("README").is_file(),
        "the owner's checkout stays"
    );
    assert_ne!(git(&project, &["branch", "--show-current"]), "");
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn ticking_each_delete_box_takes_only_that_thing() {
    let (n, tree, branch) = with_worktree("delete-boxes");
    let project = n.0.project.clone();
    let path = tree.display().to_string();
    let (out, code) = n.ns(&[
        "delete-shift",
        "--shift",
        "night",
        "--name",
        "night",
        "--worktree",
        &path,
        "--uncommitted",
        &path,
        "--shown-uncommitted",
        &path,
        "--shown-file",
        "loose.txt",
        "--branch",
        &branch,
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(!n.there("shifts/night"));
    assert!(!tree.exists(), "the ticked worktree is gone");
    assert!(
        !git(&project, &["branch", "--list", &branch]).contains(&branch),
        "the ticked branch is gone"
    );
    assert!(project.join("README").is_file());
    assert_ne!(git(&project, &["branch", "--show-current"]), "");
}

#[test]
fn ticking_only_uncommitted_work_discards_the_files_shown_and_keeps_the_worktree() {
    let (n, tree, branch) = with_worktree("delete-uncommitted-only");
    let project = n.0.project.clone();
    std::fs::write(tree.join("kept.txt"), "kept\n").expect("the tracked file");
    std::fs::write(tree.join("gone.txt"), "gone\n").expect("the file to delete");
    git(&tree, &["add", "kept.txt", "gone.txt"]);
    git(&tree, &["commit", "-q", "-m", "shift files"]);
    std::fs::write(tree.join("kept.txt"), "changed\n").expect("the modified file");
    std::fs::remove_file(tree.join("gone.txt")).expect("the deleted file");
    std::fs::write(tree.join("staged.txt"), "staged\n").expect("the staged file");
    git(&tree, &["add", "staged.txt"]);
    let path = tree.display().to_string();
    let (out, code) = n.ns(&[
        "delete-shift",
        "--shift",
        "night",
        "--name",
        "night",
        "--uncommitted",
        &path,
        "--shown-uncommitted",
        &path,
        "--shown-file",
        "gone.txt",
        "--shown-file",
        "kept.txt",
        "--shown-file",
        "loose.txt",
        "--shown-file",
        "staged.txt",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(!n.there("shifts/night"));
    assert!(tree.is_dir(), "the worktree stays");
    assert_eq!(git(&tree, &["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(tree.join("kept.txt")).expect("kept"),
        "kept\n"
    );
    assert_eq!(
        std::fs::read_to_string(tree.join("gone.txt")).expect("gone"),
        "gone\n"
    );
    assert!(!tree.join("staged.txt").exists());
    assert!(!tree.join("loose.txt").exists());
    assert!(
        git(&project, &["branch", "--list", &branch]).contains(&branch),
        "the branch stays"
    );
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn a_file_that_appeared_after_the_window_refuses_the_whole_delete() {
    let (n, tree, branch) = with_worktree("delete-appeared");
    let project = n.0.project.clone();
    let path = tree.display().to_string();
    std::fs::write(tree.join("later.txt"), "later\n").expect("the file that appeared");
    let (out, code) = n.ns(&[
        "delete-shift",
        "--shift",
        "night",
        "--name",
        "night",
        "--uncommitted",
        &path,
        "--shown-uncommitted",
        &path,
        "--shown-file",
        "loose.txt",
    ]);
    assert_eq!(code, 2, "{out}");
    assert!(n.there("shifts/night"));
    assert!(tree.join("loose.txt").is_file());
    assert!(tree.join("later.txt").is_file());
    assert!(
        git(&project, &["branch", "--list", &branch]).contains(&branch),
        "the branch stays"
    );
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn a_foreign_worktree_or_branch_is_refused_and_merged_work_stays() {
    let (n, tree, branch) = with_worktree("delete-foreign");
    let project = n.0.project.clone();
    let current = git(&project, &["branch", "--show-current"]);
    git(&tree, &["add", "loose.txt"]);
    git(&tree, &["commit", "-q", "-m", "shift work"]);
    git(&project, &["merge", "-q", &branch]);
    let (out, code) = n.ns(&[
        "delete-shift",
        "--shift",
        "night",
        "--name",
        "night",
        "--worktree",
        "/tmp/not-this-shift",
    ]);
    assert_eq!(code, 2, "{out}");
    assert!(n.there("shifts/night"));
    let (out, code) = n.ns(&[
        "delete-shift",
        "--shift",
        "night",
        "--name",
        "night",
        "--branch",
        &current,
    ]);
    assert_eq!(code, 2, "{out}");
    assert!(n.there("shifts/night"));

    let path = tree.display().to_string();
    let (out, code) = n.ns(&[
        "delete-shift",
        "--shift",
        "night",
        "--name",
        "night",
        "--worktree",
        &path,
        "--branch",
        &branch,
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        git(&project, &["log", "--oneline"]).contains("shift work"),
        "merged work stays in the branch it was merged into"
    );
    assert_eq!(git(&project, &["branch", "--show-current"]), current);
}

fn resume(n: &Night) {
    n.prepare();
    n.work();
}

#[test]
fn deleting_a_paused_shift_drops_climbing_links_from_drafts_and_decisions() {
    let n = paused("delete-climbing-links");
    n.0.file(
        "staging/drafts/later-dd44.md",
        "---\nkind: draft\nstatus: planned\nfrom: [night](../../shifts/night/punch-list.md)\nplan: [night](../../shifts/night/punch-list.md)\ncreated: 2026-12-01 01:00:00\n---\n# Later\n\nFrom the shift.\n",
    );
    n.0.file(
        "inbox/decisions/keep-ab12.md",
        "---\nkind: decision\nshift: night\nstatus: open\ncreated: 2026-12-11 01:00\n---\n# Keep?\n\n[night](../../shifts/night/punch-list.md)\n",
    );
    let code_words = "Call handlers[0]() twice. [old]()";
    n.0.file("inbox/note.md", code_words);
    let source = "[night](../../shifts/night/punch-list.md)\n";
    n.0.file("worktrees/other/README.md", source);
    git(
        &n.0.project.join(".nightshift/worktrees/other"),
        &["init", "-q"],
    );
    let (out, code) = n.ns(&["delete-shift", "--shift", "night", "--name", "night"]);
    assert_eq!(code, 0, "{out}");
    assert!(!n.there("shifts/night"));
    let draft = n.text("staging/drafts/later-dd44.md");
    assert!(!draft.contains("shifts/night"), "{draft}");
    let decision = n.text("inbox/decisions/keep-ab12.md");
    assert!(!decision.contains("shifts/night"), "{decision}");
    assert_eq!(n.text("inbox/note.md"), code_words);
    assert_eq!(n.text("worktrees/other/README.md"), source);
}

#[test]
fn a_marked_item_is_not_handed_to_an_agent_after_the_shift_goes_on() {
    let n = paused("marked-not-started");
    let (out, code) = n.ns(&["tick", "--already-done", "2"]);
    assert_eq!(code, 0, "{out}");
    resume(&n);
    let (out, code) = n.ns(&["start-agent", "--project", &n.project(), "--item", "bb22"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("was closed without being worked"), "{out}");
}

#[test]
fn a_marked_competition_is_not_started_after_the_shift_goes_on() {
    let list = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n\
- [x] **1. One.** <!-- id: aa11 -->\n\
- [ ] **2. Two.** <!-- id: bb22 -->\n\
  - Candidates: 2\n\
    - quick\n\
    - quick\n\
- [ ] **3. Three.** <!-- id: cc33 -->\n";
    let n = Night::new("marked-competition", list);
    n.prepare();
    n.work();
    n.stop("lunch");
    let (out, code) = n.ns(&["tick", "--already-done", "2"]);
    assert_eq!(code, 0, "{out}");
    resume(&n);
    let (out, code) = n.ns(&["competition", "start", "--item", "bb22"]);
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("was closed without being worked"), "{out}");
}

#[test]
fn a_revision_for_now_goes_before_the_first_item_still_to_do() {
    let n = paused("revision-before-open-work");
    let (out, code) = n.ns(&["tick", "--already-done", "2"]);
    assert_eq!(code, 0, "{out}");
    resume(&n);
    let (out, code) = n.ns(&[
        "review",
        "send-back",
        "--shift",
        "night",
        "--item",
        "aa11",
        "--reason",
        "again",
        "--to",
        "now",
    ]);
    assert_eq!(code, 0, "{out}");
    let list = n.text("shifts/night/punch-list.md");
    let two = list.find("bb22").expect("item 2");
    let three = list.find("cc33").expect("item 3");
    let revision = list
        .match_indices("<!-- id: ")
        .map(|(at, _)| at)
        .find(|at| {
            let id = &list[at + 9..];
            !id.starts_with("aa11") && !id.starts_with("bb22") && !id.starts_with("cc33")
        })
        .expect("the revision");
    assert!(two < revision && revision < three, "{list}");
}

#[test]
fn preview_says_a_branch_is_merged_when_another_branch_holds_it() {
    let (n, tree, branch) = with_worktree("delete-merged-elsewhere");
    let project = n.0.project.clone();
    let current = git(&project, &["branch", "--show-current"]);
    git(&project, &["checkout", "-q", "-b", "other"]);
    git(&project, &["checkout", "-q", &current]);
    git(&tree, &["add", "loose.txt"]);
    git(&tree, &["commit", "-q", "-m", "shift work"]);
    git(&project, &["merge", "-q", &branch]);
    git(&project, &["checkout", "-q", "other"]);
    let (out, code) = n.ns(&["delete-shift", "--shift", "night", "--check"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!("branch {branch} merged into {current}")),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(&tree);
}

#[test]
fn a_mark_is_refused_when_the_shift_log_cannot_be_written() {
    let n = paused("mark-log-unwritable");
    let log =
        n.0.project
            .join(".nightshift/shifts/night/runtime/shift-log.md");
    let _ = fs::remove_file(&log);
    fs::create_dir(&log).expect("the log path is a folder");
    let (out, code) = n.ns(&["tick", "--already-done", "2"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("the shift log was not written"), "{out}");
    assert!(!out.contains("marked "), "{out}");
}
