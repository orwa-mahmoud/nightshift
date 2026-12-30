//! The agents that work on a shift and that Nightshift did not start: one a command asks, one a
//! script leaves in the background, and a subagent of the shift's conversation each get a record.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use nightshift_application::project::site::Site;
use nightshift_application::system::{clock, process};
use nightshift_domain::helpers::{Ended, Helper, Noticed};
use serde_json::{json, Value};

use crate::support::{native_hook, run, Fixture, HookCall};

/// A shift at work in the conversation `s1`, whose process is `session` when it has one.
fn at_work(name: &str, session: Option<u32>) -> Fixture {
    nightshift_application::connect(nightshift_infra::adapters());
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — Night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Two.** <!-- id: bb22 -->\n",
    );
    f.file("shifts/night/runtime/.shift-armed", "");
    let (pid, start) = session.map_or_default(|pid| {
        let pid = pid.to_string();
        (pid.clone(), process::start_time(&pid))
    });
    let transcript = f.project.join("talk.jsonl");
    std::fs::write(&transcript, "").expect("a transcript");
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!("s1\n{}\n{pid}\n{start}\nclaude\n", transcript.display()),
    );
    f
}

fn helpers(f: &Fixture) -> Vec<Helper> {
    let site = Site::open(&f.project, Some("night".into())).expect("the shift opens");
    nightshift_application::crew::helpers::all(&site).expect("the records read")
}

/// Those a command asked: the programs beside this test may run below the same host.
fn commands(f: &Fixture) -> Vec<Helper> {
    let mut found = helpers(f);
    found.retain(|helper| helper.noticed == Noticed::Command);
    found
}

/// One look for the agents at work, as the watchman takes it.
fn look(f: &Fixture) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["computer-use-sample", "--shift", "night", "--project"])
        .arg(&f.project);
    let (out, err, code) = run(command, f, None);
    assert_eq!(code, 0, "{out}{err}");
}

/// The hook `hook` of the shell call `id` that runs `command`, with what else its payload says.
fn call(f: &Fixture, hook: &str, id: &str, command: &str, more: &Value) {
    let mut payload = json!({
        "session_id": "s1", "tool_name": "Bash", "tool_use_id": id,
        "cwd": f.project, "tool_input": { "command": command },
    });
    for (key, value) in more.as_object().expect("an object") {
        payload[key] = value.clone();
    }
    let (out, err, code) = native_hook(
        f,
        &HookCall {
            host: "claude",
            hook,
            payload: &payload.to_string(),
            env: &|project| vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())],
        },
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("BLOCKED"), "{out}");
}

fn begins(f: &Fixture, id: &str, command: &str) {
    call(f, "hardhat", id, command, &json!({}));
}

fn ends(f: &Fixture, id: &str, command: &str, output: &str) {
    let answer = json!({
        "hook_event_name": "PostToolUse",
        "tool_response": { "stdout": output, "stderr": "", "interrupted": false },
    });
    call(f, "pulse", id, command, &answer);
}

#[test]
fn an_agent_a_command_asks_is_on_record_from_the_commands_start_to_its_end() {
    let f = at_work("helpers-command", None);
    let ask = "cd app && codex exec -m gpt-5.6 'Is bb22 safe?'";
    begins(&f, "toolu_1", ask);
    let [one] = &commands(&f)[..] else {
        panic!("one helper: {:?}", helpers(&f));
    };
    assert_eq!(
        (one.noticed, &*one.host, one.model.as_deref(), one.to),
        (Noticed::Command, "codex", Some("gpt-5.6"), None)
    );
    assert_eq!(one.task.as_deref(), Some("Is bb22 safe?"));
    assert_eq!(one.item.as_deref(), Some("bb22"));
    ends(&f, "toolu_1", ask, "Yes.\ntokens used\n1,204\n");
    // One that fails says so, and one that names no item stays without.
    begins(&f, "toolu_2", "claude -p hello");
    call(
        &f,
        "pulse",
        "toolu_2",
        "claude -p hello",
        &json!({ "hook_event_name": "PostToolUseFailure", "error": "Exit code 1\nno", "is_interrupt": false }),
    );
    begins(&f, "toolu_3", "echo 'codex exec hi'");
    ends(&f, "toolu_3", "echo 'codex exec hi'", "codex exec hi");
    let all = commands(&f);
    let told: Vec<_> = all
        .iter()
        .map(|h| (&*h.host, h.ended, h.tokens, h.item.as_deref()))
        .collect();
    assert_eq!(
        told,
        [
            ("codex", Some(Ended::Finished), Some(1_204), Some("bb22")),
            ("claude", Some(Ended::Failed), None, None),
        ]
    );
    assert!(all.iter().all(|h| h.to.is_some()));
}

