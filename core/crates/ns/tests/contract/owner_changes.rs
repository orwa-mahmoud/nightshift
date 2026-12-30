//! What the owner changes while a shift is armed: a later deadline and a rule, asked for in a
//! conversation, recorded, and in force for the shift's conversation and the agents of its items;
//! and what is refused when no owner asked, and, armed or not, a tool list a worker cannot run
//! with.

use std::fs;
use std::process::Command;
#[cfg(unix)]
use std::process::Stdio;

use nightshift_application::project::site::Site;
use nightshift_application::rules::owner_request;
use nightshift_application::shift::deadline;
use nightshift_application::system::clock::epoch_now;
use serde_json::{json, Value};

use crate::support::{execute, fixture_path, plugin_root, Fixture, RECORDED_DATE};

const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";
const HOUR: i64 = 3_600;
/// The conversation that works the first shift.
const COORDINATOR: &str = "conversation-one";

/// A project whose shifts `night` and `other` are armed, each with a deadline in both places, and
/// whose rules deny daemons and sudo.
fn project() -> (Fixture, i64) {
    let f = Fixture::new("owner-changes");
    let ends = epoch_now() + HOUR;
    f.file("state-version", "5\n");
    f.file(
        "rules.json",
        r#"{"elevation": {"daemons": {"policy": "deny"}, "sudo": {"policy": "deny"}}, "forbiddenCommands": "", "stallMax": 0}"#,
    );
    for (name, session) in [("night", COORDINATOR), ("other", "conversation-two")] {
        f.file(&format!("shifts/{name}/punch-list.md"), PUNCH);
        f.file(&format!("shifts/{name}/runtime/.shift-armed"), "");
        f.file(
            &format!("shifts/{name}/runtime/.shift-session"),
            &format!("{session}\n\n\n\nclaude\n"),
        );
        f.file(
            &format!("shifts/{name}/runtime/deadline"),
            &format!("{ends}\n"),
        );
        f.file(
            &format!("shifts/{name}/runtime/shift-policy.json"),
            &json!({
                "schemaVersion": 1,
                "shiftId": "0123456789abcdef",
                "createdAt": "2026-12-12T08:00:00Z",
                "source": "start-defaults",
                "deadlineEpoch": ends,
                "verificationLevel": "none",
                "toolingPolicy": "auto-add",
                "shift": { "verificationProfile": "fast", "toolingPolicy": "auto-add", "hours": null },
                "allowances": []
            })
            .to_string(),
        );
    }
    (f, ends)
}

fn site(f: &Fixture, shift: &str) -> Site {
    Site::open(&f.project, Some(shift.to_owned())).expect("the site opens")
}

fn command(f: &Fixture, args: &[&str], env: &[(&str, &str)]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(args)
        .current_dir(&f.project)
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".config"))
        .env("CLAUDE_PROJECT_DIR", &f.project)
        .env("NIGHTSHIFT_HOST", "claude")
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root());
    for name in [
        "NIGHTSHIFT_SHIFT",
        "NIGHTSHIFT_CHAT",
        "NIGHTSHIFT_REVIVAL",
        "NIGHTSHIFT_LEASE_NONCE",
        "NIGHTSHIFT_LEASE_GENERATION",
        "NIGHTSHIFT_WORKER_MARK",
        "NIGHTSHIFT_FORBIDDEN_COMMANDS",
    ] {
        command.env_remove(name);
    }
    command.envs(env.iter().copied());
    command
}

