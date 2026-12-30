//! The plan room's verbs answer as the shell does: `plan-enter` opening a room and listing the
//! record, threads, waiting plans and review, or finding one open; `plan-exit` closing it or
//! finding none; `plan-record` reading a plan's record and adding attributed lines; and every
//! refusal and usage error.

use std::process::Command;

use regex::Regex;

use crate::support::{
    compare_writes_as, compare_writes_named, native_hook, project_args, Fixture, HookCall,
};

fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>");
    Regex::new(r"(?m)(^|open since )[0-9]{9,11}$")
        .expect("compiles")
        .replace_all(&t, "$1<epoch>")
        .into_owned()
}

fn git(f: &Fixture, a: &[&str]) {
    let ok = Command::new("git")
        .args(a)
        .current_dir(&f.project)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .expect("git")
        .success();
    assert!(ok, "git {a:?}");
}

const PLAN: &str = "# Punch List — Fast start\n\n## Shift contract\n\n- Work.\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n- [x] **2. Two.**\n- [ ] **3. Three.**\n";

/// A site with a run, staged plans, decision threads and things to review.
fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. Open one.** <!-- id: aa11 -->\n- [-] **2. Stopped.**\n  - Stopped: no\n- [x] **3. Done.**\n",
    );
    f.file("plans/fast-start/punch-list.md", PLAN);
    f.file(
        "plans/b-plan/punch-list.md",
        "no title\n\n## Items\n\n- [ ] x\n",
    );
    f.file(
        "plans/fast-start/plan-record.md",
        "# Record — Fast start\n\n- proposed · Ana · 2026-12-01 10:00 · revision abc.def.123\n- approved · revision abc.def.124\n- started · Bo · 2026-12-02 · run night · revision r1\n- noted · x · y · z\n",
    );
    f.file(
        "staging/decisions/flags.md",
        "# Flags\n\n- Which flag name? · captured in item 3\n- Keep the old one?\n",
    );
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- **Pick a name**\n- Answered · fixed in abc\n",
    );
    f.file("shifts/night/inbox/snag-log.md", "# Snags\n\n- one snag\n");
    f.file("shifts/night/receipts/morning-2026-12-11.md", "# Morning\n");
    f.file("shifts/night/receipts/morning-2026-12-12.md", "# Morning\n");
    f.file("shifts/night/receipts/README.md", "# Receipts\n");
    f.file(".gitignore", "run/\n");
    git(f, &["init", "-q", "-b", "main"]);
    git(f, &["config", "user.name", "Owner Name"]);
}

fn night(verb: &str, name: &str, build: &dyn Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_named(
        verb,
        name,
        Some("night"),
        build,
        project_args(rest),
        &normal,
    );
}

#[test]
fn plan_enter_and_exit_answer_as_the_shell_does() {
    night("plan-enter", "pe-fresh", &site, &[]);
    night("plan-enter", "pe-codex", &site, &["--host", "codex"]);
    let open = |f: &Fixture| {
        site(f);
        f.file("runtime/plan-room", "conv-9\nclaude\n1\n");
    };
    night("plan-enter", "pe-open", &open, &[]);
    let waiting = |f: &Fixture| {
        site(f);
        f.file("runtime/plan-room", "\nclaude\n1\n");
        f.file("shifts/night/runtime/.shift-armed", "");
    };
    night("plan-enter", "pe-waiting", &waiting, &[]);
    let bare = |f: &Fixture| f.file("state-version", "5\n");
    night("plan-enter", "pe-bare", &bare, &[]);
    night("plan-exit", "px-open", &open, &[]);
    night("plan-exit", "px-closed", &site, &[]);
    for (name, rest) in [
        ("pe-unknown-host", &["--host", "nobody"][..]),
        ("pe-bogus", &["--bogus"][..]),
        ("pe-help", &["--help"][..]),
        ("pe-no-value", &["--host"][..]),
    ] {
        night("plan-enter", name, &site, rest);
    }
    for (name, rest) in [("px-bogus", &["--bogus"][..]), ("px-help", &["-h"][..])] {
        night("plan-exit", name, &site, rest);
    }
    for verb in ["plan-enter", "plan-exit"] {
        compare_writes_as(verb, &format!("{verb}-none"), site, |_| Vec::new(), &normal);
        compare_writes_as(
            verb,
            &format!("{verb}-no-state"),
            |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
            project_args(&[]),
            &normal,
        );
        compare_writes_as(
            verb,
            &format!("{verb}-bad-link"),
            |f| f.file(".nightshift-link", "relative\n"),
            project_args(&[]),
            &normal,
        );
    }
}

