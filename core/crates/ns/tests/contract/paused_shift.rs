//! A shift that leaves its work with items still to do is paused: its folder stays whole, whatever
//! is asked of Archive, until its owner files it for good; it goes on in place, under the same id;
//! and its history says when it was paused, why, and when its work went on.

use std::fs;
use std::process::Command;

use nightshift_application::app::shifts;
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

    crate::recovery::end_worker(&person, SHIFT);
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
