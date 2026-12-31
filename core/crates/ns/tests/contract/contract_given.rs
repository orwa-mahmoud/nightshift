//! The agent of a shift is given its contract and gates as text: as its work begins, after its
//! conversation was shortened, and what changed when the person changes one. Every change is kept with
//! the text before and after it.

use std::path::Path;
use std::process::Command;

use serde_json::json;

use crate::support::{execute, Fixture};

fn list(rule: &str, gate: &str) -> String {
    format!("# Punch List — night\n\n## House rules\n\n{rule}\n\n## Gates\n\n- `{gate}`\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n")
}

fn write(f: &Fixture, rule: &str, gate: &str) {
    f.file("shifts/night/punch-list.md", &list(rule, gate));
}

fn at_work(name: &str, host: &str) -> Fixture {
    let f = crate::competition::shift(name, "- [ ] **1. One.** <!-- id: aa11 -->\n");
    write(&f, "Ask Mina first.", "make check");
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!("s1\n\n\n\n{host}\n"),
    );
    f
}

/// What the hook `which` of `host` adds to the conversation for `payload`.
fn hook(f: &Fixture, host: &str, which: &str, payload: &serde_json::Value) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["hook", host, which])
        .current_dir(&f.project)
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env("NIGHTSHIFT_SHIFT", "night")
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("NIGHTSHIFT_REVIVAL");
    for name in ["CLAUDE", "CODEX", "CURSOR"] {
        command.env_remove(format!("{name}_PROJECT_DIR"));
    }
    let (out, err, code) = execute(command, Some(payload.to_string().as_bytes()));
    assert_eq!(code, 0, "{out}{err}");
    out
}

fn step(f: &Fixture, more: &serde_json::Value) -> String {
    let mut payload = json!({
        "session_id": "s1", "hook_event_name": "PostToolUse", "cwd": f.project,
        "tool_name": "Bash", "tool_use_id": "t1", "tool_input": { "command": "true" }, "tool_response": {},
    });
    for (key, value) in more.as_object().expect("fields") {
        payload[key] = value.clone();
    }
    hook(f, "claude", "pulse", &payload)
}

#[test]
fn the_agent_has_the_contract_and_gates_at_the_start_after_a_compaction_and_when_one_changes() {
    let f = at_work("contract-given", "claude");
    let first = step(&f, &json!({}));
    assert!(
        first.contains("Ask Mina first.") && first.contains("make check"),
        "{first}"
    );
    let next = step(&f, &json!({}));
    assert!(!next.contains("contract:"), "told once: {next}");
    let item = crate::competition::ns_with(&f, &["punch-list", "next"], &[]).0;
    assert!(
        item.contains("1. One.") && !item.contains("make check"),
        "{item}"
    );

    write(&f, "Ask Mina first.", "make all");
    let changed = step(&f, &json!({}));
    assert!(
        changed.contains("make all") && !changed.contains("Ask Mina"),
        "{changed}"
    );

    let start = json!({ "session_id": "s1", "hook_event_name": "SessionStart", "source": "compact", "cwd": f.project });
    let again = hook(&f, "claude", "session-start", &start);
    assert!(
        again.contains("Ask Mina first.") && again.contains("make all"),
        "{again}"
    );
    assert!(
        !step(&f, &json!({})).contains("contract:"),
        "the session start gave it"
    );
}

#[test]
fn a_change_waits_for_the_agents_own_step_when_its_subagent_makes_the_next_call() {
    let f = at_work("contract-given-subagent", "claude");
    step(&f, &json!({}));
    write(&f, "Ask Omar first.", "make check");
    let its = step(&f, &json!({ "agent_id": "a1b2c3" }));
    assert!(!its.contains("Ask Omar"), "{its}");
    assert!(step(&f, &json!({})).contains("Ask Omar first."));
}

#[test]
fn a_long_contract_reaches_the_agent_whole_over_its_next_steps() {
    let f = at_work("contract-given-long", "claude");
    let rules: Vec<String> = (0..300)
        .map(|n| format!("Rule {n}: keep the lights on in room {n}."))
        .collect();
    write(&f, &rules.join("\n"), "make check");
    let (mut all, mut steps) = (String::new(), 0);
    loop {
        let said = step(&f, &json!({}));
        steps += 1;
        all.push_str(&said);
        if !said.contains("goes on with your next step") {
            break;
        }
    }
    assert!((2..6).contains(&steps), "{steps}");
    for rule in &rules {
        assert!(all.contains(rule.as_str()), "{rule}");
    }
    assert!(all.contains("make check"));
}

