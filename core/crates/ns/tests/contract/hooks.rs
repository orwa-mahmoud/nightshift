//! The small hooks answer as the shell's do: the typed command closing the plan room, the
//! session-start reminder after a compaction, the plan-room reminder and exit on a prompt, and the
//! owner's session end, each on the cases that act and the ones that must stay silent.

use std::path::Path;
use std::process::Command;

use regex::Regex;
use serde_json::json;

use crate::support::{compare_hook, native_hook, run, Fixture, HookCall};

fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>");
    Regex::new(r"(?m)^[0-9]{9,11}(\t|$)")
        .expect("compiles")
        .replace_all(&t, "<epoch>$1")
        .into_owned()
}

fn claude(project: &Path) -> Vec<(String, String)> {
    vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())]
}

fn codex(project: &Path) -> Vec<(String, String)> {
    vec![("CODEX_PROJECT_DIR".into(), project.display().to_string())]
}

fn revival(project: &Path) -> Vec<(String, String)> {
    let mut v = claude(project);
    v.push(("NIGHTSHIFT_REVIVAL".into(), "1".into()));
    v
}

const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. Open one.** <!-- id: aa11 -->\n- [x] **2. Done.** <!-- id: bb22 -->\n";

/// An armed run whose session record names conversation `s1`.
fn armed(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
}

fn room(f: &Fixture, bound: &str) {
    f.file("state-version", "5\n");
    f.file(
        "runtime/plan-room",
        &format!("{bound}\nclaude\n1797000000\n"),
    );
}

fn call<'a>(
    host: &'a str,
    hook: &'a str,
    payload: &'a str,
    env: &'a dyn Fn(&Path) -> Vec<(String, String)>,
) -> HookCall<'a> {
    HookCall {
        host,
        hook,
        payload,
        env,
    }
}

#[test]
fn the_typed_command_closes_the_room() {
    let env = claude;
    compare_hook(
        "expand-start",
        |f| room(f, "s1"),
        &call(
            "claude",
            "prompt-expansion",
            r#"{"session_id":"s1","command_name":"nightshift:start"}"#,
            &env,
        ),
        &normal,
    );
    compare_hook(
        "expand-exit",
        |f| room(f, ""),
        &call(
            "claude",
            "prompt-expansion",
            r#"{"session_id":"s1","command_name":"nightshift:plan-exit"}"#,
            &env,
        ),
        &normal,
    );
    compare_hook(
        "expand-other",
        |f| room(f, "s1"),
        &call(
            "claude",
            "prompt-expansion",
            r#"{"session_id":"s1","command_name":"nightshift:status"}"#,
            &env,
        ),
        &normal,
    );
    compare_hook(
        "expand-no-room",
        armed,
        &call(
            "claude",
            "prompt-expansion",
            r#"{"session_id":"s1","command_name":"nightshift:start"}"#,
            &env,
        ),
        &normal,
    );
}

#[test]
fn a_compaction_reloads_the_contract() {
    let env = claude;
    let with_receipt = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/receipts/01-open-one-aa11.md",
            "# 1. Open one.\n",
        );
        // What it is told about decisions has a test of its own.
        f.file(
            "rules.json",
            r#"{ "conversations": { "recordDecisions": false } }"#,
        );
    };
    compare_hook(
        "start-compact",
        with_receipt,
        &call(
            "claude",
            "session-start",
            r#"{"session_id":"s1","source":"compact"}"#,
            &env,
        ),
        &normal,
    );
    compare_hook(
        "start-resume",
        armed,
        &call(
            "claude",
            "session-start",
            r#"{"session_id":"s1","source":"resume"}"#,
            &env,
        ),
        &normal,
    );
    compare_hook(
        "start-not-json",
        armed,
        &call("claude", "session-start", "not json {", &env),
        &normal,
    );
}

