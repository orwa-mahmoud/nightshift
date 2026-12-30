//! What a subagent that works an item spent, when and on what, reaches its agent's run and its
//! item's receipt from its own transcript, once, and never the session that started it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_application::crew::agents;
use nightshift_application::host::allowance;
use nightshift_application::host::usage;
use nightshift_application::project::site::Site;
use nightshift_application::shift::events;
use nightshift_application::system::clock::epoch_now;
use nightshift_domain::allowance::Observation;
use nightshift_domain::events::Kind;
use nightshift_domain::receipt_sessions::session_data;
use nightshift_domain::session_words::extra;
use nightshift_domain::usage::field;
use serde_json::{json, Value};

use crate::competition::{ns_with, shift};
use crate::support::{execute, Fixture};

const ITEMS: &str = "- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n- [ ] **3. Three.** <!-- id: cc33 -->\n";
const DIMENSIONS: [(&str, &str); 4] = [
    ("input", "input_tokens"),
    ("cache_write", "cache_creation_input_tokens"),
    ("cache_read", "cache_read_input_tokens"),
    ("output", "output_tokens"),
];

struct Night {
    f: Fixture,
    dir: PathBuf,
}

/// A transcript's time, as Claude Code stamps its lines.
fn stamp(at: i64) -> String {
    nightshift_domain::calendar::utc_text(at).replace('Z', ".120Z")
}

fn asked(at: i64, words: &str) -> Value {
    json!({ "type": "user", "isSidechain": true, "timestamp": stamp(at), "message": { "role": "user", "content": words } })
}

/// One reply, over the lines Claude Code writes for it: each repeats the whole usage.
fn reply(at: i64, request: &str, spent: [u64; 4], last: bool) -> Vec<Value> {
    let [input, cache_write, cache_read, output] = spent;
    let line = |content: Value| {
        json!({ "type": "assistant", "isSidechain": true, "requestId": request, "timestamp": stamp(at), "effort": "medium", "message": {
            "model": "claude-opus-5-5", "id": format!("msg_{request}"), "type": "message", "role": "assistant", "content": [content],
            "stop_reason": if last { "end_turn" } else { "tool_use" },
            "usage": { "input_tokens": input, "cache_creation_input_tokens": cache_write, "cache_read_input_tokens": cache_read, "output_tokens": output },
        } })
    };
    vec![
        line(json!({ "type": "thinking", "thinking": "" })),
        line(if last {
            json!({ "type": "text", "text": "Done." })
        } else {
            json!({ "type": "tool_use", "id": format!("toolu_{request}"), "name": "Bash", "input": {} })
        }),
    ]
}

fn refused(at: i64) -> Value {
    json!({ "type": "assistant", "isSidechain": true, "timestamp": stamp(at), "isApiErrorMessage": true, "error": "server_error", "message": {
        "id": "00000000-0000-4000-8000-000000000000", "model": "<synthetic>", "role": "assistant", "stop_reason": "stop_sequence",
        "usage": { "input_tokens": 0, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0, "output_tokens": 0 },
        "content": [{ "type": "text", "text": "API Error: 500 Internal server error" }],
    } })
}

/// Add `lines` to the transcript `file`.
fn write(file: &Path, lines: &[Value]) {
    let mut text = std::fs::read_to_string(file).unwrap_or_default();
    for line in lines {
        text.push_str(&line.to_string());
        text.push('\n');
    }
    std::fs::write(file, text).expect("a transcript");
}

impl Night {
    /// A shift whose conversation `s1` has made one tool call, so its usage is counted from there.
    fn new(name: &str) -> Self {
        let f = shift(name, ITEMS);
        let dir = f.project.join(".home/.claude/projects/night");
        std::fs::create_dir_all(dir.join("s1/subagents")).expect("a folder");
        let night = Self { f, dir };
        night.f.file(
            "shifts/night/runtime/.shift-session",
            &format!("s1\n{}\n\n\nclaude\n", night.session().display()),
        );
        write(&night.session(), &[asked(epoch_now() - 900, "Start.")]);
        night.pulse("", "c0");
        night
    }

    fn session(&self) -> PathBuf {
        self.dir.join("s1.jsonl")
    }

    fn transcript(&self, id: &str) -> PathBuf {
        self.dir.join(format!("s1/subagents/agent-{id}.jsonl"))
    }