#[test]
fn plan_record_answers_as_the_shell_does() {
    for (name, rest) in [
        ("pr-read", &["--plan", "Fast start"][..]),
        (
            "pr-add",
            &[
                "--plan",
                "fast-start",
                "--action",
                "approved",
                "--by",
                "Cy",
                "--shift",
                "night",
                "--note",
                "looks\nright",
            ][..],
        ),
        (
            "pr-git-name",
            &["--plan", "fast-start", "--action", "reviewed"][..],
        ),
        (
            "pr-new-record",
            &["--plan", "b-plan", "--action", "proposed", "--by", "Di"][..],
        ),
        (
            "pr-separator",
            &[
                "--plan",
                "fast-start",
                "--action",
                "proposed",
                "--by",
                "a · b",
            ][..],
        ),
        (
            "pr-blank-name",
            &["--plan", "fast-start", "--action", "proposed", "--by", " "][..],
        ),
        ("pr-no-plan", &["--plan", "missing"][..]),
        ("pr-no-letters", &["--plan", "!!!"][..]),
        (
            "pr-bad-action",
            &["--plan", "fast-start", "--action", "started"][..],
        ),
        ("pr-no-plan-flag", &[][..]),
        ("pr-bogus", &["--bogus", "x"][..]),
        ("pr-help", &["--help"][..]),
        ("pr-no-value", &["--plan"][..]),
    ] {
        night("plan-record", name, &site, rest);
    }
    let legacy = |f: &Fixture| f.file("punch-list.md", "## Items\n");
    compare_writes_as(
        "plan-record",
        "pr-legacy",
        legacy,
        project_args(&["--plan", "x"]),
        &normal,
    );
    compare_writes_as(
        "plan-record",
        "pr-bad-link",
        |f| f.file(".nightshift-link", "relative\n"),
        project_args(&["--plan", "x"]),
        &normal,
    );
}

/// `ns plan-write` with `rest` after the project; its output and exit.
fn plan_write(f: &Fixture, rest: &[&str]) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("plan-write")
        .arg("--project")
        .arg(&f.project)
        .args(rest);
    let (out, _, code) = crate::support::execute(command, None);
    (out, code)
}

#[test]
fn plan_write_replaces_the_plan_only_from_the_revision_it_was_read_at() {
    let f = Fixture::new("plan-write");
    site(&f);
    let plan = f.project.join(".nightshift/plans/fast-start/punch-list.md");
    let held = || crate::support::read_record(&plan).expect("the plan reads");
    let read = nightshift_application::planning::plan_record::revision(&held());
    let first = f.project.join("first.md");
    let second = f.project.join("second.md");
    let mine = PLAN.replace("- Work.", "- Work carefully.");
    std::fs::write(&first, &mine).unwrap();
    std::fs::write(&second, PLAN.replace("- Work.", "- Work fast.")).unwrap();
    // The first writer read the plan at its revision: its text is written.
    let (out, code) = plan_write(
        &f,
        &[
            "--plan",
            "fast-start",
            "--revision",
            &read,
            "--from",
            &first.display().to_string(),
        ],
    );
    assert_eq!(code, 0, "{out}");
    assert!(held().contains("- Work carefully."), "{}", held());
    // The revision it answers is the one the next change is based on.
    let written = nightshift_application::planning::plan_record::revision(&held());
    assert_eq!(out.trim(), format!("ok written revision {written}"));
    let after_first = held();
    // The second read the same revision: it is refused with the plan's own, and changes nothing.
    let (out, code) = plan_write(
        &f,
        &[
            "--plan",
            "fast-start",
            "--revision",
            &read,
            "--from",
            &second.display().to_string(),
        ],
    );
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(&format!("current {written}")), "{out}");
    assert_eq!(held(), after_first);
    // A missing plan and missing flags are told apart.
    let (out, code) = plan_write(
        &f,
        &[
            "--plan",
            "nope",
            "--revision",
            &read,
            "--from",
            &first.display().to_string(),
        ],
    );
    assert_eq!(code, 1, "{out}");
    assert!(
        out.starts_with("refuse plan there is no waiting plan named nope; plans: "),
        "{out}"
    );
    assert_eq!(plan_write(&f, &["--plan", "fast-start"]).1, 2);
}

/// What `host` hears from `hook` for the shell command `cmd` of the conversation `session`.
fn hears(f: &Fixture, host: &str, hook: &str, session: &str, cmd: &str) -> String {
    hears_call(f, host, hook, session, cmd, &serde_json::json!({}))
}