/// A conversation, one that works a shift too, is told how a decision is recorded as it starts and after a
/// compaction, never when it goes on with the words it was told, and never where the project turned
/// that off. A subagent is told nothing of it.
#[test]
fn a_conversation_is_told_once_how_a_decision_is_recorded() {
    let f = Fixture::new("start-decisions");
    f.file("state-version", "5\n");
    let none = |_: &Path| Vec::new();
    let of_shift = |_: &Path| vec![("NIGHTSHIFT_SHIFT".to_owned(), "night".to_owned())];
    let said = |host: &str, payload: &str, env: &dyn Fn(&Path) -> Vec<(String, String)>| {
        let (out, err, code) = native_hook(&f, &call(host, "session-start", payload, env));
        assert_eq!(code, 0, "{err}");
        out
    };
    let told = |out: &str, at: &str| {
        let reply: serde_json::Value = serde_json::from_str(out).expect("one reply");
        reply
            .pointer(at)
            .and_then(|text| text.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let of = |source: &str| {
        serde_json::json!({ "session_id": "s1", "source": source, "cwd": "<project>" }).to_string()
    };
    for host in ["claude", "codex"] {
        for source in ["startup", "clear", "compact"] {
            let out = said(host, &of(source), &none);
            let text = told(&out, "/hookSpecificOutput/additionalContext");
            assert!(text.contains("decide record"), "{host} {source}: {out}");
            assert!(text.contains("--asked-to-choose"), "{host} {source}: {out}");
            assert!(text.contains("draft new"), "{host} {source}: {out}");
        }
        for source in ["resume", "fork"] {
            assert_eq!(said(host, &of(source), &none), "", "{host} {source}");
        }
    }
    // Cursor names no source, and tells a command of no conversation, so the words name it.
    let started =
        serde_json::json!({ "conversation_id": "c-77", "workspace_roots": ["<project>"] })
            .to_string();
    let out = said("cursor", &started, &none);
    assert!(
        told(&out, "/additional_context").contains("--conversation c-77")
            && told(&out, "/additional_context").contains("--asked-to-choose"),
        "{out}"
    );

    armed(&f);
    let out = said("claude", &of("startup"), &of_shift);
    assert!(out.contains("decide record"), "{out}");
    let out = said("claude", &of("compact"), &none);
    assert!(
        out.contains("reload the nightshift skill") && out.contains("decide record"),
        "{out}"
    );
    let subagent = of("startup").replace("\"cwd\"", "\"agent_id\":\"a1\",\"cwd\"");
    assert_eq!(said("claude", &subagent, &none), "");
    let beside = of("compact").replace("s1", "s2");
    let out = said("claude", &beside, &none);
    assert!(out.contains("decide record"), "{out}");
    assert!(!out.contains("reload the nightshift skill"), "{out}");

    f.file(
        "rules.json",
        r#"{ "conversations": { "recordDecisions": false } }"#,
    );
    assert_eq!(said("claude", &of("startup"), &none), "");
}

#[test]
fn a_prompt_reminds_and_leaves_the_room() {
    let (c, x) = (claude, codex);
    compare_hook(
        "submit-reminder",
        |f| room(f, "s1"),
        &call(
            "claude",
            "prompt-submit",
            r#"{"session_id":"s1","prompt":"what next?"}"#,
            &c,
        ),
        &normal,
    );
    compare_hook(
        "submit-other-session",
        |f| room(f, "s1"),
        &call(
            "claude",
            "prompt-submit",
            r#"{"session_id":"s2","prompt":"what next?"}"#,
            &c,
        ),
        &normal,
    );
    compare_hook(
        "submit-claude-exit",
        |f| room(f, "s1"),
        &call(
            "claude",
            "prompt-submit",
            r#"{"session_id":"s1","prompt":"/nightshift:start"}"#,
            &c,
        ),
        &normal,
    );
    compare_hook(
        "submit-codex-exit",
        |f| room(f, "s1"),
        &call(
            "codex",
            "prompt-submit",
            r#"{"session_id":"s1","prompt":"$nightshift:plan-exit please"}"#,
            &x,
        ),
        &normal,
    );
    compare_hook(
        "submit-armed",
        armed,
        &call(
            "claude",
            "prompt-submit",
            r#"{"session_id":"s1","prompt":"go on"}"#,
            &c,
        ),
        &normal,
    );
}

#[test]
fn only_the_owner_ends_the_session() {
    let (c, r) = (claude, revival);
    compare_hook(
        "end-clear",
        armed,
        &call(
            "claude",
            "session-end",
            r#"{"session_id":"s1","reason":"clear"}"#,
            &c,
        ),
        &normal,
    );
    compare_hook(
        "end-other-reason",
        armed,
        &call(
            "claude",
            "session-end",
            r#"{"session_id":"s1","reason":"other"}"#,
            &c,
        ),
        &normal,
    );
    compare_hook(
        "end-no-reason",
        armed,
        &call("claude", "session-end", r#"{"session_id":"s1"}"#, &c),
        &normal,
    );
    compare_hook(
        "end-other-session",
        armed,
        &call(
            "claude",
            "session-end",
            r#"{"session_id":"s2","reason":"logout"}"#,
            &c,
        ),
        &normal,
    );
    compare_hook(
        "end-revival",
        armed,
        &call(
            "claude",
            "session-end",
            r#"{"session_id":"s1","reason":"clear"}"#,
            &r,
        ),
        &normal,
    );
    let done = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [x] **1. Done.**\n",
        );
        // Finished: its ticked item's receipt holds what the worker wrote.
        f.file(
            "shifts/night/receipts/1-done.md",
            "# 1. Done.\n\nShipped the one item.\n",
        );
    };
    compare_hook(
        "end-all-ticked",
        done,
        &call(
            "claude",
            "session-end",
            r#"{"session_id":"s1","reason":"clear"}"#,
            &c,
        ),
        &normal,
    );
}

/// A shift with every box ticked that the clock-out gate still holds, for a ticked item's receipt
/// or for its blocking evidence, is not over: its owner's close is recorded as for open work, so
/// the watchman stands down.
#[test]
fn the_owners_close_of_a_shift_held_at_done_is_recorded() {
    let c = claude;
    let held_for_its_receipt = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n",
        );
    };
    let held_for_its_evidence = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n  - Evidence: `ledger.csv` check: block\n",
        );
        f.file(
            "shifts/night/receipts/01-done-aa11.md",
            "# 1. Done.\n\nShipped the one item.\n",
        );
    };
    let close = call(
        "claude",
        "session-end",
        r#"{"session_id":"s1","reason":"clear"}"#,
        &c,
    );
    compare_hook(
        "end-held-for-receipt",
        held_for_its_receipt,
        &close,
        &normal,
    );
    compare_hook(
        "end-held-for-evidence",
        held_for_its_evidence,
        &close,
        &normal,
    );
}