    fn hook(&self, hook: &str, payload: &Value) -> String {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(["hook", "claude", hook])
            .current_dir(&self.f.project)
            .env("HOME", self.f.project.join(".home"))
            .env("XDG_CONFIG_HOME", self.f.project.join(".home/.config"))
            .env("CLAUDE_PROJECT_DIR", &self.f.project)
            .env(
                "NIGHTSHIFT_PLUGIN_ROOT",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
            );
        for name in [
            "NIGHTSHIFT_SHIFT",
            "NIGHTSHIFT_REVIVAL",
            "CODEX_PROJECT_DIR",
            "CURSOR_PROJECT_DIR",
        ] {
            command.env_remove(name);
        }
        let (out, err, code) = execute(command, Some(payload.to_string().as_bytes()));
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        out
    }

    /// The hook after a shell command, as it fires for the session (`agent` empty) or a subagent.
    fn pulse(&self, agent: &str, call: &str) -> String {
        let mut payload = json!({
            "session_id": "s1", "transcript_path": self.session(), "cwd": self.f.project,
            "hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_use_id": call,
            "tool_input": { "command": format!("make {call}") }, "tool_response": { "stdout": "ok" },
        });
        if !agent.is_empty() {
            payload["agent_id"] = agent.into();
            payload["agent_type"] = "general-purpose".into();
        }
        self.hook("pulse", &payload)
    }

    fn stop(&self, agent: &str) {
        self.hook(
            "subagent-stop",
            &json!({
                "session_id": "s1", "transcript_path": self.session(), "cwd": self.f.project,
                "hook_event_name": "SubagentStop", "agent_id": agent, "agent_type": "general-purpose",
                "agent_transcript_path": self.transcript(agent),
            }),
        );
    }

    fn declare(&self, item: &str, agent: &str) -> String {
        let args = [
            "start-agent",
            "--item",
            item,
            "--host",
            "claude",
            "--model",
            "opus",
            "--subagent",
            agent,
        ];
        let (out, err, code) = ns_with(&self.f, &args, &[]);
        assert_eq!(code, 0, "{out}{err}");
        out
    }

    fn site(&self) -> Site {
        Site::open(&self.f.project, Some("night".to_owned())).expect("the site opens")
    }

    /// The sessions the receipts hold of the agent of `item`, each a line of its data.
    fn rows(&self, item: &str) -> Vec<String> {
        let dir = self.site().path("receipts").expect("its path");
        let of_the_agent = format!(" shift=night-builder-{item}");
        let mut rows = Vec::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let text = std::fs::read_to_string(entry.path()).expect("a receipt");
            rows.extend(
                session_data(&text)
                    .lines()
                    .filter(|l| l.contains(&of_the_agent))
                    .map(str::to_owned),
            );
        }
        rows
    }
}

/// What the replies of a transcript spent, each response once.
fn truth(transcript: &Path) -> [u64; 4] {
    let mut seen = HashSet::new();
    let mut sum = [0; 4];
    let text = std::fs::read_to_string(transcript).expect("a transcript");
    for line in text.lines() {
        let v: Value = serde_json::from_str(line).expect("JSON");
        let usage = &v["message"]["usage"];
        if usage.is_null() || !seen.insert(v["message"]["id"].to_string()) {
            continue;
        }
        for (sum, (_, key)) in sum.iter_mut().zip(DIMENSIONS) {
            *sum += usage[key].as_u64().expect("a count");
        }
    }
    sum
}

fn fields(text: &str) -> [u64; 4] {
    DIMENSIONS.map(|(name, _)| {
        field(text, name)
            .and_then(|v| v.parse().ok())
            .unwrap_or_default()
    })
}

/// A row's start, end, working seconds and tokens.
fn row(line: &str) -> ([i64; 3], [u64; 4]) {
    let cells: Vec<&str> = line.split(' ').collect();
    let whole = |n: usize| cells[n].parse().unwrap_or_else(|_| panic!("{line}"));
    let tokens = |text: &str| text.parse().unwrap_or_else(|_| panic!("{line}"));
    (
        [whole(1), whole(2), whole(3)],
        [
            tokens(cells[4]),
            tokens(extra(line, "cw")),
            tokens(extra(line, "cr")),
            tokens(cells[5]),
        ],
    )
}