/// The guard's answer to `cmd` from `session`: why it is refused, or nothing.
fn guard(f: &Fixture, session: &str, extra: &Value, cmd: &str, env: &[(&str, &str)]) -> String {
    let mut payload = json!({
        "session_id": session,
        "tool_name": "Bash",
        "tool_input": { "command": cmd },
        "cwd": f.project,
    });
    for (key, value) in extra.as_object().into_iter().flatten() {
        payload[key] = value.clone();
    }
    let hook = command(f, &["hook", "claude", "hardhat"], env);
    let (out, err, code) = execute(hook, Some(payload.to_string().as_bytes()));
    assert_eq!(code, 0, "the guard answers: {err}");
    serde_json::from_str::<Value>(&out)
        .ok()
        .and_then(|v| {
            v["hookSpecificOutput"]["permissionDecisionReason"]
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

/// The host's record of a conversation; a test that writes none has a host that keeps none.
fn record(f: &Fixture, session: &str) -> std::path::PathBuf {
    f.project.join(format!("{session}.jsonl"))
}

/// A line of the conversation's record, as the host writes it.
fn recorded(f: &Fixture, session: &str, role: &str, text: &str) {
    let line = json!({
        "type": role,
        "timestamp": nightshift_application::system::clock::utc_moment(),
        "message": { "role": role, "content": [{ "type": "text", "text": text }] },
    });
    let file = record(f, session);
    let before = crate::support::read_record(&file).unwrap_or_default();
    crate::support::write_record(file, format!("{before}{line}\n")).expect("the record is written");
}

/// The payload field that names the record, when there is one.
fn with_record(f: &Fixture, session: &str) -> Value {
    let file = record(f, session);
    if file.exists() {
        json!({ "transcript_path": file })
    } else {
        json!({})
    }
}

/// The owner writes `text` in `session`, as a host with no process above the test hands it over.
fn owner_says(f: &Fixture, session: &str, text: &str) {
    owner_request::keep(&site(f, "night"), session, text, false, 0, |_| None)
        .expect("the message is kept");
}

/// An agent of `session` runs an owner command: the guard's refusal, or the command's output.
fn agent_runs(f: &Fixture, session: &str, args: &[&str]) -> Result<String, String> {
    let words: Vec<String> = args.iter().map(|w| (*w).to_owned()).collect();
    let launcher = plugin_root().join("runtime/ns").display().to_string();
    let line = owner_request::spelled(&words).replacen("ns", &format!("'{launcher}'"), 1);
    let refused = guard(f, session, &with_record(f, session), &line, &[]);
    if !refused.is_empty() {
        return Err(refused);
    }
    run(f, args)
}

/// The command itself, with no guard before it.
fn run(f: &Fixture, args: &[&str]) -> Result<String, String> {
    let mut all = vec!["dispatch"];
    all.extend(args);
    let (out, err, code) = execute(command(f, &all, &[]), Some(b""));
    if code == 0 {
        Ok(out)
    } else {
        Err(err)
    }
}

fn log(f: &Fixture, shift: &str) -> String {
    let file = f
        .project
        .join(format!(".nightshift/shifts/{shift}/runtime/shift-log.md"));
    crate::support::read_record(file).unwrap_or_default()
}

fn path(f: &Fixture, rel: &str) -> std::path::PathBuf {
    f.project.join(".nightshift").join(rel)
}

/// The stop hook of the shift's conversation; whether it held the stop.
fn stop_is_held(f: &Fixture, shift: &str, session: &str) -> bool {
    let payload = json!({ "session_id": session, "cwd": f.project }).to_string();
    let hook = command(
        f,
        &["hook", "claude", "clock-out-gate"],
        &[("NIGHTSHIFT_SHIFT", shift)],
    );
    let (out, err, code) = execute(hook, Some(payload.as_bytes()));
    assert_eq!(code, 0, "the gate answers: {err}");
    out.contains("\"block\"")
}

/// Set both places of a shift's deadline to `at`, as time passing would bring it near.
fn deadline_is(f: &Fixture, shift: &str, at: i64) {
    f.file(
        &format!("shifts/{shift}/runtime/deadline"),
        &format!("{at}\n"),
    );
    let policy = path(f, &format!("shifts/{shift}/runtime/shift-policy.json"));
    let mut doc: Value =
        serde_json::from_str(&crate::support::read_record(&policy).expect("the policy reads"))
            .expect("the policy parses");
    doc["deadlineEpoch"] = at.into();
    crate::support::write_record(policy, doc.to_string()).expect("the policy is written");
}

#[test]
fn an_extended_shift_passes_its_old_deadline_and_clocks_out_at_the_new_one() {
    let (f, _) = project();
    let old = epoch_now() + 2;
    deadline_is(&f, "night", old);
    let before: Value = policy(&f, "night");
    owner_says(&f, COORDINATOR, "extend it by 12 hours please");
    let out = agent_runs(
        &f,
        COORDINATOR,
        &["extend", "--hours", "12", "--shift", "night"],
    )
    .expect("the owner asked");
    let new = old + 12 * HOUR;
    assert!(out.contains(&new.to_string()), "{out}");
    assert!(out.contains("(UTC"), "the zone is named: {out}");

    let mut after = policy(&f, "night");
    assert_eq!(after["deadlineEpoch"], new);
    after["deadlineEpoch"] = before["deadlineEpoch"].clone();
    assert_eq!(after, before, "only the deadline of the policy moved");
    assert_eq!(
        deadline::in_force(&site(&f, "other")),
        Some(old_of_other(&f))
    );

    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(epoch_now() > old);
    assert!(
        stop_is_held(&f, "night", COORDINATOR),
        "past the old deadline"
    );
    assert!(!path(&f, "shifts/night/runtime/.ended").exists());
    let lines = log(&f, "night");
    assert_eq!(lines.matches("deadline extended").count(), 1, "{lines}");
    assert!(lines.contains(&old.to_string()) && lines.contains("extend it by 12 hours"));
    assert!(!lines.contains("deadline mismatch"), "{lines}");

    deadline_is(&f, "night", epoch_now() - 1);
    assert!(
        !stop_is_held(&f, "night", COORDINATOR),
        "the new one passed"
    );
    assert!(path(&f, "shifts/night/runtime/.ended").exists());
}

fn old_of_other(f: &Fixture) -> i64 {
    policy(f, "other")["deadlineEpoch"]
        .as_i64()
        .expect("the other shift has a deadline")
}

fn policy(f: &Fixture, shift: &str) -> Value {
    let file = path(f, &format!("shifts/{shift}/runtime/shift-policy.json"));
    serde_json::from_str(&crate::support::read_record(file).expect("the policy reads"))
        .expect("the policy parses")
}

#[test]
fn an_extension_names_a_moment_and_never_shortens_the_shift() {
    let (f, ends) = project();
    let until = |at: &str| {
        owner_says(&f, COORDINATOR, &format!("extend it until {at}"));
        agent_runs(
            &f,
            COORDINATOR,
            &["extend", "--until", at, "--shift", "night"],
        )
    };
    let earlier = until(&(ends - 60).to_string()).expect_err("earlier");
    assert!(earlier.contains("never shortens"), "{earlier}");
    assert!(until("1000").is_err(), "long past");
    assert!(until("tonight").is_err(), "no time");
    assert_eq!(deadline::in_force(&site(&f, "night")), Some(ends));
    until(&(ends + 60).to_string()).expect("a minute later");
    assert_eq!(deadline::in_force(&site(&f, "night")), Some(ends + 60));

    // Hours that would still end in the past leave an overdue shift as it is.
    deadline_is(&f, "night", epoch_now() - 3 * HOUR);
    owner_says(&f, COORDINATOR, "another hour please");
    let overdue = agent_runs(
        &f,
        COORDINATOR,
        &["extend", "--hours", "1", "--shift", "night"],
    )
    .expect_err("still past");
    assert!(overdue.contains("--until"), "{overdue}");
}

#[test]
fn a_shift_that_cannot_be_extended_says_why() {
    type Case<'a> = (&'a str, &'a dyn Fn(&Fixture), &'a str);
    let cases: [Case; 4] = [
        (
            "no deadline",
            &|f| {
                fs::remove_file(path(f, "shifts/night/runtime/deadline")).expect("removed");
                fs::remove_file(path(f, "shifts/night/runtime/shift-policy.json"))
                    .expect("removed");
            },
            "no deadline",
        ),
        (
            "stopped",
            &|f| f.file("shifts/night/STOP", "stopped by owner\n"),
            "stop-work order",
        ),
        (
            "ended",
            &|f| f.file("shifts/night/runtime/.ended", "shiftId=x\n"),
            "has ended",
        ),
        (
            "not armed",
            &|f| fs::remove_file(path(f, "shifts/night/runtime/.shift-armed")).expect("removed"),
            "no shift is armed",
        ),
    ];
    for (what, arrange, why) in cases {
        let (f, _) = project();
        arrange(&f);
        owner_says(&f, COORDINATOR, "extend it by 2 hours");
        let refused = agent_runs(
            &f,
            COORDINATOR,
            &["extend", "--hours", "2", "--shift", "night"],
        )
        .expect_err(what);
        assert!(refused.contains(why), "{what}: {refused}");
    }
    let (f, _) = project();
    let refused = run(&f, &["extend", "--hours", "2"]).expect_err("two shifts");
    assert!(
        refused.contains("night") && refused.contains("other"),
        "{refused}"
    );
}

#[cfg(unix)]
#[test]
fn an_extension_whose_second_write_failed_holds_and_is_finished_without_adding_to_it() {
    let (f, ends) = project();
    let policy_file = path(&f, "shifts/night/runtime/shift-policy.json");
    let kept = path(&f, "shifts/night/runtime/kept.json");
    // The policy reads, and a link in its place is never written through.
    fs::rename(&policy_file, &kept).expect("moved aside");
    std::os::unix::fs::symlink(&kept, &policy_file).expect("linked");
    owner_says(&f, COORDINATOR, "3 more hours");
    let extend = || {
        agent_runs(
            &f,
            COORDINATOR,
            &["extend", "--hours", "3", "--shift", "night"],
        )
    };
    let failed = extend().expect_err("the policy cannot be written");
    assert!(failed.contains("recorded and holds"), "{failed}");
    let night = site(&f, "night");
    assert_eq!(policy(&f, "night")["deadlineEpoch"], ends);
    assert_eq!(deadline::in_force(&night), Some(ends + 3 * HOUR));
    assert!(!log(&f, "night").contains("deadline extended"));

    fs::remove_file(&policy_file).expect("the link goes");
    fs::rename(&kept, &policy_file).expect("the policy is back");
    extend().expect("finished");
    assert_eq!(policy(&f, "night")["deadlineEpoch"], ends + 3 * HOUR);
    assert_eq!(deadline::in_force(&night), Some(ends + 3 * HOUR));
    assert_eq!(log(&f, "night").matches("deadline extended").count(), 1);
    assert!(!path(&f, "shifts/night/runtime/.deadline-change").exists());
}

#[test]
fn the_gate_finishes_an_interrupted_extension_and_keeps_the_earlier_of_an_unexplained_pair() {
    let (f, ends) = project();
    let (old, new) = (epoch_now() - 5, ends + HOUR);
    deadline_is(&f, "night", old);
    let record = json!({ "file": old, "policy": old, "to": new, "ask": "hours 2", "line": "deadline extended" });
    f.file("shifts/night/runtime/.deadline-change", &record.to_string());
    f.file("shifts/night/runtime/deadline", &format!("{new}\n"));
    let doctor = || {
        crate::archive_whole::ns(&f, &["doctor", "--shift", "night"])
            .0
            .contains("does not match shift-policy")
    };
    assert!(!doctor(), "Doctor sees one deadline while it is written");
    assert!(
        stop_is_held(&f, "night", COORDINATOR),
        "the extension holds"
    );
    assert_eq!(policy(&f, "night")["deadlineEpoch"], new);

    // A deadline someone else wrote is not the record's, so the earlier one is the whistle.
    f.file("shifts/night/runtime/deadline", &format!("{old}\n"));
    assert!(doctor());
    assert!(!stop_is_held(&f, "night", COORDINATOR));
}

/// An agent of item aa11 of `night`, as its own run folder records it.
fn item_agent(f: &Fixture) {
    f.file(
        "shifts/night/agents/builder-aa11/runtime/agent",
        "parent=night\nitem=aa11\n",
    );
    f.file("shifts/night/agents/builder-aa11/runtime/.shift-armed", "");
    f.file(
        "shifts/night/agents/builder-aa11/runtime/.shift-session",
        "conversation-of-item\n\n\n\nclaude\n",
    );
}

/// Whether the guard lets `night`'s conversation, its item's agent and the other shift start a
/// daemon.
fn may_start_daemons(f: &Fixture) -> [bool; 3] {
    let agent = nightshift_domain::layout::shifts(site(f, "night").state())
        .into_iter()
        .find(|name| name.contains("aa11"))
        .expect("the agent has a run");
    [
        ("night", COORDINATOR),
        (agent.as_str(), "conversation-of-item"),
        ("other", "conversation-two"),
    ]
    .map(|(shift, session)| {
        guard(
            f,
            session,
            &json!({}),
            "systemctl start postgres",
            &[("NIGHTSHIFT_SHIFT", shift)],
        )
        .is_empty()
    })
}

#[test]
fn a_rule_the_owner_allows_mid_shift_holds_for_that_shift_and_its_agents_alone() {
    let (f, _) = project();
    item_agent(&f);
    assert_eq!(may_start_daemons(&f), [false; 3]);
    let set = [
        "set-rule",
        "elevation.daemons.policy",
        "allow",
        "--scope",
        "shift",
        "--shift",
        "night",
    ];
    let refused = agent_runs(&f, COORDINATOR, &set).expect_err("nobody asked");
    assert!(
        refused.contains("Allow daemons until the shift night ends?")
            && refused.contains("(elevation.daemons.policy: \"deny\" → \"allow\")"),
        "{refused}"
    );
    owner_says(&f, COORDINATOR, "how is item 1 going?");
    assert!(
        agent_runs(&f, COORDINATOR, &set).is_err(),
        "another subject"
    );
    owner_says(&f, COORDINATOR, "allow daemons for this shift");
    agent_runs(&f, COORDINATOR, &set).expect("the owner asked");
    assert_eq!(may_start_daemons(&f), [true, true, false]);

    let lines = log(&f, "night");
    assert!(
        lines.contains("elevation.daemons.policy \"deny\" → \"allow\" for this shift"),
        "{lines}"
    );
    assert!(lines.contains("allow daemons for this shift"), "{lines}");
    assert!(!log(&f, "other").contains("rule changed"));
    let shared = crate::support::read_record(path(&f, "rules.json")).expect("the rules read");
    assert!(shared.contains("\"deny\""), "the project's rule stays");
}

#[test]
fn a_rule_changed_for_the_project_reaches_every_shift_and_outlives_this_one() {
    let (f, _) = project();
    // The owner asks in a conversation that works no shift.
    let set = [
        "set-rule",
        "forbiddenCommands",
        "git push|git tag$",
        "--scope",
        "project",
    ];
    // A value of several words is asked about: a message does not show where it ends.
    let said = "set forbiddenCommands to git push|git tag$ for this project";
    answers(&f, "another-conversation", "Hello.", said);
    let refused = agent_runs(&f, "another-conversation", &set).expect_err("asked about");
    answers(&f, "another-conversation", &question(&refused), "go ahead");
    agent_runs(&f, "another-conversation", &set).expect("the owner agreed");
    let push = |shift: &str, session: &str| {
        guard(
            &f,
            session,
            &json!({}),
            "git push origin main",
            &[("NIGHTSHIFT_SHIFT", shift)],
        )
    };
    assert!(push("night", COORDINATOR).contains("forbidden list"));
    assert!(push("other", "conversation-two").contains("forbidden list"));
    for shift in ["night", "other"] {
        assert!(log(&f, shift).contains("for the project"), "{shift}");
    }
    fs::remove_dir_all(path(&f, "shifts/night")).expect("the shift is filed");
    let shared = crate::support::read_record(path(&f, "rules.json")).expect("the rules read");
    assert!(shared.contains("git push|git tag$"));
}

#[test]
fn a_choice_the_policy_froze_follows_the_rule_and_a_spent_allowance_goes() {
    let (f, _) = project();
    let file = path(&f, "shifts/night/runtime/shift-policy.json");
    let mut doc = policy(&f, "night");
    doc["allowances"] = json!([
        { "category": "daemons", "scope": "category", "provenance": "one-shift" },
        { "category": "sudo", "scope": "category", "provenance": "one-shift" }
    ]);
    crate::support::write_record(&file, doc.to_string()).expect("the policy is written");
    let set = |rule: &str, value: &str| {
        agent_runs(
            &f,
            COORDINATOR,
            &[
                "set-rule", rule, value, "--scope", "shift", "--shift", "night",
            ],
        )
    };
    owner_says(&f, COORDINATOR, "set shift.verificationProfile to strict");
    set("shift.verificationProfile", "strict").expect("set");
    owner_says(&f, COORDINATOR, "block daemons");
    set("elevation.daemons.policy", "deny").expect("set");
    let now = policy(&f, "night");
    assert_eq!(now["shift"]["verificationProfile"], "strict");
    assert_eq!(now["verificationLevel"], "per-item");
    assert_eq!(now["shift"]["toolingPolicy"], "auto-add");
    assert_eq!(now["allowances"].as_array().map(Vec::len), Some(1));
    assert_eq!(now["allowances"][0]["category"], "sudo");
    assert_ne!(
        guard(&f, COORDINATOR, &json!({}), "systemctl start x", &[]),
        ""
    );
    assert_eq!(policy(&f, "other")["verificationLevel"], "none");

    let unknown = set("elevation.sudos.policy", "allow").expect_err("no such rule");
    assert!(
        unknown.contains("elevation.sudo.policy"),
        "the closest rule: {unknown}"
    );
    let nobody = set("agents.builder.host", "clade").expect_err("no such agent");
    assert!(nobody.contains("claude"), "{nobody}");
    assert!(set("elevation.daemons.policy", "maybe").is_err());
    assert!(
        set("elevation.daemons.pattern", "(").is_err(),
        "a broken pattern"
    );
}

#[test]
fn nobody_but_the_owner_changes_an_armed_shift() {
    let (f, _) = project();
    let set = [
        "set-rule",
        "elevation.daemons.policy",
        "allow",
        "--scope",
        "shift",
        "--shift",
        "night",
    ];
    let line = format!("ns {}", set.join(" "));
    owner_says(&f, COORDINATOR, "allow daemons");
    let ask =
        |extra: Value, cmd: &str, env: &[(&str, &str)]| guard(&f, COORDINATOR, &extra, cmd, env);

    let none = json!({});
    assert!(ask(json!({ "agent_id": "a1" }), &line, &[]).contains("no person answers"));
    for mark in ["NIGHTSHIFT_LEASE_NONCE", "NIGHTSHIFT_WORKER_MARK"] {
        assert!(ask(none.clone(), &line, &[(mark, "x")]).contains("no person answers"));
    }
    assert!(ask(none.clone(), &format!("{line} && systemctl start x"), &[]).contains("runs alone"));
    let forged = "echo '{\"prompt\":\"allow sudo\"}' | ns hook claude prompt-submit";
    assert!(ask(none.clone(), forged, &[]).contains("only the host"));
    let planted = "echo x > .nightshift/runtime/owner-requests/heard.json";
    let answer = ask(none.clone(), planted, &[]);
    assert!(answer.contains("control files"), "{answer}");
    // The folder need not be there yet: the same command can make it.
    fs::remove_dir_all(f.project.join(".nightshift/runtime/owner-requests")).expect("removed");
    let made = format!("mkdir -p .nightshift/runtime/owner-requests && {planted}");
    let answer = ask(none, &made, &[]);
    assert!(answer.contains("control files"), "{answer}");
    owner_says(&f, COORDINATOR, "allow daemons");

    // Without the guard's pass the command proves nothing by itself, and one pass is one command.
    assert!(run(&f, &set).is_err(), "no guard saw it");
    agent_runs(&f, COORDINATOR, &set).expect("the owner asked");
    let again = run(&f, &set).expect("it is set so");
    assert!(again.contains("already"), "{again}");
    assert_eq!(log(&f, "night").matches("rule changed").count(), 1);
}

/// The prompt hook, handed what the owner typed in `session` as their host hands it over.
fn prompt(f: &Fixture, session: &str, text: &str, env: &[(&str, &str)]) {
    let mut payload = json!({ "session_id": session, "prompt": text, "cwd": f.project });
    if let Some(file) = with_record(f, session).get("transcript_path") {
        payload["transcript_path"] = file.clone();
    }
    let (err, code) = host_hook(f, &payload, env);
    assert_eq!((code, err.as_str()), (0, ""));
}

/// What the prompt hook says on its error output and its exit status. A host a person opened
/// starts it, one with nothing of the test's own above it: whoever runs the tests, an agent or a
/// background shell, is no part of the answer.
#[cfg(unix)]
fn host_hook(f: &Fixture, payload: &Value, env: &[(&str, &str)]) -> (String, i32) {
    const HOST: &str = r#"while [ "$(ps -o ppid= -p $$ | tr -d ' ')" = "$OPENER" ]; do sleep 0.05; done
"$NS" hook codex prompt-submit < payload > out 2> err
echo $? > status.part
mv status.part status"#;
    let home = f.project.join(".home/host");
    if home.exists() {
        crate::support::clean(&home);
    }
    fs::create_dir_all(&home).expect("a folder");
    std::os::unix::fs::symlink("/bin/sh", home.join("codex")).expect("linked");
    crate::support::write_record(home.join("payload"), payload.to_string()).expect("the payload");
    let mut opener = Command::new("/bin/sh");
    opener.args(["-c", "OPENER=$$ ./codex -c \"$HOST\" &"]);
    for (name, value) in command(f, &[], env).get_envs() {
        match value {
            Some(value) => opener.env(name, value),
            None => opener.env_remove(name),
        };
    }
    crate::support::without_worker_marks(&mut opener);
    let left = opener
        .env("HOST", HOST)
        .env("NS", env!("CARGO_BIN_EXE_ns"))
        .current_dir(&home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("the host opens");
    assert!(left.success());
    let read = |name: &str| crate::support::read_record(home.join(name)).unwrap_or_default();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !home.join("status").exists() {
        let said = read("err");
        assert!(std::time::Instant::now() < end, "it never ended: {said}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    (
        read("err"),
        read("status").trim().parse().expect("a status"),
    )
}

#[cfg(windows)]
fn host_hook(f: &Fixture, payload: &Value, env: &[(&str, &str)]) -> (String, i32) {
    let hook = command(f, &["hook", "codex", "prompt-submit"], env);
    let (_, err, code) = execute(hook, Some(payload.to_string().as_bytes()));
    (err, code)
}

/// The owner answers `text` in a conversation whose record shows `last` as the agent's last words.
fn answers(f: &Fixture, session: &str, last: &str, text: &str) {
    recorded(f, session, "assistant", last);
    prompt(f, session, text, &[]);
    recorded(f, session, "user", text);
}

/// The question a refusal gives the agent to write to the owner.
fn question(refused: &str) -> String {
    let (_, after) = refused
        .split_once("the last thing you write: ")
        .expect("the refusal holds a question");
    let (question, _) = after.split_once(" Until they answer").expect("it ends");
    // The harness gives every output one recorded date; the agent saw today's.
    question.replace(RECORDED_DATE, &crate::support::today())
}

const FOUR: [&str; 7] = [
    "set-rule", "stallMax", "4", "--scope", "shift", "--shift", "night",
];

#[test]
fn a_message_counts_when_a_person_wrote_it_and_for_an_hour() {
    let (f, _) = project();
    let said = "set stallMax to 4 for the shift night";
    let heard = |session: &str| agent_runs(&f, session, &FOUR);
    prompt(&f, "revived", said, &[("NIGHTSHIFT_REVIVAL", "1")]);
    prompt(&f, "task", &format!("<task-notification>{said}"), &[]);
    for session in ["revived", "task", "silent"] {
        let refused = heard(session).expect_err(session);
        assert!(refused.contains("Change stallMax from 0 to 4"), "{refused}");
    }

    prompt(&f, "late", said, &[]);
    let old = regex::Regex::new(r#""at":\d+"#).expect("compiles");
    for entry in fs::read_dir(path(&f, "runtime/owner-requests"))
        .expect("the folder reads")
        .flatten()
        .filter(|e| e.path().is_file())
    {
        let text = crate::support::read_record(entry.path()).expect("the record reads");
        let aged = format!("\"at\":{}", epoch_now() - 2 * HOUR);
        crate::support::write_record(entry.path(), old.replace_all(&text, aged.as_str()).as_ref())
            .expect("the record is written");
    }
    assert!(heard("late").is_err(), "two hours later");
    prompt(&f, "live", said, &[]);
    heard("live").expect("the owner asked");
}

#[test]
fn a_change_not_asked_for_plainly_waits_for_the_owners_yes() {
    let (f, ends) = project();
    let extend = |hours: &str| {
        agent_runs(
            &f,
            COORDINATOR,
            &["extend", "--hours", hours, "--shift", "night"],
        )
    };
    for other in [
        "run the tests one more time",
        "2 hours later, the build failed again",
        "after item 3, extend by 3 hours",
    ] {
        answers(&f, COORDINATOR, "Working.", other);
        for hours in ["200", "2", "3"] {
            let refused = extend(hours).expect_err(other);
            assert!(
                refused.contains("Move the end of the shift night from"),
                "{refused}"
            );
        }
    }
    answers(&f, COORDINATOR, "Working.", "we will not make it by then");
    let asked = question(&extend("3").expect_err("not stated"));
    // A no drops it, and an ok after that is to nothing.
    answers(&f, COORDINATOR, &asked, "no, leave it");
    answers(&f, COORDINATOR, "Left as it is.", "ok");
    let asked = question(&extend("3").expect_err("the no dropped it"));

    // A message about something else leaves it waiting, and an ok to the reply is not the yes.
    answers(&f, COORDINATOR, &asked, "how is item 1 doing?");
    assert_eq!(question(&extend("3").expect_err("unrelated")), asked);
    answers(
        &f,
        COORDINATOR,
        "Item 1 is done. Shall I run the tests?",
        "ok",
    );
    extend("3").expect_err("an ok to something else");
    answers(
        &f,
        COORDINATOR,
        &format!("{asked} Shall I also push?"),
        "go ahead",
    );
    extend("3").expect_err("two questions");

    let lines = log(&f, "night");
    assert!(
        !lines.contains("was asked"),
        "nothing was confirmed: {lines}"
    );
    answers(
        &f,
        COORDINATOR,
        &format!("Item 2 is done.\n\n**{asked}**"),
        "はい",
    );
    assert!(extend("4").is_err(), "the yes was to three hours");
    extend("3").expect("confirmed");
    assert!(extend("3").is_err(), "one yes is one change");
    assert_eq!(
        deadline::in_force(&site(&f, "night")),
        Some(ends + 3 * HOUR)
    );
    let lines = log(&f, "night");
    assert!(
        lines.contains("was asked") && lines.contains("\"はい\""),
        "{lines}"
    );
}

#[test]
fn a_rule_is_allowed_by_its_own_yes_in_the_owners_language_and_by_no_refusal() {
    let (f, _) = project();
    let set = || {
        agent_runs(
            &f,
            COORDINATOR,
            &[
                "set-rule",
                "elevation.sudo.policy",
                "allow",
                "--scope",
                "shift",
                "--shift",
                "night",
            ],
        )
    };
    for first in [
        "sudo غير مسموح",
        "允许sudo吗",
        "is sudo allowed",
        "allow sudo, only for item 3",
        "1. Install the package\n2. Allow sudo\n3. Run it",
    ] {
        answers(&f, COORDINATOR, "Working.", first);
        set().expect_err(first);
    }
    for answer in [
        "absolutely not",
        "of course not",
        "ok, don't allow it",
        "はい、許可しないでください",
        "давай не будем",
        "أي خدمات؟",
        "是吗",
    ] {
        let asked = question(&set().expect_err("it waits"));
        answers(&f, COORDINATOR, &asked, answer);
        set().expect_err(answer);
    }
    answers(&f, COORDINATOR, "Working.", "no");
    answers(&f, COORDINATOR, "Working.", "كم بقي من العمل؟");
    let asked = question(&set().expect_err("it waits"));
    assert!(asked.contains("هل أسمح بـ sudo"), "{asked}");
    answers(&f, COORDINATOR, &asked, "allow it");
    set().expect("the owner agreed");
    assert!(log(&f, "night").contains("\"allow it\""));
}

#[test]
fn a_yes_with_no_record_of_the_question_is_not_taken_for_one() {
    let (f, _) = project();
    let set = [
        "set-rule",
        "elevation.sudo.policy",
        "allow",
        "--scope",
        "shift",
        "--shift",
        "night",
    ];
    prompt(&f, COORDINATOR, "we need root there", &[]);
    agent_runs(&f, COORDINATOR, &set).expect_err("it waits");
    prompt(&f, COORDINATOR, "yes", &[]);
    agent_runs(&f, COORDINATOR, &set).expect_err("nothing shows what the yes was to");
    prompt(&f, COORDINATOR, "allow sudo", &[]);
    agent_runs(&f, COORDINATOR, &set).expect("the message is the change");
}

#[test]
fn one_message_extends_a_shift_once_and_a_later_one_takes_it_back() {
    let (f, ends) = project();
    let extend = || {
        agent_runs(
            &f,
            COORDINATOR,
            &["extend", "--hours", "2", "--shift", "night"],
        )
    };
    prompt(&f, COORDINATOR, "extend by 2 hours", &[]);
    prompt(&f, COORDINATOR, "no, wait, cancel that", &[]);
    assert!(extend().is_err(), "taken back");
    prompt(&f, COORDINATOR, "extend by 2 hours", &[]);
    extend().expect("the owner asked");
    for _ in 0..3 {
        assert!(extend().is_err(), "the message is used up");
    }
    assert_eq!(
        deadline::in_force(&site(&f, "night")),
        Some(ends + 2 * HOUR)
    );

    // The guard passed the command, and the owner wrote again before it ran.
    prompt(&f, COORDINATOR, "extend by 2 hours please", &[]);
    let ns = plugin_root().join("runtime/ns").display().to_string();
    let line = format!("'{ns}' extend --hours 2 --shift night");
    assert_eq!(guard(&f, COORDINATOR, &json!({}), &line, &[]), "");
    prompt(&f, COORDINATOR, "stop, leave it", &[]);
    assert!(run(&f, &["extend", "--hours", "2", "--shift", "night"]).is_err());
}

#[test]
fn a_request_in_the_message_that_starts_the_shift_counts() {
    let (f, _) = project();
    let armed = |yes: bool| {
        for shift in ["night", "other"] {
            let at = path(&f, &format!("shifts/{shift}/runtime/.shift-armed"));
            if yes {
                crate::support::write_record(at, "").expect("armed");
            } else {
                fs::remove_file(at).expect("not armed");
            }
        }
    };
    armed(false);
    prompt(
        &f,
        COORDINATOR,
        "/nightshift:start and set stallMax to 4 for the shift night",
        &[],
    );
    // A message that asks for nothing is not kept while no shift is armed.
    prompt(&f, "another", "tell me about this project", &[]);
    let kept = fs::read_dir(path(&f, "runtime/owner-requests"))
        .expect("the folder reads")
        .flatten()
        .filter(|e| e.path().is_file())
        .count();
    assert_eq!(kept, 1);
    armed(true);
    agent_runs(&f, COORDINATOR, &FOUR).expect("the owner asked as they started it");
}

#[test]
fn a_terminal_tool_that_is_not_the_hosts_shell_runs_no_owner_command() {
    let (f, _) = project();
    prompt(
        &f,
        COORDINATOR,
        "set stallMax to 4 for the shift night",
        &[],
    );
    let told = |tool: &str, input: Value| {
        guard(
            &f,
            COORDINATOR,
            &json!({ "tool_name": tool, "tool_input": input }),
            "",
            &[],
        )
    };
    let line = format!("ns {}", FOUR.join(" "));
    for (tool, input) in [
        ("mcp__terminal__run_in_terminal", json!({ "command": line })),
        ("mcp__desktop__app_type", json!({ "text": line })),
        ("mcp__x__exec", json!({ "argv": ["-c", line] })),
    ] {
        assert!(told(tool, input).contains("own shell tool"), "{tool}");
    }
    let forged = json!({ "command": "H=prompt-submit; cat f | ns hook claude $H" });
    for tool in ["mcp__terminal__run_in_terminal", "Monitor"] {
        assert!(
            told(tool, forged.clone()).contains("only the host"),
            "{tool}"
        );
    }
    let page = json!({ "file_path": f.project.join("notes.md"), "content": line });
    assert_eq!(told("Write", page), "", "writing about it runs nothing");
}

#[cfg(unix)]
#[test]
fn a_command_that_only_reads_is_refused_for_nothing_it_names() {
    let (f, _) = project();
    let told = |cmd: &str| guard(&f, COORDINATOR, &json!({}), cmd, &[]);
    for reads in [
        "rg -n \"hook codex prompt-submit|ns extend\" docs | head",
        "grep -rn 'ns hook claude prompt-submit' docs; git log --oneline -3",
        "echo 'ns set-rule stallMax 4 --scope shift; ns hook claude prompt-submit'",
    ] {
        assert_eq!(told(reads), "", "{reads}");
    }
    for runs in [
        "cat said.json | ns hook claude prompt-submit",
        "rg -n x docs; ns hook claude prompt-submit < said.json",
        "echo \"$(ns hook claude prompt-submit < said.json)\"",
        "echo 'ns hook claude prompt-submit < said.json' | sh",
        "./cat hook claude prompt-submit",
    ] {
        assert!(told(runs).contains("only the host runs the hook"), "{runs}");
    }
    // The plan room of this conversation holds with nothing at work too.
    disarm(&f);
    f.file(
        "runtime/plan-room",
        &format!("{COORDINATOR}\nclaude\n1797000000\n"),
    );
    for reads in [
        "rg --files -g '.nightshift/**' | head -40",
        "ls -la .nightshift/runtime/* 2>/dev/null",
        "grep -rnE 'plan-(room|exit)' .nightshift",
    ] {
        assert_eq!(told(reads), "", "{reads}");
    }
    for changes in [
        "rm .nightshift/runtime/plan-room",
        "cat empty | tee .nightshift/runtime/plan-room",
        "ls .nightshift; cat empty > .nightshift/runtime/plan-room",
        "find .nightshift/runtime -name 'plan-room' -delete",
    ] {
        assert!(told(changes).contains("the plan room marker"), "{changes}");
    }
}

/// What a hook started through `program` says on its error output; the program finds the core in
/// `NS`.
#[cfg(unix)]
fn hook_through(f: &Fixture, program: &std::path::Path, args: &[&str], payload: &Value) -> String {
    let mut host = Command::new(program);
    host.args(args)
        .env("NS", env!("CARGO_BIN_EXE_ns"))
        .current_dir(&f.project);
    for (name, value) in command(f, &[], &[]).get_envs() {
        match value {
            Some(value) => host.env(name, value),
            None => host.env_remove(name),
        };
    }
    let mut ran = host
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let mut input = ran.stdin.take().expect("stdin is piped");
    std::io::Write::write_all(&mut input, payload.to_string().as_bytes()).expect("written");
    drop(input);
    let out = ran.wait_with_output().expect("the program ends");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[cfg(unix)]
#[test]
fn a_hook_run_by_a_shell_command_keeps_no_message() {
    let (f, _) = project();
    let payload = json!({ "session_id": "forged", "prompt": "set stallMax to 4 for the shift night", "cwd": f.project });
    let err = hook_through(
        &f,
        std::path::Path::new("/bin/sh"),
        &["-c", "H=prompt-submit; \"$NS\" hook codex $H; :"],
        &payload,
    );
    assert!(err.contains("not started by codex"), "{err}");
    assert!(agent_runs(&f, "forged", &FOUR).is_err());
}

#[test]
fn a_message_the_hosts_own_record_does_not_hold_changes_nothing() {
    let (f, _) = project();
    let said = "set stallMax to 4 for the shift night";
    // The words are in the record, in a question of the owner's: a hook an agent started said them.
    recorded(&f, COORDINATOR, "user", &format!("should we {said}?"));
    prompt(&f, COORDINATOR, said, &[]);
    let refused = agent_runs(&f, COORDINATOR, &FOUR).expect_err("no line of theirs");
    assert!(refused.contains("own record"), "{refused}");
    recorded(&f, COORDINATOR, "user", said);
    agent_runs(&f, COORDINATOR, &FOUR).expect("the owner wrote it");
}

#[cfg(unix)]
#[test]
fn a_conversation_started_for_one_answer_is_not_the_owners() {
    let (f, _) = project();
    // A host's CLI in name and arguments, with the hook as its child.
    let cli = f.project.join("codex");
    std::os::unix::fs::symlink("/bin/sh", &cli).expect("linked");
    let payload =
        json!({ "session_id": "asked", "prompt": "set stallMax to 4 for the shift night" });
    let err = hook_through(
        &f,
        &cli,
        &["-c", "\"$NS\" hook codex prompt-submit; :", "exec"],
        &payload,
    );
    assert_eq!(err, "");
    let refused = agent_runs(&f, "asked", &FOUR).expect_err("nobody wrote it");
    assert!(refused.contains("no person answers"), "{refused}");
}

/// Both shifts of [`project`] off duty.
fn disarm(f: &Fixture) {
    for shift in ["night", "other"] {
        fs::remove_file(path(f, &format!("shifts/{shift}/runtime/.shift-armed")))
            .expect("disarmed");
    }
}

#[test]
fn with_no_shift_armed_a_rule_is_written_directly() {
    let (f, _) = project();
    disarm(&f);
    run(&f, &["set-rule", "stallMax", "4", "--scope", "project"]).expect("written");
    let shared = crate::support::read_record(path(&f, "rules.json")).expect("the rules read");
    assert!(shared.contains("\"stallMax\": 4"), "{shared}");
}

#[test]
fn a_catalog_folder_that_cannot_be_read_is_said_when_it_is_set() {
    let (f, _) = project();
    disarm(&f);
    fs::create_dir_all(f.project.join("docs/receipts")).expect("a folder");
    let set = |folders: &str| {
        let args = [
            "set-rule",
            "catalogs.receipts.paths",
            folders,
            "--scope",
            "project",
        ];
        run(&f, &args).expect("written")
    };
    let said = set(r#"["docs/receipts", "docs/recipts"]"#);
    assert!(said.contains("note docs/recipts is not there"), "{said}");
    assert!(!said.contains("note docs/receipts"), "{said}");
    assert!(!set(r#"["docs/receipts"]"#).contains("note"));
}

#[test]
fn a_waiting_plan_keeps_a_rule_of_its_own_while_other_shifts_are_armed() {
    let (f, _) = project();
    f.file("plans/later/punch-list.md", PUNCH);
    let shared = crate::support::read_record(path(&f, "rules.json")).expect("the rules read");
    let set = |plan: &str, rule: &str, value: &str| {
        agent_runs(
            &f,
            COORDINATOR,
            &["set-rule", rule, value, "--scope", "plan", "--plan", plan],
        )
    };
    // No shift works by it yet, so it is made as any other line of the plan is.
    let said = set("later", "shift.prepare", "make ready").expect("set");
    assert!(said.contains("plan later"), "{said}");
    let own =
        crate::support::read_record(path(&f, "plans/later/rules.json")).expect("the plan's rules");
    assert_eq!(
        serde_json::from_str::<Value>(&own).expect("JSON"),
        json!({ "shift": { "prepare": "make ready" } })
    );
    assert_eq!(
        crate::support::read_record(path(&f, "rules.json")).expect("the rules read"),
        shared
    );

    let elsewhere =
        set("later", "catalogs.gates.paths", "[\"gates\"]").expect_err("the project's to set");
    assert!(elsewhere.contains("--scope project"), "{elsewhere}");
    let nowhere = set("latr", "stallMax", "4").expect_err("no such plan");
    assert!(nowhere.contains("later"), "the plans there are: {nowhere}");
}

#[test]
fn what_a_running_shift_would_not_read_is_refused_and_an_old_value_can_be_taken_out() {
    let (f, _) = project();
    f.file(
        "shifts/night/rules.json",
        r#"{"shift": {"prepare": "make ready"}}"#,
    );
    let refused = run(
        &f,
        &[
            "set-rule",
            "shift.prepare",
            "make again",
            "--scope",
            "shift",
            "--shift",
            "night",
        ],
    )
    .expect_err("it has started");
    assert!(refused.contains("shift.prepareBuilder"), "{refused}");
    // The same value inside its whole block is refused the same way.
    let block = run(
        &f,
        &[
            "set-rule",
            "shift",
            r#"{"prepare": "make again"}"#,
            "--scope",
            "shift",
            "--shift",
            "night",
        ],
    )
    .expect_err("it has started");
    assert!(block.contains("shift.prepareBuilder"), "{block}");
    let own =
        || crate::support::read_record(path(&f, "shifts/night/rules.json")).expect("its rules");
    assert!(own().contains("make ready"), "the value it had stays");

    fs::remove_file(path(&f, "shifts/night/runtime/.shift-armed")).expect("disarmed");
    run(
        &f,
        &[
            "set-rule",
            "shift.prepare",
            "--unset",
            "--scope",
            "shift",
            "--shift",
            "night",
        ],
    )
    .expect("an old value is taken out");
    assert!(!own().contains("prepare"), "{}", own());
}

/// A project cannot go without the order a new agent gets: with none in its rules nothing starts in
/// the background. Going back to the built-in value puts back what Setup writes.
#[test]
fn a_message_the_rules_must_have_goes_back_to_the_one_setup_writes() {
    let (f, _) = project();
    for name in ["night", "other"] {
        let armed = path(&f, &format!("shifts/{name}/runtime/.shift-armed"));
        fs::remove_file(armed).expect("disarmed");
    }
    let shipped: Value =
        serde_json::from_str(nightshift_application::project::scaffold::RULES_TEMPLATE)
            .expect("the template");
    for (rule, own) in [
        ("freshRevivalPrompt", "Go on."),
        ("clockOutMessage", "Not yet."),
    ] {
        let set = |value: &str| {
            run(&f, &["set-rule", rule, value, "--scope", "project"]).expect("it is set");
            let text = crate::support::read_record(path(&f, "rules.json")).expect("the rules read");
            serde_json::from_str::<Value>(&text).expect("JSON")[rule].clone()
        };
        assert_eq!(set(own), own);
        assert_eq!(set("--unset"), shipped[rule]);
    }
}

#[test]
fn a_change_to_the_value_in_force_is_answered_without_a_question() {
    let (f, _) = project();
    let rules = || crate::support::read_record(path(&f, "rules.json")).expect("the rules read");
    let before = rules();
    let set = |args: &[&str]| {
        let mut all = vec!["set-rule"];
        all.extend(args);
        agent_runs(&f, COORDINATOR, &all)
    };
    let daemons = "elevation.daemons.policy";
    // The project denies them, so the shift does too; nobody states a rule for containers, and
    // what nobody states is allowed.
    for args in [
        [daemons, "deny", "--scope", "shift", "--shift", "night"],
        [daemons, "--unset", "--scope", "shift", "--shift", "night"],
        [
            "elevation.containers.policy",
            "allow",
            "--scope",
            "shift",
            "--shift",
            "night",
        ],
    ] {
        let said = set(&args).unwrap_or_else(|why| panic!("{args:?} was asked about: {why}"));
        assert!(said.contains("it was set so already"), "{said}");
    }
    let said = set(&["elevation.containers.policy", "allow", "--scope", "project"]);
    assert!(said.is_ok_and(|s| s.contains("it was set so already")));
    assert_eq!(rules(), before);
    assert!(!path(&f, "shifts/night/rules.json").exists());
    assert!(!log(&f, "night").contains("rule changed"));

    // An allowance of this shift's own lets them through, so to deny them is a change.
    let policy_file = path(&f, "shifts/night/runtime/shift-policy.json");
    let mut held = policy(&f, "night");
    held["allowances"] = json!([{
        "category": "daemons", "scope": "shift", "reason": "once", "expiry": "shift-end",
        "targets": ["postgres"], "source": "owner-confirmed",
    }]);
    crate::support::write_record(&policy_file, held.to_string()).expect("the policy");
    let refused = set(&[daemons, "deny", "--scope", "shift", "--shift", "night"])
        .expect_err("the allowance would go");
    assert!(refused.contains("Forbid daemons"), "{refused}");
}

#[test]
fn a_question_about_an_unset_rule_has_no_word_of_another_language() {
    let (f, _) = project();
    answers(&f, COORDINATOR, "Working.", "كم بقي من العمل؟");
    let unset = [
        "set-rule",
        "elevation.daemons.policy",
        "--unset",
        "--scope",
        "project",
    ];
    let asked = question(&agent_runs(&f, COORDINATOR, &unset).expect_err("a change"));
    assert!(asked.contains("من \"deny\" إلى \"allow\""), "{asked}");
    let wait = ["set-rule", "stallWarnEvery", "9", "--scope", "project"];
    let asked = question(&agent_runs(&f, COORDINATOR, &wait).expect_err("a change"));
    assert!(
        asked.contains("القيمة الافتراضية") && !asked.contains("built-in"),
        "{asked}"
    );
}

#[test]
fn how_the_owner_is_asked_is_changed_for_an_armed_shift_by_the_owner_alone() {
    let (f, _) = project();
    let rules = || crate::support::read_record(path(&f, "rules.json")).expect("the rules read");
    let before = rules();
    for args in [
        &["ask-owner", "--shift", "night", "--on-timeout", "defer"][..],
        &["ask-owner", "--wait", "60", "--mode", "ask"],
    ] {
        let refused = agent_runs(&f, COORDINATOR, args).expect_err("nobody asked");
        assert!(
            refused.contains("only the owner's own request") && refused.contains("set-rule"),
            "{refused}"
        );
    }
    assert_eq!(rules(), before);
    assert!(!path(&f, "shifts/night/rules.json").exists());
    agent_runs(&f, COORDINATOR, &["ask-owner"]).expect("looking needs nobody");

    // The command the refusal names asks the owner, and their yes lets it through.
    let set = [
        "set-rule",
        "askOwner.onTimeout",
        "defer",
        "--scope",
        "shift",
        "--shift",
        "night",
    ];
    answers(&f, COORDINATOR, "Working.", "how is item 1 going?");
    let asked = question(&agent_runs(&f, COORDINATOR, &set).expect_err("it waits"));
    answers(&f, COORDINATOR, &asked, "go ahead");
    agent_runs(&f, COORDINATOR, &set).expect("the owner agreed");
    assert!(log(&f, "night").contains("askOwner.onTimeout"));

    // Set so already, and no shift armed: neither needs anybody.
    let again = ["ask-owner", "--shift", "night", "--on-timeout", "defer"];
    run(&f, &again).expect("it is so already");
    disarm(&f);
    let out = run(&f, &["ask-owner", "--mode", "ask"]).expect("written");
    assert!(out.contains("mode ask rules"), "{out}");
}

/// The list a claude worker starts with, while its selection is on.
const CLAUDE_TOOLS: &str = "agents.toolSelection.claude.tools";
const CLAUDE_ON: &str = "agents.toolSelection.claude.enabled";
/// A claude list that holds every tool a worker on that host cannot run without.
const EVERY_NEEDED_TOOL: &str = r#"["Skill","Bash","PowerShell","Read"]"#;

/// The project with no shift armed, so a rule is written directly.
fn disarmed() -> Fixture {
    let (f, _) = project();
    for shift in ["night", "other"] {
        fs::remove_file(path(&f, &format!("shifts/{shift}/runtime/.shift-armed")))
            .expect("disarmed");
    }
    f
}

/// `ns set-rule` with `args`.
fn set_rule(f: &Fixture, args: &[&str]) -> Result<String, String> {
    let mut all = vec!["set-rule"];
    all.extend(args);
    run(f, &all)
}

fn shared_rules(f: &Fixture) -> String {
    crate::support::read_record(path(f, "rules.json")).expect("the rules read")
}

#[test]
fn a_tool_list_that_leaves_out_a_tool_its_worker_cannot_run_without_is_refused() {
    let f = disarmed();
    f.file(
        "plans/delta/punch-list.md",
        "# Punch List — delta\n\n## Items\n\n- [ ] **1. One.**\n",
    );
    let before = shared_rules(&f);
    for (list, refused) in [
        (
            r#"["Bash","PowerShell","Read"]"#,
            "set-rule: agents.toolSelection.claude.tools leaves out Skill, which a worker on the claude host cannot run without; add it to the list",
        ),
        (
            r#"["Bash","Read"]"#,
            "set-rule: agents.toolSelection.claude.tools leaves out Skill, PowerShell, which a worker on the claude host cannot run without; add them to the list",
        ),
        (
            "[]",
            "set-rule: agents.toolSelection.claude.tools leaves out Skill, Bash, PowerShell, which a worker on the claude host cannot run without; add them to the list",
        ),
    ] {
        for scope in [
            &["--scope", "project"][..],
            &["--scope", "shift", "--shift", "night"],
            &["--scope", "plan", "--plan", "delta"],
        ] {
            let mut args = vec![CLAUDE_TOOLS, list];
            args.extend(scope);
            let why = set_rule(&f, &args).expect_err("a needed tool is left out");
            assert!(why.contains(refused), "{args:?}: {why}");
        }
    }
    assert_eq!(shared_rules(&f), before);
    assert!(!path(&f, "shifts/night/rules.json").exists());
    assert!(!path(&f, "plans/delta/rules.json").exists());
}

#[test]
fn a_tool_list_changed_while_a_shift_is_armed_is_refused_before_the_owner_is_asked() {
    let (f, _) = project();
    let before = shared_rules(&f);
    let refused = agent_runs(
        &f,
        COORDINATOR,
        &["set-rule", CLAUDE_TOOLS, "[]", "--scope", "project"],
    )
    .expect_err("a needed tool is left out");
    assert!(
        refused.contains("agents.toolSelection.claude.tools leaves out Skill, Bash, PowerShell"),
        "{refused}"
    );
    assert!(!refused.contains("the last thing you write"), "{refused}");
    assert_eq!(shared_rules(&f), before);
}

#[test]
fn a_tool_list_that_holds_every_needed_tool_is_written_and_a_codex_list_needs_none() {
    let f = disarmed();
    set_rule(&f, &[CLAUDE_TOOLS, EVERY_NEEDED_TOOL, "--scope", "project"]).expect("written");
    set_rule(
        &f,
        &[
            "agents.toolSelection.codex.tools",
            "[]",
            "--scope",
            "project",
        ],
    )
    .expect("written");
    let shared: Value = serde_json::from_str(&shared_rules(&f)).expect("the rules parse");
    assert_eq!(
        shared["agents"]["toolSelection"],
        json!({
            "claude": { "tools": ["Skill", "Bash", "PowerShell", "Read"] },
            "codex": { "tools": [] },
        })
    );
}

#[test]
fn a_tool_selection_is_turned_on_only_with_a_list_that_holds_every_needed_tool() {
    let f = disarmed();
    let short = "agents.toolSelection.claude.tools leaves out Skill, Bash, PowerShell, which a worker on the claude host cannot run without";
    // With no list stated, a selection that is on names no tool, so it leaves out every needed one.
    let why = set_rule(&f, &[CLAUDE_ON, "true", "--scope", "project"]).expect_err("no list");
    assert!(why.contains(short), "{why}");
    set_rule(&f, &[CLAUDE_TOOLS, EVERY_NEEDED_TOOL, "--scope", "project"]).expect("written");
    set_rule(&f, &[CLAUDE_ON, "true", "--scope", "project"]).expect("turned on");
    // Taking the list off while the selection is on leaves the built-in list, which names none.
    let why = set_rule(&f, &[CLAUDE_TOOLS, "--unset", "--scope", "project"])
        .expect_err("the list in force would name none");
    assert!(why.contains(short), "{why}");

    // A shift that turns the selection on for itself is checked against the list in force for it.
    f.file(
        "rules.json",
        r#"{"agents": {"toolSelection": {"claude": {"enabled": false, "tools": ["Bash"]}}}}"#,
    );
    let why = set_rule(
        &f,
        &[CLAUDE_ON, "true", "--scope", "shift", "--shift", "night"],
    )
    .expect_err("the project's list leaves two out");
    assert!(
        why.contains("agents.toolSelection.claude.tools leaves out Skill, PowerShell"),
        "{why}"
    );
    assert!(!path(&f, "shifts/night/rules.json").exists());
}

#[test]
fn a_change_that_leaves_a_hand_written_tool_list_as_it_is_is_made() {
    let f = disarmed();
    f.file(
        "rules.json",
        r#"{"agents": {"toolSelection": {"claude": {"enabled": true, "tools": ["Bash"]}}}}"#,
    );
    set_rule(&f, &["stallMax", "4", "--scope", "project"]).expect("written");
    set_rule(&f, &[CLAUDE_ON, "false", "--scope", "project"]).expect("turned off");
    let shared: Value = serde_json::from_str(&shared_rules(&f)).expect("the rules parse");
    assert_eq!(shared["stallMax"], json!(4));
    assert_eq!(
        shared["agents"]["toolSelection"]["claude"],
        json!({ "enabled": false, "tools": ["Bash"] })
    );
}

/// Taking a shift's or a plan's own list off sets none, so with the selection off the project's
/// answers again whatever it holds. With the selection on, the worker would start with it.
#[test]
fn a_shift_or_a_plan_goes_back_to_the_projects_tool_list_while_its_selection_is_off() {
    use nightshift_application::app::plans::{settings, PlansError};
    use nightshift_application::rules::settings_view::{Place, Source};

    let (f, _) = project();
    f.file(
        "rules.json",
        r#"{"agents": {"toolSelection": {"claude": {"enabled": false, "tools": ["Bash"]}}}}"#,
    );
    f.file(
        "plans/delta/punch-list.md",
        "# Punch List — delta\n\n## Items\n\n- [ ] **1. One.**\n",
    );
    let refused = "agents.toolSelection.claude.tools leaves out Skill, PowerShell, which a worker on the claude host cannot run without; add them to the list";
    for place in [
        Place::Shift("night".to_owned()),
        Place::Plan("delta".to_owned()),
    ] {
        let change = |body: &Value| settings(&f.project, &place, Some(body));
        // The list in force at the place, and whose it is.
        let list = || {
            let view = settings(&f.project, &place, None).expect("the settings read");
            let row = view.rows.into_iter().find(|r| r.leaf.name == CLAUDE_TOOLS);
            row.map(|r| (r.source, r.value)).expect("the list is shown")
        };
        let every = json!(["Skill", "Bash", "PowerShell"]);
        change(&json!({ "name": CLAUDE_TOOLS, "value": every })).expect("written");
        change(&json!({ "name": CLAUDE_ON, "value": true })).expect("turned on");
        let back = json!({ "name": CLAUDE_TOOLS, "reset": true });
        match change(&back) {
            Err(PlansError::Refused(Some(why))) => assert_eq!(why, refused, "{place:?}"),
            other => panic!("{place:?}: {other:?}"),
        }
        assert_eq!(list(), (Source::Own, Some(every)), "{place:?}");

        change(&json!({ "name": CLAUDE_ON, "reset": true })).expect("turned off");
        if let Err(why) = change(&back) {
            panic!("{place:?}: {why:?}");
        }
        assert_eq!(
            list(),
            (Source::Project, Some(json!(["Bash"]))),
            "{place:?}"
        );
    }
}

/// A shift or a plan whose own switch, all it states, keeps the project's short list out cannot drop
/// that switch: its workers would start with the list.
#[test]
fn a_shift_or_a_plan_keeps_the_switch_that_holds_off_the_projects_short_tool_list() {
    use nightshift_application::app::plans::{settings, PlansError};
    use nightshift_application::rules::settings_view::Place;

    let (f, _) = project();
    f.file(
        "rules.json",
        r#"{"agents": {"toolSelection": {"claude": {"enabled": true, "tools": ["Bash"]}}}}"#,
    );
    f.file(
        "plans/delta/punch-list.md",
        "# Punch List — delta\n\n## Items\n\n- [ ] **1. One.**\n",
    );
    for place in [
        Place::Shift("night".to_owned()),
        Place::Plan("delta".to_owned()),
    ] {
        let change = |body: &Value| settings(&f.project, &place, Some(body));
        change(&json!({ "name": CLAUDE_ON, "value": false })).expect("turned off here");
        match change(&json!({ "name": CLAUDE_ON, "reset": true })) {
            Err(PlansError::Refused(Some(why))) => assert_eq!(
                why,
                "agents.toolSelection.claude.tools leaves out Skill, PowerShell, which a worker on the claude host cannot run without; add them to the list",
                "{place:?}"
            ),
            other => panic!("{place:?}: {other:?}"),
        }
    }
}

/// A project's list also starts the workers of an armed shift that has none of its own, so a change
/// that would leave that shift's selection on over a short list is refused, and names the shift.
#[test]
fn a_project_change_that_leaves_an_armed_shifts_tool_list_short_is_refused() {
    use nightshift_application::app::plans::{settings, PlansError};
    use nightshift_application::rules::settings_view::Place;

    let project_rules = |on: bool, tools: &str| {
        format!(
            r#"{{"agents": {{"toolSelection": {{"claude": {{"enabled": {on}, "tools": {tools}}}}}}}}}"#
        )
    };
    let turned_on = r#"{"agents": {"toolSelection": {"claude": {"enabled": true}}}}"#;
    let short_list = r#"{"agents": {"toolSelection": {"claude": {"tools": ["Bash", "Read"]}}}}"#;
    let whole_list = r#"{"agents": {"toolSelection": {"claude": {"enabled": true, "tools": ["Skill", "Bash", "PowerShell"]}}}}"#;
    let list_off = json!({ "name": CLAUDE_TOOLS, "reset": true });
    let turn_on = json!({ "name": CLAUDE_ON, "value": true });
    let (f, _) = project();
    let change = |body: &Value| settings(&f.project, &Place::Project, Some(body));

    for (shift, own, body, args, refused) in [
        (
            "night",
            turned_on,
            &list_off,
            vec!["set-rule", CLAUDE_TOOLS, "--unset", "--scope", "project"],
            "in the armed shift night, agents.toolSelection.claude.tools would leave out Skill, Bash, PowerShell, which a worker on the claude host cannot run without; first give that shift a list of its own that holds them, or turn its selection off",
        ),
        (
            "other",
            short_list,
            &turn_on,
            vec!["set-rule", CLAUDE_ON, "true", "--scope", "project"],
            "in the armed shift other, agents.toolSelection.claude.tools would leave out Skill, PowerShell, which a worker on the claude host cannot run without; first give that shift a list of its own that holds them, or turn its selection off",
        ),
    ] {
        let armed = format!("shifts/{shift}/runtime/.shift-armed");
        f.file("rules.json", &project_rules(false, EVERY_NEEDED_TOOL));
        f.file("shifts/night/rules.json", "{}");
        f.file(&format!("shifts/{shift}/rules.json"), own);
        let before = shared_rules(&f);
        match change(body) {
            Err(PlansError::Refused(Some(why))) => assert_eq!(why, refused),
            other => panic!("{shift}: {other:?}"),
        }
        let why = agent_runs(&f, COORDINATOR, &args).expect_err("the shift's list would be short");
        assert!(why.contains(refused), "{why}");
        assert!(!why.contains("the last thing you write"), "{why}");
        assert_eq!(shared_rules(&f), before);

        // A change of another rule is not held up, nor is this one once the shift is over.
        change(&json!({ "name": "stallMax", "value": 3 })).expect("another rule is written");
        fs::remove_file(path(&f, &armed)).expect("disarmed");
        change(body).expect("written once the shift is over");
        f.file(&armed, "");
    }

    // A shift whose own list holds every needed tool keeps it whatever the project does.
    f.file("rules.json", &project_rules(false, EVERY_NEEDED_TOOL));
    f.file("shifts/other/rules.json", whole_list);
    change(&list_off).expect("written");
}

/// What an armed shift works by has the member settings it selected in it too: they answer before the
/// project's rules, and after the shift's own.
#[test]
fn a_project_change_is_checked_against_the_member_settings_of_an_armed_shift() {
    use nightshift_application::app::plans::{settings, PlansError};
    use nightshift_application::rules::settings_view::Place;

    let whole = format!(
        r#"{{"agents": {{"toolSelection": {{"claude": {{"tools": {EVERY_NEEDED_TOOL}}}}}}}}}"#
    );
    let (f, _) = project();
    let change = |body: &Value| settings(&f.project, &Place::Project, Some(body));
    f.file("shifts/night/runtime/member-settings", "lina\n");

    f.file("rules.json", &whole);
    f.file(
        "settings/lina.json",
        r#"{"agents": {"toolSelection": {"claude": {"enabled": true}}}}"#,
    );
    match change(&json!({ "name": CLAUDE_TOOLS, "reset": true })) {
        Err(PlansError::Refused(Some(why))) => {
            assert!(why.starts_with("in the armed shift night, "), "{why}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(shared_rules(&f), whole);

    f.file(
        "settings/lina.json",
        r#"{"agents": {"toolSelection": {"claude": {"tools": ["Bash"]}}}}"#,
    );
    f.file("shifts/night/rules.json", &whole);
    change(&json!({ "name": CLAUDE_ON, "value": true })).expect("the shift's own list answers");
}

/// The tool lists are checked, and the files that answer with them read, only for a change of the tool
/// selection, in whatever order the file written holds its keys. Beside a file that does not read, the
/// check holds up no other change, nor the app's reading of a rule. A change an armed shift has to
/// follow is still refused when that shift's file does not read, and each refusal names the file.
#[test]
fn the_tool_lists_are_checked_only_for_a_change_of_the_tool_selection() {
    use nightshift_application::app::plans::{settings, worktrees, PlansError};
    use nightshift_application::rules::rule_change::StatedBy;
    use nightshift_application::rules::settings_view::Place;

    let broken = r#"{"stallMax": 1,}"#;
    let refusal =
        |f: &Fixture, body: &Value| match settings(&f.project, &Place::Project, Some(body)) {
            Err(PlansError::Refused(Some(why))) => why,
            other => panic!("{body}: {other:?}"),
        };
    let (f, _) = project();
    let before = shared_rules(&f);
    f.file("shifts/other/rules.json", broken);
    for project in [
        before.as_str(),
        r#"{"agents": {"toolSelection": {"claude": {"tools": [], "enabled": false}}}}"#,
    ] {
        f.file("rules.json", project);
        match worktrees(&f.project, None, None) {
            Ok(read) => assert_eq!(read, (true, StatedBy::Nobody), "{project}"),
            Err(why) => panic!("{project}: {why:?}"),
        }
    }
    f.file("rules.json", &before);
    for body in [
        json!({ "name": "stallMax", "value": 3 }),
        json!({ "name": CLAUDE_TOOLS, "value": ["Skill", "Bash", "PowerShell"] }),
    ] {
        // The app says a path as the system writes it.
        let why = fixture_path(std::path::Path::new(&refusal(&f, &body)));
        assert!(
            why.contains("shifts/other/rules.json") && why.contains("trailing comma"),
            "{why}"
        );
    }
    assert_eq!(shared_rules(&f), before);

    let f = disarmed();
    f.file("rules.json", broken);
    f.file(
        "plans/delta/punch-list.md",
        "# Punch List — delta\n\n## Items\n\n- [ ] **1. One.**\n",
    );
    let plan = ["--scope", "plan", "--plan", "delta"];
    set_rule(&f, &[&["shift.hours", "5"][..], &plan].concat()).expect("the plan's own length");
    let why = set_rule(
        &f,
        &[&[CLAUDE_TOOLS, EVERY_NEEDED_TOOL][..], &plan].concat(),
    )
    .expect_err("the project's list does not read");
    assert!(
        why.contains("/rules.json cannot be read: trailing comma"),
        "{why}"
    );
    let own: Value = serde_json::from_str(
        &crate::support::read_record(path(&f, "plans/delta/rules.json"))
            .expect("the plan's rules read"),
    )
    .expect("the plan's rules parse");
    assert_eq!(own, json!({ "shift": { "hours": 5 } }));
}

/// A value the rules would not load with is put right by the command that sets it, for the project and
/// for a plan, and until then the app goes on reading the file's other rules.
#[test]
fn a_value_the_rules_would_not_load_with_can_be_set_right() {
    use nightshift_application::app::plans::worktrees;
    use nightshift_application::rules::rule_change::StatedBy;

    let f = disarmed();
    f.file(
        "plans/delta/punch-list.md",
        "# Punch List — delta\n\n## Items\n\n- [ ] **1. One.**\n",
    );
    let project = ("rules.json", &["--scope", "project"][..]);
    let plan = (
        "plans/delta/rules.json",
        &["--scope", "plan", "--plan", "delta"][..],
    );
    let selection = |tools: Value| json!({ "agents": { "toolSelection": { "claude": { "enabled": true, "tools": tools } } } });
    let word_for_a_list = selection(json!("Bash"));
    for (file, scope) in [plan, project] {
        for (unloadable, name, value, right) in [
            (
                json!({ "stallMax": -1 }),
                "stallMax",
                "3",
                json!({ "stallMax": 3 }),
            ),
            (
                word_for_a_list.clone(),
                CLAUDE_TOOLS,
                EVERY_NEEDED_TOOL,
                selection(json!(["Skill", "Bash", "PowerShell", "Read"])),
            ),
        ] {
            f.file(file, &unloadable.to_string());
            match worktrees(&f.project, None, None) {
                Ok(read) => assert_eq!(read, (true, StatedBy::Nobody), "{file}"),
                Err(why) => panic!("{file}: {why:?}"),
            }
            if let Err(why) = set_rule(&f, &[&[name, value], scope].concat()) {
                panic!("{file}: {name}: {why}");
            }
            let text = crate::support::read_record(path(&f, file)).expect("the rules read");
            let rules: Value = serde_json::from_str(&text).expect("the rules parse");
            assert_eq!(rules, right, "{file}");
        }

        f.file(file, &word_for_a_list.to_string());
        let why = set_rule(&f, &[&[CLAUDE_TOOLS, r#"["Bash"]"#], scope].concat())
            .expect_err("a list too short to work with");
        assert!(
            why.contains("leaves out Skill, PowerShell"),
            "{file}: {why}"
        );
        f.file(file, "{}");
    }
}

/// The settings screen says what `ns set-rule` says, for the project and for a plan's own rules.
#[test]
fn the_settings_screen_refuses_a_tool_list_as_set_rule_does() {
    use nightshift_application::app::plans::{settings, PlansError};
    use nightshift_application::rules::settings_view::Place;

    let f = disarmed();
    f.file(
        "plans/delta/punch-list.md",
        "# Punch List — delta\n\n## Items\n\n- [ ] **1. One.**\n",
    );
    let before = shared_rules(&f);
    let refused = "agents.toolSelection.claude.tools leaves out Skill, PowerShell, which a worker on the claude host cannot run without; add them to the list";
    for place in [Place::Project, Place::Plan("delta".to_owned())] {
        let body = json!({ "name": CLAUDE_TOOLS, "value": ["Bash", "Read"] });
        match settings(&f.project, &place, Some(&body)) {
            Err(PlansError::Refused(Some(why))) => assert_eq!(why, refused, "{place:?}"),
            other => panic!("{place:?}: {other:?}"),
        }
    }
    assert_eq!(shared_rules(&f), before);
    assert!(!path(&f, "plans/delta/rules.json").exists());
    let body = json!({ "name": CLAUDE_ON, "value": true });
    match settings(&f.project, &Place::Plan("delta".to_owned()), Some(&body)) {
        Err(PlansError::Refused(Some(why))) => {
            assert!(why.contains("leaves out Skill, Bash, PowerShell"), "{why}");
        }
        other => panic!("{other:?}"),
    }
    let body = json!({ "name": CLAUDE_TOOLS, "value": ["Skill", "Bash", "PowerShell"] });
    settings(&f.project, &Place::Plan("delta".to_owned()), Some(&body)).expect("written");
    let full =
        crate::support::read_record(path(&f, "plans/delta/rules.json")).expect("the rules read");

    // The plan's own list answers before the project's, which holds every needed tool.
    let body = json!({ "name": CLAUDE_TOOLS, "value": ["Skill", "Bash", "PowerShell", "Read"] });
    settings(&f.project, &Place::Project, Some(&body)).expect("written");
    let body = json!({ "name": CLAUDE_TOOLS, "value": ["Bash", "Read"] });
    match settings(&f.project, &Place::Plan("delta".to_owned()), Some(&body)) {
        Err(PlansError::Refused(Some(why))) => assert_eq!(why, refused),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        crate::support::read_record(path(&f, "plans/delta/rules.json")).expect("the rules read"),
        full
    );
}

#[test]
fn an_accepted_change_that_cannot_be_made_still_waits() {
    use nightshift_application::app::shift_actions::{answer_change, change, waiting_changes};
    let (f, _) = project();
    let hour_more = ["--hours", "1"].map(str::to_owned);
    change(&f.project, "night", "extend", &hour_more, false).expect("it waits for the person");
    let waiting = waiting_changes(&f.project, "night");
    assert_eq!(waiting.len(), 1);

    f.file("shifts/night/runtime/shift-policy.json", "{");
    answer_change(&f.project, "night", &waiting[0].id, true).expect_err("the policy is damaged");
    assert_eq!(waiting_changes(&f.project, "night"), waiting);
}

/// A person's change in the app's settings needs no further word, and every armed shift logs it.
#[test]
fn a_person_changes_how_they_are_asked_in_the_app() {
    let (f, _) = project();
    let asked = ["--mode", "ask", "--wait", "60"].map(str::to_owned);
    nightshift_application::app::plans::note_clicks(&f.project, &asked).expect("noted");
    let out = run(&f, &["ask-owner", "--mode", "ask", "--wait", "60"]).expect("made");
    assert!(
        out.contains("mode ask rules\nwaitMinutes 60 rules\n"),
        "{out}"
    );
    assert!(
        log(&f, "other").contains("askOwner.waitMinutes"),
        "{}",
        log(&f, "other")
    );
    assert!(
        run(&f, &["ask-owner", "--mode", "default"]).is_err(),
        "one click is one change"
    );
}

#[test]
fn a_secret_pattern_that_cannot_be_read_is_refused_and_named() {
    let f = Fixture::new("secret-pattern");
    f.file("state-version", "5\n");
    f.file("rules.json", "{}\n");
    for name in ["alsoTakeOutSecrets", "neverTakeOutSecrets"] {
        let refused =
            run(&f, &["set-rule", name, "ACME-[0-9", "--scope", "project"]).expect_err("broken");
        assert!(refused.contains("ACME-[0-9"), "{name}: {refused}");
        assert!(refused.contains(name), "{name}: {refused}");
        let kept = crate::support::read_record(f.project.join(".nightshift/rules.json"))
            .expect("the rules read");
        assert!(!kept.contains("ACME-[0-9"), "{kept}");
    }
}

fn snapshot_night(f: &Fixture) {
    let hook = command(
        f,
        &["start-preflight", "--phase", "snapshot"],
        &[("NIGHTSHIFT_SHIFT", "night")],
    );
    let (out, err, code) = execute(hook, Some(b""));
    assert_eq!(code, 0, "snapshot: {out}{err}");
}

fn table_of(f: &Fixture, shift: &str) -> String {
    let hook = command(
        f,
        &["shift-policy", "resolve", "--table"],
        &[("NIGHTSHIFT_SHIFT", shift)],
    );
    let (out, err, code) = execute(hook, Some(b""));
    assert_eq!(code, 0, "table: {out}{err}");
    out
}

/// A shift with no freeze still follows a project stallMax. A shift that copied its settings
/// keeps them; `--scope shift` still changes that shift. A new project ban still reaches it.
#[test]
fn a_project_stall_does_not_reach_a_shift_that_copied_its_settings() {
    let (f, _) = project();
    f.file(
        "rules.json",
        r#"{"elevation": {"daemons": {"policy": "deny"}, "sudo": {"policy": "deny"}}, "forbiddenCommands": "", "stallMax": 3}"#,
    );
    assert!(
        table_of(&f, "night").contains("stallMax=3 "),
        "a shift with no freeze still follows the project: {}",
        table_of(&f, "night")
    );

    snapshot_night(&f);
    assert!(
        path(&f, "shifts/night/runtime/settings-in-force.json").is_file(),
        "snapshot copies the settings"
    );
    f.file(
        "rules.json",
        r#"{"elevation": {"daemons": {"policy": "deny"}, "sudo": {"policy": "deny"}}, "forbiddenCommands": "", "stallMax": 4}"#,
    );
    assert!(
        table_of(&f, "night").contains("stallMax=3 "),
        "the frozen shift keeps its stall: {}",
        table_of(&f, "night")
    );

    owner_says(&f, COORDINATOR, "set stallMax to 5 for this shift");
    agent_runs(
        &f,
        COORDINATOR,
        &[
            "set-rule", "stallMax", "5", "--scope", "shift", "--shift", "night",
        ],
    )
    .expect("the shift's own stall");
    assert!(
        table_of(&f, "night").contains("stallMax=5 "),
        "{}",
        table_of(&f, "night")
    );
}