#[test]
fn unknown_hosts_and_hooks_are_refused() {
    let env = claude;
    compare_hook(
        "no-host",
        armed,
        &call("nohost", "session-end", "{}", &env),
        &normal,
    );
    compare_hook(
        "no-hook",
        armed,
        &call("claude", "nohook", "{}", &env),
        &normal,
    );
    compare_hook(
        "run-hook",
        armed,
        &call("claude", "run", "{}", &env),
        &normal,
    );
}

/// Every hook of every host, in a folder that was never set up: nothing is made in it, and the
/// host is known to run its hooks from then on.
#[test]
fn a_folder_that_was_never_set_up_stays_as_it_was() {
    let f = Fixture::new("hooks-elsewhere");
    let state = f.project.join(".nightshift");
    std::fs::remove_dir(&state).expect("the fixture's state folder was empty");
    let nowhere = |_: &Path| Vec::new();
    for (host, payload) in [
        (
            "codex",
            r#"{"session_id":"s1","cwd":"<project>","prompt":"hello","tool_name":"Bash","tool_input":{"command":"ls"}}"#,
        ),
        (
            "antigravity",
            r#"{"conversationId":"s1","cwd":"<project>","lastUserInput":"hello","toolCall":{"name":"run_command","args":{"CommandLine":"ls"}}}"#,
        ),
    ] {
        for hook in ["prompt-submit", "hardhat", "pulse", "clock-out-gate"] {
            let (_, said, code) = native_hook(&f, &call(host, hook, payload, &nowhere));
            assert_eq!((said.as_str(), code), ("", 0), "{host} {hook}");
            assert!(!state.exists(), "{host} {hook} made the state folder");
        }
        let seen = std::fs::read_to_string(f.project.join(".home/.config/nightshift/hooks-seen"))
            .expect("the record is written");
        assert!(seen.contains(&format!("{host}\t")), "{seen}");
    }
}

