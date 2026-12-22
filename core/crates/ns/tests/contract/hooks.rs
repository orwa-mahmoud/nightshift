//! The small hooks answer as the shell's do: the typed command closing the plan room, the
//! session-start reminder after a compaction, the plan-room reminder and exit on a prompt, and the
//! owner's session end, each on the cases that act and the ones that must stay silent.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_hook, native_hook, Fixture, HookCall};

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
    f.file("state-version", "4\n");
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
}

fn room(f: &Fixture, bound: &str) {
    f.file("state-version", "4\n");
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
        "start-startup",
        armed,
        &call(
            "claude",
            "session-start",
            r#"{"session_id":"s1","source":"startup"}"#,
            &env,
        ),
        &normal,
    );
    compare_hook(
        "start-other-session",
        armed,
        &call(
            "claude",
            "session-start",
            r#"{"session_id":"s2","source":"compact"}"#,
            &env,
        ),
        &normal,
    );
    compare_hook(
        "start-unarmed",
        |f| f.file("state-version", "4\n"),
        &call(
            "claude",
            "session-start",
            r#"{"session_id":"s1","source":"compact"}"#,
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