#[test]
fn subagents_at_once_are_each_charged_to_their_own_item_and_once() {
    let n = Night::new("subagent-figures");
    let t0 = epoch_now() - 600;
    let (one, two) = (n.transcript("a1"), n.transcript("b2"));
    write(&one, &[asked(t0, "Work item one.")]);
    write(&one, &reply(t0 + 10, "r1", [3, 5_000, 40_000, 700], false));
    write(&two, &[asked(t0 + 5, "Work item two.")]);
    write(&two, &reply(t0 + 20, "r2", [2, 6_000, 10_000, 300], false));
    write(
        &n.session(),
        &reply(t0 + 2, "r0", [9, 1_000, 2_000, 90], false),
    );
    // The session reads them before it has said what they are for.
    n.pulse("", "c1");
    n.declare("aa11", "a1");
    n.declare("bb22", "b2");
    assert!(n.declare("aa11", "a1").contains("already done"));

    n.pulse("a1", "c2");
    n.pulse("b2", "c3");
    let site = n.site();
    let (builder, other) = (
        site.for_shift("night-builder-aa11"),
        site.for_shift("night-builder-bb22"),
    );
    n.pulse("", "c4");
    assert_eq!(
        usage::active(&site).as_deref(),
        Some("3. Three."),
        "the session works the item nobody else has"
    );
    let live = usage::total(&builder).expect("a reading while it works");
    assert_eq!(fields(&live), truth(&one));
    assert_eq!(
        fields(&usage::total(&other).expect("a reading")),
        truth(&two)
    );

    write(&one, &reply(t0 + 100, "r3", [1, 900, 45_000, 2_000], true));
    write(&two, &[refused(t0 + 60)]);
    n.stop("a1");
    n.stop("b2");
    n.stop("a1");
    n.pulse("", "c5");

    let rows = n.rows("aa11");
    assert_eq!(rows.len(), 1, "{rows:#?}");
    assert_eq!(row(&rows[0]), ([t0, t0 + 100, 100], truth(&one)));
    assert_eq!(extra(&rows[0], "host"), "claude/claude-opus-5-5");
    assert_eq!(extra(&rows[0], "effort"), "medium");
    let timeline = nightshift_application::app::timeline::counted(&n.f.project, "night")
        .expect("the timeline reads");
    let seats: Vec<_> = timeline
        .seats
        .iter()
        .filter(|s| s.item_id == "aa11" && s.role.is_some())
        .map(|s| (s.from, s.to, s.model.as_str(), s.subagent))
        .collect();
    assert!(
        seats.contains(&(t0, Some(t0 + 100), "claude-opus-5-5", true)),
        "{seats:?}"
    );
    let runs = nightshift_application::app::shifts::all(&n.f.project).expect("the runs read");
    let page = runs
        .iter()
        .find(|r| r.live_name == "night-builder-aa11")
        .expect("the agent's run");
    assert_eq!(
        [
            page.tokens.input,
            page.tokens.cache_write,
            page.tokens.cache_read,
            page.tokens.output
        ],
        truth(&one)
    );
    assert_eq!(page.working_seconds, 100);
    let failed = n.rows("bb22");
    assert_eq!(failed.len(), 1, "{failed:#?}");
    assert_eq!(row(&failed[0]), ([t0 + 5, t0 + 60, 55], truth(&two)));
    assert_eq!(extra(&failed[0], "host"), "claude/claude-opus-5-5");
    let exit = |agent: &str| agents::worker_result(&site, agent, "exit");
    assert_eq!(exit("night-builder-aa11").as_deref(), Some("0"));
    assert_eq!(exit("night-builder-bb22").as_deref(), Some("1"));

    // The session keeps what it spent itself.
    assert_eq!(
        fields(&usage::total(&site).expect("a total")),
        truth(&n.session())
    );

    // Each run holds its own commands, and the subagent draws on its session's allowance.
    let ran = |run: &Site| -> Vec<String> {
        events::read(run)
            .events
            .into_iter()
            .filter(|e| e.kind == Kind::Command)
            .map(|e| e.reason)
            .collect()
    };
    assert_eq!(ran(&builder), ["make c2"]);
    assert_eq!(ran(&other), ["make c3"]);
    assert_eq!(ran(&site), ["make c0", "make c1", "make c4", "make c5"]);
    let draws: Vec<Observation> = allowance::read(&builder);
    assert!(!draws.is_empty() && draws.iter().all(|o| o.worker == "s1"));
    assert_eq!(
        agents::worker_result(&site, "night-builder-aa11", "session").as_deref(),
        Some("s1")
    );
}