#[test]
fn cursor_gives_them_again_with_the_step_after_a_compaction() {
    let f = at_work("contract-given-cursor", "cursor");
    let call = json!({
        "conversation_id": "s1", "session_id": "s1", "hook_event_name": "postToolUse", "workspace_roots": [f.project],
        "tool_name": "Shell", "tool_use_id": "t1", "tool_input": { "command": "true" }, "tool_output": "",
    });
    assert!(hook(&f, "cursor", "pulse", &call).contains("Ask Mina first."));
    assert!(!hook(&f, "cursor", "pulse", &call).contains("Ask Mina first."));
    let compact = json!({ "conversation_id": "s1", "session_id": "s1", "hook_event_name": "preCompact", "trigger": "auto", "workspace_roots": [f.project] });
    hook(&f, "cursor", "pre-compact", &compact);
    assert!(hook(&f, "cursor", "pulse", &call).contains("Ask Mina first."));
}

#[test]
fn each_change_of_the_contract_and_the_gates_is_kept_with_its_author_time_and_both_texts() {
    use nightshift_application::app::{shift_contract, shift_edits, shifts};
    use nightshift_domain::calendar::{utc_epoch, utc_text};

    let f = at_work("contract-history", "claude");
    let read = || {
        let (shift, _) = shifts::one(&f.project, "night").expect("the shift");
        shift_contract::whole(&f.project, &shift).expect("its contract")
    };
    let note = || shift_edits::note_shift(&f.project, "night").expect("noted");
    // The shift begins with the list as it is now.
    for name in [".list-seen", ".list-start", "contract-history.jsonl"] {
        std::fs::remove_file(
            f.project
                .join(".nightshift/shifts/night/runtime")
                .join(name),
        )
        .expect("its record");
    }
    assert_eq!(read()["history"], json!(null));
    note();
    assert_eq!(read()["history"], json!({ "contract": [], "gates": [] }));

    let (list, gates) = ["contract.md", "gates.md"]
        .map(|name| f.project.join(".nightshift/shifts/night").join(name))
        .into();
    write(&f, "Ask Mina first.", "make all");
    let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    std::fs::File::options()
        .write(true)
        .open(&gates)
        .and_then(|file| file.set_modified(earlier))
        .expect("the file's time");
    // The agent reads the file the person changed: the change is still the person's.
    step(
        &f,
        &json!({ "tool_name": "Read", "tool_input": { "file_path": gates } }),
    );
    let by_hand = read()["history"]["gates"][0].clone();
    assert_eq!(by_hand["by"], "hand");
    assert_eq!(by_hand["before"], "- `make check`");
    assert_eq!(by_hand["after"], "- `make all`");
    let made = utc_epoch(by_hand["at"].as_str().unwrap()).unwrap();
    let now = utc_epoch(&utc_text(
        std::time::UNIX_EPOCH
            .elapsed()
            .unwrap()
            .as_secs()
            .try_into()
            .unwrap(),
    ))
    .unwrap();
    assert!((590..700).contains(&(now - made)), "{by_hand}");

    write(&f, "Ask Omar first.", "make all");
    step(
        &f,
        &json!({ "tool_name": "Edit", "tool_input": { "file_path": list, "old_string": "Mina", "new_string": "Omar" } }),
    );
    let section = json!({ "op": "section", "heading": "House rules", "text": "Ask nobody." });
    shift_edits::edit(&f.project, "night", &section, "Ada").expect("the edit is made");
    let gates = json!({ "op": "gates", "text": "" });
    shift_edits::edit(&f.project, "night", &gates, "Ada").expect("the edit is made");

    let now = read();
    let contract = now["history"]["contract"].as_array().unwrap();
    assert_eq!(contract.len(), 2, "{now}");
    assert_eq!(contract[0]["by"], "Ada");
    assert_eq!(contract[1]["by"], "the Coordinator");
    let says = |change: &serde_json::Value, side: &str, words: &str| {
        change[side].as_str().unwrap().contains(words)
    };
    assert!(says(&contract[1], "before", "Ask Mina first."));
    assert!(says(&contract[1], "after", "Ask Omar first."));
    assert!(says(&contract[0], "before", "Ask Omar first."));
    assert!(says(&contract[0], "after", "Ask nobody."));
    let gates = &now["history"]["gates"];
    assert_eq!(gates[0]["by"], "Ada");
    assert_eq!(gates[0]["before"], "- `make all`");
    assert_eq!(gates[0]["after"], "");

    // Who works the shift is no part of either text.
    let team = json!({ "op": "at-once", "atOnce": 0 });
    shift_edits::edit(&f.project, "night", &team, "Ada").expect("the edit is made");
    assert_eq!(read()["history"], now["history"]);
    let log = std::fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap();
    assert!(
        log.ends_with("punch list changed: the team changed by Ada\n"),
        "{log}"
    );
}