#[cfg(unix)]
#[test]
fn an_agent_a_script_left_running_is_noticed_until_it_is_gone_and_a_persons_own_is_not() {
    let place = std::env::temp_dir().join(format!("ns-helpers-{}", std::process::id()));
    std::fs::create_dir_all(&place).expect("a folder");
    // A stand-in of the CLI: its runtime is seen before its name, as a script's is.
    let cli: PathBuf = place.join("agy");
    std::fs::write(&cli, "sleep 60;\n").expect("the stand-in");
    let ask = |item: &str| format!("exec perl {} -p Read {item} again", cli.display());
    let start = |script: String| {
        Command::new("sh")
            .args(["-c", &script])
            .spawn()
            .expect("it starts")
    };
    let mut session = start(format!("sh -c '{}' & wait", ask("aa11")));
    let mut persons = start(ask("bb22"));
    let f = at_work("helpers-process", Some(session.id()));

    let from = Instant::now();
    while helpers(&f).is_empty() && from.elapsed() < Duration::from_secs(20) {
        look(&f);
    }
    look(&f);
    let found = helpers(&f);
    let pid = found
        .first()
        .and_then(|h| h.process.clone())
        .map(|(pid, _)| pid);
    if let Some(id) = pid {
        assert!(process::signal(id, process::Signal::Kill));
    }
    let gone =
        || pid.is_none_or(|id| process::table().is_some_and(|t| t.iter().all(|row| row.pid != id)));
    session.wait().expect("the session ends with it");
    persons.kill().expect("the other is ended");
    persons.wait().expect("it is gone");
    while !gone() && from.elapsed() < Duration::from_secs(40) {
        std::thread::sleep(Duration::from_millis(50));
    }
    look(&f);
    std::fs::remove_dir_all(&place).expect("the folder goes");

    let [one] = &found[..] else {
        panic!("the shift's own alone: {found:?}");
    };
    assert_eq!(
        (one.noticed, &*one.host, one.item.as_deref(), one.to),
        (Noticed::Process, "antigravity", Some("aa11"), None)
    );
    let [one] = &helpers(&f)[..] else {
        panic!("still one: {:?}", helpers(&f));
    };
    assert_eq!(one.ended, Some(Ended::Unknown));
    assert!(one.to.is_some());
}

#[test]
fn a_subagent_nobody_declared_is_on_record_by_its_name_task_and_tokens() {
    let f = at_work("helpers-subagent", None);
    let folder = f.project.join("talk/subagents");
    std::fs::create_dir_all(&folder).expect("a folder");
    let at = |ago: i64| nightshift_domain::calendar::utc_text(clock::epoch_now() - ago);
    let asked = json!({ "type": "user", "timestamp": at(20), "message": { "content": "Read the notes of aa11" } });
    let agent = |id: &str, last: &Value| {
        let text = format!("{asked}\n{last}\n");
        std::fs::write(folder.join(format!("agent-{id}.jsonl")), text).expect("a transcript");
        let meta =
            json!({ "agentType": "Explore", "description": "Read the notes", "model": "haiku" });
        std::fs::write(
            folder.join(format!("agent-{id}.meta.json")),
            meta.to_string(),
        )
        .expect("its meta");
    };
    let reply = |stop: &str| {
        json!({
            "type": "assistant", "timestamp": at(5), "requestId": "r1",
            "message": { "id": "m1", "model": "claude-haiku", "role": "assistant", "stop_reason": stop,
                "usage": { "input_tokens": 10, "cache_read_input_tokens": 200, "output_tokens": 30 } },
        })
    };
    agent("one", &reply("tool_use"));
    look(&f);
    let working = helpers(&f);
    agent("one", &reply("end_turn"));
    look(&f);
    let over = helpers(&f);
    let ([working], [over]) = (&working[..], &over[..]) else {
        panic!("one each: {working:?} {over:?}");
    };
    assert_eq!(
        (
            working.noticed,
            working.name.as_deref(),
            working.task.as_deref(),
            working.to
        ),
        (
            Noticed::Subagent,
            Some("Explore"),
            Some("Read the notes"),
            None
        )
    );
    assert_eq!(
        (working.model.as_deref(), working.item.as_deref()),
        (Some("haiku"), Some("aa11"))
    );
    assert_eq!((working.tokens, over.tokens), (None, Some(240)));
    assert_eq!(over.ended, Some(Ended::Finished));
}