/// [`hears`] of a call whose payload also holds the fields of `more`.
fn hears_call(
    f: &Fixture,
    host: &str,
    hook: &str,
    session: &str,
    cmd: &str,
    more: &serde_json::Value,
) -> String {
    let named = |project: &std::path::Path| {
        let variable =
            nightshift_application::host::hosts::field(host, "PROJECT_ENV").expect("its variable");
        let variable = variable.split(' ').next().unwrap_or_default().to_owned();
        vec![(variable, project.display().to_string())]
    };
    let mut payload = if host == "antigravity" {
        serde_json::json!({ "conversationId": session, "toolCall": { "name": "run_command", "args": { "CommandLine": cmd } } })
    } else {
        serde_json::json!({ "session_id": session, "tool_name": "Bash", "tool_input": { "command": cmd } })
    };
    for (name, value) in more.as_object().expect("the fields") {
        payload[name] = value.clone();
    }
    let call = HookCall {
        host,
        hook,
        payload: &payload.to_string(),
        env: &named,
    };
    let (out, err, _) = native_hook(f, &call);
    out + &err
}

const ENTER: &str = "cd /tmp; \"/plugin/runtime/ns\" plan-enter --host claude";

#[test]
fn the_command_that_opens_the_room_binds_it_to_its_conversation() {
    for host in nightshift_application::host::hosts::names() {
        let f = Fixture::new(&format!("room-bound-{host}"));
        f.file("state-version", "5\n");
        f.file("runtime/plan-room", &format!("\n{host}\n1797000000\n"));
        let room = nightshift_application::project::site::Site::open(&f.project, None)
            .expect("the site opens");
        let bound = || nightshift_application::planning::plan_room::conversations(&room).join(" ");
        for other in [
            "ls -la",
            "grep -rn 'ns plan-enter' docs",
            "echo ns plan-enter > notes",
            "git commit -m 'docs: say that\nns plan-enter; opens the room'",
            "ns plan-enter --project /",
        ] {
            hears(&f, host, "pulse", "s2", other);
            assert_eq!(bound(), "", "{host}: {other}");
        }
        hears(&f, host, "pulse", "s1", ENTER);
        assert_eq!(bound(), "s1", "{host}");
        let commit = |session: &str| hears(&f, host, "hardhat", session, "git commit -m wip");
        assert!(commit("s1").contains("the plan room blocks this"), "{host}");
        assert!(!commit("s2").contains("BLOCKED"), "{host}");
        // A second conversation opens a room of its own; the first may look at its own again.
        for session in ["s1", "s2"] {
            let said = hears(&f, host, "hardhat", session, ENTER);
            assert!(!said.contains("BLOCKED"), "{host}: {said}");
        }
    }
}