fn signing_on(f: &Fixture) {
    let folder = f.project.join(".home/.config/nightshift");
    std::fs::create_dir_all(&folder).expect("the user folder is made");
    std::fs::write(
        folder.join("person.json"),
        r#"{"name":"Ada","signWhatIDo":true,"signDecisions":true,"signPlans":true,"signStarts":true,"signReviews":true}"#,
    )
    .expect("the setting is written");
}

fn ns(f: &Fixture, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(args)
        .env("CLAUDE_PROJECT_DIR", &f.project)
        .env("CLAUDE_CODE_SESSION_ID", "s1")
        .env("NIGHTSHIFT_KEYCHAIN", "memory")
        .env("NIGHTSHIFT_HOST", "claude");
    run(command, f, None)
}

fn sign_asks(f: &Fixture) -> Vec<String> {
    let dir = f.project.join(".nightshift/runtime/sign-asks");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| Path::new(n).extension().is_some_and(|e| e == "json"))
        .collect()
}

#[test]
fn signing_off_asks_nothing_and_makes_no_key() {
    let f = Fixture::new("sign-ask-off");
    f.file("state-version", "5\n");
    std::fs::write(f.project.join("note.md"), "one\n").expect("the file is written");
    let (_, err, code) = ns(
        &f,
        &[
            "sign-ask",
            "--action",
            "decision.approve",
            "--target",
            "file:note.md",
            "--outcome",
            "approved",
            "--question",
            "Sign this approval?",
        ],
    );
    assert_ne!(code, 0, "{err}");
    assert!(sign_asks(&f).is_empty(), "{:?}", sign_asks(&f));
    assert!(!f.project.join(".home/.config/nightshift/keys").exists());
    let (said, err, code) = native_hook(
        &f,
        &call(
            "claude",
            "prompt-submit",
            r#"{"session_id":"s1","prompt":"yes"}"#,
            &claude,
        ),
    );
    assert_eq!((said.as_str(), err.as_str(), code), ("", "", 0));
    assert_eq!(sign_asks(&f), [] as [std::string::String; 0]);
}