#[test]
fn a_subagent_resumed_with_a_message_goes_on_for_its_item_without_the_pause() {
    let n = Night::new("subagent-message");
    let t0 = epoch_now() - 800;
    let one = n.transcript("a1");
    write(&one, &[asked(t0, "Work item one.")]);
    n.declare("aa11", "a1");
    write(&one, &reply(t0 + 50, "r1", [3, 5_000, 40_000, 700], true));
    n.stop("a1");
    let before = truth(&one);

    write(&one, &[asked(t0 + 400, "One more thing.")]);
    write(&one, &reply(t0 + 420, "r2", [1, 100, 46_000, 30], false));
    n.pulse("a1", "c1");
    let site = n.site();
    let log = std::fs::read_to_string(site.path("shift-log").expect("its path")).expect("the log");
    assert!(
        log.contains("Builder of item aa11 resumed (subagent a1, "),
        "{log}"
    );
    assert!(agents::running(&site, "night-builder-aa11"));
    write(&one, &reply(t0 + 450, "r3", [1, 200, 47_000, 40], true));
    n.stop("a1");
    n.pulse("", "c2");

    let rows = n.rows("aa11");
    let [first, second] = rows.as_slice() else {
        panic!("{rows:#?}")
    };
    assert_eq!(row(first), ([t0, t0 + 50, 50], before));
    let (clock, again) = row(second);
    assert_eq!(clock, [t0 + 400, t0 + 450, 50]);
    let all: Vec<u64> = before.iter().zip(again).map(|(a, b)| a + b).collect();
    assert_eq!(all, truth(&one));
    assert_eq!(
        fields(&usage::total(&site).unwrap_or_default()),
        [0; 4],
        "nothing of it is the session's"
    );
}

#[test]
fn a_subagent_whose_session_ended_first_is_counted_to_its_last_line() {
    let n = Night::new("subagent-session-over");
    let t0 = epoch_now() - 600;
    let one = n.transcript("a1");
    write(&one, &[asked(t0, "Work item one.")]);
    write(&one, &reply(t0 + 30, "r1", [3, 5_000, 40_000, 700], false));
    n.declare("aa11", "a1");
    n.hook(
        "session-end",
        &json!({ "session_id": "s1", "transcript_path": n.session(), "cwd": n.f.project, "hook_event_name": "SessionEnd", "reason": "other" }),
    );
    let site = n.site();
    assert!(!agents::running(&site, "night-builder-aa11"));
    let rows = n.rows("aa11");
    assert_eq!(rows.len(), 1, "{rows:#?}");
    assert_eq!(row(&rows[0]), ([t0, t0 + 30, 30], truth(&one)));
    let log = std::fs::read_to_string(site.path("shift-log").expect("its path")).expect("the log");
    assert!(log.contains("Builder of item aa11 left: crashed"), "{log}");

    // A shift revived in a conversation of its own hands the item to a new subagent.
    n.f.file("shifts/night/runtime/.shift-session", "s2\n\n\n\nclaude\n");
    assert!(n
        .declare("aa11", "c3")
        .contains("ok subagent c3 is the Builder of item aa11"));
}

#[test]
fn a_subagent_stopped_with_the_shift_keeps_its_figures() {
    let n = Night::new("subagent-shift-stopped");
    let t0 = epoch_now() - 600;
    let one = n.transcript("a1");
    write(&one, &[asked(t0, "Work item one.")]);
    write(&one, &reply(t0 + 30, "r1", [3, 5_000, 40_000, 700], false));
    n.declare("aa11", "a1");
    let (out, err, code) = ns_with(&n.f, &["stop-shift"], &[]);
    assert_eq!(code, 0, "{out}{err}");
    crate::support::wait_stop_settled(&n.f.project);
    let rows = n.rows("aa11");
    assert_eq!(rows.len(), 1, "{rows:#?}");
    assert_eq!(row(&rows[0]).1, truth(&one));
}

#[test]
fn the_agents_of_a_workflow_are_read_with_the_other_subagents() {
    let n = Night::new("subagent-workflow");
    let one = n.transcript("a1");
    write(&one, &[asked(1, "Work.")]);
    let folder = one.parent().expect("the subagents folder");
    let run = folder.join("workflows/wf_1");
    std::fs::create_dir_all(&run).expect("the folder of the run");
    std::fs::write(run.join("agent-b2.jsonl"), "{}\n").expect("written");
    std::fs::write(run.join("journal.jsonl"), "{}\n").expect("written");
    let transcript = folder
        .parent()
        .expect("the session")
        .with_extension("jsonl");
    assert_eq!(
        usage::subagents(&transcript),
        [one, run.join("agent-b2.jsonl")]
    );
}