/// What `ns plan-enter` prints in the fixture's project.
fn answer(f: &Fixture) -> String {
    let mut enter = Command::new(env!("CARGO_BIN_EXE_ns"));
    enter
        .args(["plan-enter", "--host", "claude", "--project"])
        .arg(&f.project)
        .env("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root());
    let (out, err, code) = crate::support::run(enter, f, None);
    assert_eq!(code, 0, "{err}");
    out
}

#[test]
fn the_answer_that_names_the_opening_binds_the_room_however_the_command_was_wrapped() {
    for cmd in [
        "bash -lc '\"/plugin/runtime/ns\" plan-enter --host codex'",
        "powershell -Command \"& 'C:\\plugin\\ns.ps1' plan-enter\"",
    ] {
        let (f, other) = (
            Fixture::new("room-answer"),
            Fixture::new("room-answer-other"),
        );
        for project in [&f, &other] {
            project.file("state-version", "5\n");
        }
        other.file("runtime/plan-room", "\nclaude\n1797000000\n");
        let elsewhere = serde_json::json!({ "tool_response": answer(&other) });
        let opened = answer(&f);
        let room = nightshift_application::project::site::Site::open(&f.project, None)
            .expect("the site opens");
        let bound = || nightshift_application::planning::plan_room::conversations(&room).join(" ");
        hears_call(&f, "codex", "pulse", "s1", cmd, &elsewhere);
        assert_eq!(bound(), "", "the room of another project: {cmd}");
        let by_agent =
            serde_json::json!({ "tool_response": { "stdout": opened }, "agent_id": "a1" });
        hears_call(&f, "claude", "pulse", "s1", cmd, &by_agent);
        assert_eq!(bound(), "", "a subagent: {cmd}");
        // Found open by a second run, the room still waits for a conversation.
        let again = serde_json::json!({ "tool_response": answer(&f) });
        hears_call(&f, "codex", "pulse", "s1", cmd, &again);
        assert_eq!(bound(), "s1", "{cmd}");
    }
}

#[test]
fn a_shift_another_host_worked_does_not_keep_the_room_from_its_conversation() {
    let f = Fixture::new("room-other-host");
    site(&f);
    f.file("shifts/night/runtime/.shift-ended", "");
    f.file("shifts/night/runtime/.shift-session", "s9\n\n\n\ncursor\n");
    f.file("runtime/plan-room", "\nclaude\n1797000000\n");
    hears(&f, "claude", "pulse", "s1", ENTER);
    let room = nightshift_application::project::site::Site::open(&f.project, None)
        .expect("the site opens");
    assert_eq!(
        nightshift_application::planning::plan_room::conversations(&room).join(" "),
        "s1"
    );
}

#[test]
fn a_subagents_probe_does_not_bind_the_conversation_it_works_for() {
    let f = Fixture::new("room-agent-probe");
    f.file("state-version", "5\n");
    f.file("runtime/plan-room", "\nclaude\n1797000000\n");
    let room = nightshift_application::project::site::Site::open(&f.project, None)
        .expect("the site opens");
    let probe = ": nightshift-plan-probe";
    let agent = serde_json::json!({ "agent_id": "a1" });
    hears_call(&f, "claude", "hardhat", "s1", probe, &agent);
    assert_eq!(
        nightshift_application::planning::plan_room::conversations(&room).join(" "),
        ""
    );
    hears(&f, "claude", "hardhat", "s1", probe);
    assert_eq!(
        nightshift_application::planning::plan_room::conversations(&room).join(" "),
        "s1"
    );
}

#[test]
fn the_conversation_that_works_the_shift_opens_no_room() {
    let f = Fixture::new("room-and-shift");
    site(&f);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    let said = hears(&f, "claude", "hardhat", "s1", ENTER);
    assert!(said.contains("the plan room was not opened"), "{said}");
    for (session, cmd) in [
        ("s2", ENTER),
        ("s1", "echo ns plan-enter > notes"),
        ("s1", "ns plan-enter --project /"),
    ] {
        let said = hears(&f, "claude", "hardhat", session, cmd);
        assert!(!said.contains("BLOCKED"), "{cmd}: {said}");
    }
    // One it opened all the same is taken back, so the shift can still work and clock out.
    let opened = serde_json::json!({ "tool_response": { "stdout": answer(&f) } });
    let room = nightshift_application::project::site::Site::open(&f.project, None)
        .expect("the site opens");
    assert!(nightshift_application::planning::plan_room::is_open(&room));
    hears_call(
        &f,
        "claude",
        "pulse",
        "s1",
        "bash -lc 'ns plan-enter'",
        &opened,
    );
    assert!(!nightshift_application::planning::plan_room::is_open(&room));
}

/// Two conversations plan at once: each is held to its own room, leaves only its own, and a third is
/// held to none.
#[test]
fn each_planning_conversation_has_a_room_of_its_own() {
    let f = Fixture::new("rooms-side-by-side");
    f.file("state-version", "5\n");
    let room = nightshift_application::project::site::Site::open(&f.project, None)
        .expect("the site opens");
    let inside = || nightshift_application::planning::plan_room::conversations(&room).join(" ");
    for session in ["s1", "s2"] {
        let opened = serde_json::json!({ "tool_response": { "stdout": answer(&f) } });
        hears_call(&f, "claude", "pulse", session, ENTER, &opened);
    }
    assert_eq!(inside(), "s1 s2");
    let refused =
        |session: &str, cmd: &str| hears(&f, "claude", "hardhat", session, cmd).contains("BLOCKED");
    for cmd in [
        "git commit -m wip",
        "ns plan-exit",
        "ns start-shift --plan later --host claude",
        "rm .nightshift/runtime/plan-room",
    ] {
        assert!(refused("s1", cmd), "{cmd}");
        assert!(refused("s2", cmd), "{cmd}");
        assert!(!refused("s3", cmd), "{cmd}");
    }

    let types = |session: &str, name: &str| {
        let typed = serde_json::json!({ "command_name": name, "command_args": "" });
        hears_call(&f, "claude", "prompt-expansion", session, "", &typed)
    };
    assert_eq!(types("s3", "nightshift:plan-exit"), "");
    assert_eq!(inside(), "s1 s2");
    assert!(types("s1", "nightshift:start").contains("left the plan room"));
    assert_eq!(inside(), "s2");
    assert!(!refused("s1", "git commit -m wip"));
    assert!(refused("s2", "git commit -m wip"));
    types("s2", "nightshift:plan-exit");
    assert!(!nightshift_application::planning::plan_room::is_open(&room));
}

/// Both ran the command before either was bound, so both answers name the one room that waited.
#[test]
fn two_conversations_that_enter_at_once_both_get_a_room() {
    let f = Fixture::new("rooms-at-once");
    f.file("state-version", "5\n");
    let opened = serde_json::json!({ "tool_response": { "stdout": answer(&f) } });
    let again = serde_json::json!({ "tool_response": { "stdout": answer(&f) } });
    hears_call(&f, "claude", "pulse", "s1", ENTER, &opened);
    hears_call(&f, "claude", "pulse", "s2", ENTER, &again);
    let room = nightshift_application::project::site::Site::open(&f.project, None)
        .expect("the site opens");
    assert_eq!(
        nightshift_application::planning::plan_room::conversations(&room),
        ["s1", "s2"]
    );
}