#[test]
fn signing_on_keeps_the_shown_act() {
    let f = Fixture::new("sign-ask-on");
    f.file("state-version", "5\n");
    std::fs::write(f.project.join("note.md"), "one\n").expect("the file is written");
    signing_on(&f);
    let (out, err, code) = ns(
        &f,
        &[
            "sign-ask",
            "--action",
            "decision.approve",
            "--target",
            "file:note.md",
            "--outcome",
            "approved",
            "--question",
            "Sign this approval?",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(out.trim(), "Sign this approval?");
    let kept = sign_asks(&f);
    assert!(kept.iter().any(|n| n.starts_with("shown-")), "{kept:?}");
}

#[cfg(unix)]
fn host_prompt(
    f: &Fixture,
    host: &str,
    bin: &str,
    project_env: &str,
    payload: &serde_json::Value,
) -> (String, i32) {
    use std::os::unix::fs::symlink;
    use std::process::Stdio;
    let home = f.project.join(".home/host");
    if home.exists() {
        crate::support::clean(&home);
    }
    std::fs::create_dir_all(&home).expect("a folder");
    symlink("/bin/sh", home.join(bin)).expect("linked");
    crate::support::write_record(home.join("payload"), payload.to_string()).expect("the payload");
    let script = format!(
        r#"while [ "$(ps -o ppid= -p $$ | tr -d ' ')" = "$OPENER" ]; do sleep 0.05; done
"$NS" hook {host} prompt-submit < payload > out 2> err
echo $? > status.part
mv status.part status"#
    );
    let mut opener = Command::new("/bin/sh");
    // The script is a file: words such as `-p` in the host's own command line would say that it
    // answers one request and exits.
    crate::support::write_record(home.join("host.sh"), script).expect("the script");
    opener.args(["-c", &format!("OPENER=$$ ./{bin} host.sh &")]);
    opener
        .env("NS", env!("CARGO_BIN_EXE_ns"))
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env(project_env, &f.project)
        .current_dir(&home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::support::without_worker_marks(&mut opener);
    let left = opener.status().expect("the host opens");
    assert!(left.success());
    let read = |name: &str| crate::support::read_record(home.join(name)).unwrap_or_default();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !home.join("status").exists() {
        assert!(
            std::time::Instant::now() < end,
            "it never ended: {}",
            read("err")
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    (
        read("err"),
        read("status").trim().parse().expect("a status"),
    )
}

#[cfg(unix)]
fn recorded(transcript: &Path, role: &str, text: &str) {
    recorded_as(transcript, role, text, false);
}

#[cfg(unix)]
fn recorded_as(transcript: &Path, role: &str, text: &str, cursor: bool) {
    let text = if cursor && role == "user" {
        format!("<timestamp>now</timestamp>\n<user_query>\n{text}\n</user_query>")
    } else {
        text.to_owned()
    };
    let line = json!({
        "type": role,
        "timestamp": nightshift_application::system::clock::utc_moment(),
        "message": { "role": role, "content": [{ "type": "text", "text": text }] },
    });
    let before = crate::support::read_record(transcript).unwrap_or_default();
    crate::support::write_record(transcript, format!("{before}{line}\n")).expect("the record");
}

#[cfg(unix)]
fn asked(f: &Fixture) {
    f.file("state-version", "5\n");
    std::fs::write(f.project.join("note.md"), "one\n").expect("the file is written");
    signing_on(f);
    let (_, err, code) = ns(
        f,
        &[
            "sign-ask",
            "--action",
            "decision.approve",
            "--target",
            "file:note.md",
            "--outcome",
            "approved",
            "--question",
            "Sign this approval?",
        ],
    );
    assert_eq!(code, 0, "{err}");
}

#[cfg(unix)]
fn has_pass(f: &Fixture) -> bool {
    sign_asks(f).iter().any(|n| n.starts_with("pass-"))
}

#[cfg(unix)]
fn prompt_ended(
    f: &Fixture,
    host: &str,
    bin: &str,
    project_env: &str,
    payload: &serde_json::Value,
) {
    let (err, code) = host_prompt(f, host, bin, project_env, payload);
    assert_eq!((code, err.as_str()), (0, ""));
}

#[cfg(unix)]
#[test]
fn a_codex_yes_after_the_shown_question_binds() {
    let question = "Sign this approval?";
    let f = Fixture::new("sign-ask-yes");
    asked(&f);
    let transcript = f.project.join("s1.jsonl");
    recorded(&transcript, "user", "hello");
    recorded(&transcript, "assistant", question);
    prompt_ended(
        &f,
        "codex",
        "codex",
        "CODEX_PROJECT_DIR",
        &json!({
            "session_id": "s1",
            "prompt": "yes",
            "cwd": f.project,
            "transcript_path": transcript,
        }),
    );
    recorded(&transcript, "user", "yes");
    assert!(has_pass(&f), "{:?}", sign_asks(&f));
}

#[cfg(unix)]
#[test]
fn a_claude_yes_after_the_shown_question_binds() {
    let question = "Sign this approval?";
    let f = Fixture::new("sign-ask-claude");
    asked(&f);
    let transcript = f.project.join("s1.jsonl");
    recorded(&transcript, "assistant", question);
    prompt_ended(
        &f,
        "claude",
        "claude",
        "CLAUDE_PROJECT_DIR",
        &json!({
            "session_id": "s1",
            "prompt": "yes",
            "cwd": f.project,
            "transcript_path": transcript,
        }),
    );
    recorded(&transcript, "user", "yes");
    assert!(has_pass(&f), "{:?}", sign_asks(&f));
}

/// The person's words in a chat, recorded by the agent, whose question they answer with `answer` after
/// `between`: what `ns sign-ask --answered` says then, and how the record's signatures stand.
#[cfg(unix)]
fn answered_with(name: &str, answer: &str, between: impl FnOnce(&Fixture)) -> (String, String) {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    crate::decide::ready_to_sign(&f);
    let (out, err, code) = ns(
        &f,
        &[
            "decide",
            "record",
            "--title",
            "Dates",
            "--decision",
            "All dates are in UTC.",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let told = out
        .lines()
        .find(|l| l.starts_with("sign "))
        .expect("the question");
    let question =
        &told[told.find("Sign this").expect("it starts")..=told.find('?').expect("it ends")];
    assert!(question.contains("All dates are in UTC."), "{question}");
    let transcript = f.project.join("s1.jsonl");
    recorded(&transcript, "assistant", question);
    between(&f);
    prompt_ended(
        &f,
        "claude",
        "claude",
        "CLAUDE_PROJECT_DIR",
        &json!({ "session_id": "s1", "prompt": answer, "cwd": f.project, "transcript_path": transcript }),
    );
    recorded(&transcript, "user", answer);
    let (out, err, _) = ns(&f, &["sign-ask", "--answered"]);
    let (verified, _, _) = ns(&f, &["verify"]);
    (format!("{out}{err}"), verified)
}

#[cfg(unix)]
#[test]
fn a_decision_said_in_a_chat_is_signed_as_the_person_after_their_yes_and_only_as_shown() {
    let own = "signed with Ana's trusted key";
    let agents = "signed by an agent";
    let (said, verified) = answered_with("sign-said-yes", "yes", |_| {});
    assert!(said.starts_with("ok signed decision:"), "{said}");
    assert!(
        verified.contains(own) && verified.contains(agents),
        "{verified}"
    );
    let (said, verified) = answered_with("sign-said-later", "not now", |_| {});
    assert!(!said.contains("ok signed"), "{said}");
    assert!(
        !verified.contains(own) && verified.contains(agents),
        "{verified}"
    );
    let (said, verified) = answered_with("sign-said-changed", "yes", |f| {
        let folder = f.project.join(".nightshift/inbox/decisions");
        let file = std::fs::read_dir(folder)
            .expect("the decisions")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| p.to_string_lossy().contains("dates"))
            .expect("the decision");
        let text = crate::support::read_record(&file).expect("it reads");
        crate::support::write_record(&file, text.replace("in UTC", "in local time"))
            .expect("written");
    });
    assert!(!said.contains("ok signed"), "{said}");
    assert!(!verified.contains(own), "{verified}");
    // What the agent signed is no longer what the decision says.
    assert!(
        verified
            .lines()
            .any(|l| l.starts_with("stale") && l.contains("decision.record")),
        "{verified}"
    );
}

/// Cursor names no conversation to the commands it runs; the app that started it does.
#[test]
fn an_agent_whose_host_names_no_conversation_asks_in_the_apps_own_chat() {
    let recorded = |chat: Option<&str>| {
        let f = Fixture::new("sign-app-chat");
        f.file("state-version", "5\n");
        crate::decide::ready_to_sign(&f);
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(["decide", "record", "--title", "Dates"])
            .args(["--decision", "All dates are in UTC."])
            .env("CURSOR_PROJECT_DIR", &f.project)
            .env("CURSOR_AGENT", "1")
            .env("NIGHTSHIFT_KEYCHAIN", "memory");
        if let Some(chat) = chat {
            command.env("NIGHTSHIFT_CHAT", chat);
        }
        let (out, err, code) = run(command, &f, None);
        assert_eq!(code, 0, "{out}{err}");
        (out, err)
    };
    let (out, err) = recorded(Some("chat-1"));
    assert!(out.contains("Sign this as you:"), "{out}{err}");
    let (out, err) = recorded(None);
    assert!(!out.contains("Sign this as you:"), "{out}");
    assert!(err.contains("--conversation"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_chat_answer_other_than_yes_does_not_bind() {
    let question = "Sign this approval?";
    let f = Fixture::new("sign-ask-other");
    asked(&f);
    let transcript = f.project.join("s1.jsonl");
    recorded(&transcript, "assistant", question);
    prompt_ended(
        &f,
        "codex",
        "codex",
        "CODEX_PROJECT_DIR",
        &json!({
            "session_id": "s1",
            "prompt": "later",
            "cwd": f.project,
            "transcript_path": transcript,
        }),
    );
    recorded(&transcript, "user", "later");
    assert!(!has_pass(&f), "{:?}", sign_asks(&f));
}

#[cfg(unix)]
#[test]
fn an_agents_own_yes_does_not_bind() {
    let question = "Sign this approval?";
    let f = Fixture::new("sign-ask-agent-yes");
    asked(&f);
    let transcript = f.project.join("s1.jsonl");
    recorded(&transcript, "assistant", question);
    recorded(&transcript, "assistant", "yes");
    assert!(!has_pass(&f), "{:?}", sign_asks(&f));
    let (said, err, code) = native_hook(
        &f,
        &call(
            "claude",
            "prompt-submit",
            r#"{"session_id":"s1","prompt":"yes"}"#,
            &claude,
        ),
    );
    assert_eq!((said.as_str(), err.as_str(), code), ("", "", 0));
    assert!(!has_pass(&f), "{:?}", sign_asks(&f));
}

#[cfg(unix)]
#[test]
fn a_yes_after_the_shown_file_changed_does_not_bind() {
    let question = "Sign this approval?";
    let f = Fixture::new("sign-ask-moved");
    asked(&f);
    std::fs::write(f.project.join("note.md"), "two\n").expect("the file is written");
    let transcript = f.project.join("s1.jsonl");
    recorded(&transcript, "assistant", question);
    prompt_ended(
        &f,
        "codex",
        "codex",
        "CODEX_PROJECT_DIR",
        &json!({
            "session_id": "s1",
            "prompt": "yes",
            "cwd": f.project,
            "transcript_path": transcript,
        }),
    );
    recorded(&transcript, "user", "yes");
    assert!(!has_pass(&f), "{:?}", sign_asks(&f));
}

#[cfg(unix)]
#[test]
fn a_cursor_yes_with_the_shown_question_binds() {
    let question = "Sign this approval?";
    let f = Fixture::new("sign-ask-cursor");
    asked(&f);
    let transcript = f.project.join("s1.jsonl");
    recorded_as(&transcript, "assistant", question, true);
    prompt_ended(
        &f,
        "cursor",
        "agent",
        "CURSOR_PROJECT_DIR",
        &json!({
            "session_id": "s1",
            "prompt": "yes",
            "cwd": f.project,
            "transcript_path": transcript,
        }),
    );
    recorded_as(&transcript, "user", "yes", true);
    assert!(has_pass(&f), "{:?}", sign_asks(&f));
}

#[cfg(unix)]
#[test]
fn a_cursor_yes_without_a_transcript_does_not_bind() {
    let f = Fixture::new("sign-ask-cursor-bare");
    asked(&f);
    prompt_ended(
        &f,
        "cursor",
        "agent",
        "CURSOR_PROJECT_DIR",
        &json!({
            "session_id": "s1",
            "prompt": "yes",
            "cwd": f.project,
        }),
    );
    assert!(!has_pass(&f), "{:?}", sign_asks(&f));
}

#[cfg(unix)]
#[test]
fn an_antigravity_yes_does_not_bind() {
    let f = Fixture::new("sign-ask-antigravity");
    asked(&f);
    prompt_ended(
        &f,
        "antigravity",
        "agy",
        "NIGHTSHIFT_PROJECT_DIR",
        &json!({
            "conversationId": "s1",
            "lastUserInput": "yes",
            "cwd": f.project,
        }),
    );
    assert!(!has_pass(&f), "{:?}", sign_asks(&f));
    prompt_ended(
        &f,
        "antigravity",
        "agy",
        "NIGHTSHIFT_PROJECT_DIR",
        &json!({
            "conversationId": "s1",
            "lastUserInput": "yes",
            "cwd": f.project,
        }),
    );
    assert!(!has_pass(&f), "{:?}", sign_asks(&f));
}
