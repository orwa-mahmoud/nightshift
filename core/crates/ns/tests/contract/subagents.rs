//! A subagent of the coordinator's own session works an item as its agent: `ns start-agent
//! --subagent` records it as one, it is at work while its transcript is, and the subagent-stop
//! hook ends it at the moment it stopped, out of usage when its last API error says so.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::leaving::Why;
use nightshift_domain::shift_timeline::Kind;
use nightshift_infra::agents;
use nightshift_infra::site::Site;

use crate::support::{execute, Fixture};

const WEEKLY_LIMIT: &str = "You've hit your weekly limit · resets 9am (Asia/Dubai)";

/// The coordinator's session transcript, with a subagent transcript for each id beside it that
/// began at `began` and holds `last` as its latest entry.
fn session(f: &Fixture, agents: &[(&str, &str, serde_json::Value)]) -> PathBuf {
    let dir = f.project.join(".home/.claude/projects/night");
    let transcript = dir.join("s1.jsonl");
    std::fs::create_dir_all(dir.join("s1/subagents")).expect("a folder");
    std::fs::write(&transcript, "{\"type\":\"user\"}\n").expect("the transcript");
    for (id, began, last) in agents {
        let first = serde_json::json!({ "type": "user", "timestamp": began, "message": { "role": "user", "content": "Work item one." } });
        std::fs::write(
            dir.join(format!("s1/subagents/agent-{id}.jsonl")),
            format!("{first}\n{last}\n"),
        )
        .expect("a subagent transcript");
    }
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!("s1\n{}\n\n\nclaude\n", transcript.display()),
    );
    transcript
}

fn stop(f: &Fixture, agent: &str, transcript: &Path) {
    let payload = serde_json::json!({
        "session_id": "s1",
        "hook_event_name": "SubagentStop",
        "cwd": f.project,
        "agent_id": agent,
        "agent_type": "general-purpose",
        "agent_transcript_path": transcript.parent().expect("a folder").join(format!("s1/subagents/agent-{agent}.jsonl")),
        "last_assistant_message": "Done.",
    });
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["hook", "claude", "subagent-stop"])
        .current_dir(&f.project)
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env("CLAUDE_PROJECT_DIR", &f.project)
        .env("NIGHTSHIFT_SHIFT", "night")
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("NIGHTSHIFT_REVIVAL")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CURSOR_PROJECT_DIR");
    let (out, err, code) = execute(command, Some(payload.to_string().as_bytes()));
    assert_eq!(code, 0, "{out}{err}");
}

#[test]
fn a_declared_subagent_is_the_items_agent_until_it_stops_and_one_out_of_usage_leaves_it() {
    let f = crate::competition::shift(
        "subagents",
        "- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n",
    );
    let working = serde_json::json!({ "type": "assistant", "timestamp": "2026-12-18T05:01:00.000Z", "message": { "role": "assistant", "stop_reason": "tool_use", "content": [{ "type": "tool_use", "name": "Bash" }] } });
    let spent = serde_json::json!({ "type": "assistant", "timestamp": "2026-12-18T05:02:00.000Z", "isApiErrorMessage": true, "message": { "role": "assistant", "content": [{ "type": "text", "text": WEEKLY_LIMIT }] } });
    let transcript = session(
        &f,
        &[
            ("a1b2c3", "2026-12-18T05:00:00.000Z", working),
            ("d4e5f6", "2026-12-18T05:00:30.000Z", spent),
        ],
    );
    for (item, agent) in [("aa11", "a1b2c3"), ("bb22", "d4e5f6")] {
        let (out, err, code) = crate::competition::ns_with(
            &f,
            &[
                "start-agent",
                "--item",
                item,
                "--host",
                "claude",
                "--model",
                "claude-opus-5-5",
                "--subagent",
                agent,
            ],
            &[],
        );
        assert_eq!(code, 0, "{out}{err}");
        assert!(
            out.contains(&format!(
                "ok subagent {agent} works night-builder-{item} in "
            )),
            "{out}"
        );
    }
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let began = agents::worker_result(&site, "night-builder-aa11", "started").expect("began");
    assert_eq!(
        nightshift_domain::scheduled::parse_stamp(&began),
        Some(1_797_570_000),
        "it began when its transcript did: {began}"
    );
    assert!(agents::running(&site, "night-builder-aa11"), "at work");
    let log =
        || std::fs::read_to_string(site.path("shift-log").expect("its path")).expect("the log");
    assert!(log()
        .contains("helper night-builder-aa11 started on item aa11 (subagent a1b2c3, worktree "));

    stop(&f, "a1b2c3", &transcript);
    stop(&f, "d4e5f6", &transcript);
    assert!(!agents::running(&site, "night-builder-aa11"), "ended");
    assert_eq!(
        agents::worker_result(&site, "night-builder-aa11", "exit").as_deref(),
        Some("0")
    );
    assert!(log().contains("helper night-builder-aa11 clocked out: its subagent finished"));
    assert!(log().contains(&format!(
        "helper night-builder-bb22 left item bb22: out of usage · “{WEEKLY_LIMIT}”"
    )));
    stop(&f, "d4e5f6", &transcript);
    assert_eq!(log().matches("left item bb22").count(), 1, "told once");

    let timeline = nightshift_application::app::timeline::counted(&f.project, "night")
        .expect("the timeline reads");
    let ends: Vec<_> = timeline
        .moments
        .iter()
        .filter(|m| m.kind == Kind::AgentEnded)
        .map(|m| (m.item_id.as_deref().unwrap_or_default(), m.left))
        .collect();
    assert_eq!(ends, [("aa11", None), ("bb22", Some(Why::OutOfUsage))]);
    assert!(
        timeline
            .seats
            .iter()
            .filter(|s| s.role.is_some())
            .all(|s| s.subagent && s.host == "claude" && s.model == "claude-opus-5-5"),
        "{:#?}",
        timeline.seats
    );
}
