//! The clock-out gate answers as the shell's does: release when nothing is armed or the stop is
//! the owner's, hold with the contract while items are open, end the shift on a stop-work order,
//! on done and at quitting time, end a stalled shift only on the owner's `stallMax`, let a turn
//! that ended at its usage limit go, and leave another conversation's stop alone.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_hook, native_hook, set_modified, Fixture, HookCall};

fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}([ T][0-9:]{5,8})?( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>");
    let t = Regex::new(r"\b1[0-9]{9}\b")
        .expect("compiles")
        .replace_all(&t, "<epoch>");
    // A timeline drawn up to this second; its drawing is the receipts index contract's to check.
    let t = Regex::new(r"(?s)<svg .*</svg>")
        .expect("compiles")
        .replace_all(&t, "<svg/>");
    // A session measured up to now: two runs seconds apart record their own elapsed seconds.
    let t = Regex::new(r"(?m)^- <epoch> <epoch> [0-9]+ ")
        .expect("compiles")
        .replace_all(&t, "- <epoch> <epoch> <seconds> ");
    // A span measured up to now may fall either side of a minute.
    Regex::new(r"[0-9]+h [0-9]+m")
        .expect("compiles")
        .replace_all(&t, "<duration>")
        .into_owned()
}

fn claude(project: &Path) -> Vec<(String, String)> {
    vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())]
}

fn codex(project: &Path) -> Vec<(String, String)> {
    vec![("CODEX_PROJECT_DIR".into(), project.display().to_string())]
}

const RULES: &str = r#"{"clockOutMessage":"DO NOT STOP — keep working the punch list at ${punch}.","stallMax":0,"stallWarnEvery":3}"#;

const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n- [ ] **2. Open two.** <!-- id: bb22 -->\n";

/// An armed run owned by conversation `s1`, its ticked item already marked.
fn armed(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file("rules.json", RULES);
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        "1700000000\t\t\tarm\t\n1700000060\t1. Done one.\t\ttick\t\n",
    );
}

fn gate<'a>(
    host: &'a str,
    payload: &'a str,
    env: &'a dyn Fn(&Path) -> Vec<(String, String)>,
) -> HookCall<'a> {
    HookCall {
        host,
        hook: "clock-out-gate",
        payload,
        env,
    }
}

const S1: &str = r#"{"session_id":"s1","stop_hook_active":false}"#;

#[test]
fn the_gate_holds_open_work_and_releases_the_rest() {
    let env = claude;
    compare_hook(
        "gate-unarmed",
        |f| f.file("state-version", "4\n"),
        &gate("claude", S1, &env),
        &normal,
    );
    compare_hook("gate-hold", armed, &gate("claude", S1, &env), &normal);
    let other = r#"{"session_id":"s2"}"#;
    compare_hook(
        "gate-other-session",
        armed,
        &gate("claude", other, &env),
        &normal,
    );
    let bare = |f: &Fixture| {
        armed(f);
        f.file("rules.json", "{}\n");
    };
    compare_hook(
        "gate-hold-no-message",
        bare,
        &gate("claude", S1, &env),
        &normal,
    );
    let x = codex;
    let codex_site = |f: &Fixture| {
        armed(f);
        f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\ncodex\n");
    };
    compare_hook(
        "gate-hold-codex",
        codex_site,
        &gate("codex", S1, &x),
        &normal,
    );
}

#[test]
fn the_gate_ends_the_shift() {
    let env = claude;
    let stopped = |f: &Fixture| {
        armed(f);
        f.file("shifts/night/STOP", "owner\n");
    };
    compare_hook("gate-stop", stopped, &gate("claude", S1, &env), &normal);
    let done = |f: &Fixture| {
        armed(f);
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [x] **1. Done one.** <!-- id: aa11 -->\n",
        );
    };
    compare_hook("gate-done", done, &gate("claude", S1, &env), &normal);
    let late = |f: &Fixture| {
        armed(f);
        f.file("shifts/night/runtime/deadline", "1700000000\n");
    };
    compare_hook("gate-deadline", late, &gate("claude", S1, &env), &normal);
    let stalled = |f: &Fixture| {
        armed(f);
        f.file(
            "rules.json",
            r#"{"clockOutMessage":"DO NOT STOP.","stallMax":2,"stallWarnEvery":3}"#,
        );
        f.file("shifts/night/runtime/.stall", "x\n1\n");
    };
    compare_hook(
        "gate-stall-new",
        stalled,
        &gate("claude", S1, &env),
        &normal,
    );
}

#[test]
fn a_turn_at_its_usage_limit_is_let_go() {
    let env = claude;
    let limited = |f: &Fixture| {
        armed(f);
        // The conversation as binding records it: its transcript named, so the record reads the
        // same whether or not a host process runs above the tests.
        f.file(
            "shifts/night/runtime/.shift-session",
            &format!(
                "s1\n{}\n\n\nclaude\n",
                f.project.join(".nightshift/t.jsonl").display()
            ),
        );
        f.file(
            "t.jsonl",
            "{\"type\":\"user\",\"message\":{\"content\":\"go\"}}\n{\"type\":\"user\",\"isMeta\":true,\"message\":{\"content\":\"Usage limit reached; a short grace allowance remains\"}}\n",
        );
    };
    let p = r#"{"session_id":"s1","transcript_path":"<project>/.nightshift/t.jsonl"}"#;
    compare_hook(
        "gate-usage-limit",
        limited,
        &gate("claude", p, &env),
        &normal,
    );
}

/// An armed run whose conversation's transcript has one subagent beside it, its last line `last`.
fn coordinating(f: &Fixture, last: &str) {
    armed(f);
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!(
            "s1\n{}\n\n\nclaude\n",
            f.project.join(".nightshift/t.jsonl").display()
        ),
    );
    f.file(
        "t.jsonl",
        "{\"type\":\"user\",\"message\":{\"content\":\"go\"}}\n",
    );
    f.file(
        "t/subagents/agent-a1.jsonl",
        &format!("{{\"type\":\"user\",\"isSidechain\":true,\"message\":{{\"content\":\"build it\"}}}}\n{last}\n"),
    );
}

const WORKING: &str = r#"{"type":"assistant","isSidechain":true,"message":{"stop_reason":"tool_use","content":[{"type":"tool_use","name":"Bash"}]}}"#;
const FINISHED: &str = r#"{"type":"assistant","isSidechain":true,"message":{"stop_reason":"end_turn","content":[{"type":"text","text":"Built."}]}}"#;
const TRANSCRIPT: &str = r#"{"session_id":"s1","transcript_path":"<project>/.nightshift/t.jsonl","stop_hook_active":true}"#;

fn held(f: &Fixture) -> bool {
    let (out, err, code) = native_hook(f, &gate("claude", TRANSCRIPT, &claude));
    assert_eq!(code, 0, "{err}");
    out.contains("DO NOT STOP")
}

const AGENT_LEASE: &str = "shifts/night-builder-bb22/runtime/.shift-lease";
/// Items that wait for `bb22`, the second one only through the first.
const BEHIND: &str = "- [ ] **3. Next.** <!-- id: cc33 -->\n  - After item 2.\n- [ ] **4. Last.** <!-- id: dd44 -->\n  - After items 1 and 3.\n";
/// An item whose only predecessor is ticked.
const FREE: &str = "- [ ] **5. Free.** <!-- id: ee55 -->\n  - After item 1.\n";

/// A shift whose item `bb22` a live agent holds, with `more` below it on the list.
fn helped(name: &str, more: &str) -> Fixture {
    let f = Fixture::new(name);
    armed(&f);
    f.file("shifts/night/punch-list.md", &format!("{PUNCH}{more}"));
    let me = std::process::id();
    f.file(
        "shifts/night/runtime/.shift-lease",
        &format!("s1\nclaude\n1\nn1\n{me}\n\n"),
    );
    f.file(
        "shifts/night-builder-bb22/runtime/agent",
        "parent=night\nitem=bb22\n",
    );
    f.file(AGENT_LEASE, &format!("h\ncodex\n1\nn2\n{me}\n\n"));
    f
}

/// Whether the gate lets the headless coordinator of [`helped`] stop while a watchman, which brings
/// it back, watches the shift.
fn headless_let_go(f: &Fixture) -> bool {
    let mut watchman = crate::support::sleeper();
    let pid = watchman.id().to_string();
    let start = nightshift_infra::process::start_time(&pid);
    f.file(
        "shifts/night/runtime/.watchman",
        &format!("{pid}\nstart:{start}\nscript:/x/watchman.sh\n"),
    );
    let said = headless_stop(f);
    watchman.kill().expect("it stops");
    watchman.wait().expect("it is reaped");
    !said.contains("DO NOT STOP")
}

/// What the gate tells the headless coordinator of [`helped`] as it tries to stop.
fn headless_stop(f: &Fixture) -> String {
    let worker = |project: &Path| {
        let mut env = claude(project);
        env.push(("NIGHTSHIFT_LEASE_NONCE".into(), "n1".into()));
        env.push(("NIGHTSHIFT_LEASE_GENERATION".into(), "1".into()));
        env
    };
    let (out, err, code) = native_hook(f, &gate("claude", S1, &worker));
    assert_eq!(code, 0, "{err}");
    out
}

#[test]
fn a_headless_coordinator_nothing_would_bring_back_waits_in_its_turn() {
    let f = helped("gate-helper-unwatched", BEHIND);
    let said = headless_stop(&f);
    assert!(
        said.contains("DO NOT STOP") && said.contains("ns wait-agents"),
        "{said}"
    );
    assert!(
        headless_let_go(&f),
        "a watchman watches: it is brought back"
    );
}

/// What the gate tells the open conversation of `f`'s shift as its turn ends; `behind` is what the
/// conversation's host runs in the background meanwhile.
#[cfg(unix)]
fn conversation_stop(f: &Fixture, behind: &str) -> String {
    let host = f.project.join("claude");
    if !host.exists() {
        crate::support::symlink(Path::new("/bin/sh"), &host);
    }
    let turn = f.project.join("turn.sh");
    let script = format!(
        "{behind}\necho '{{\"session_id\":\"s1\"}}' | \"$NS\" hook claude clock-out-gate\n[ -z \"$WAIT\" ] || kill \"$WAIT\"\n"
    );
    std::fs::write(&turn, script).expect("the turn");
    let mut command = std::process::Command::new(&host);
    command
        .arg(&turn)
        .current_dir(&f.project)
        .env("NS", env!("CARGO_BIN_EXE_ns"))
        .env("CLAUDE_PROJECT_DIR", &f.project)
        .env("HOME", f.project.join(".home"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("WAIT");
    crate::support::without_worker_marks(&mut command);
    let ran = command.output().expect("the turn runs");
    assert!(ran.status.success(), "{ran:?}");
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn a_competition_waits_only_once_no_candidate_could_start() {
    let f = helped("gate-candidates", "");
    f.file("shifts/night-builder-bb22/runtime/.ended", "");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. Best of three.** <!-- id: bb22 -->\n  - Candidates: 3, in groups of 2\n",
    );
    let me = std::process::id();
    let candidate = |n: u32| {
        let at = format!("shifts/night/agents/builder{n}-bb22/runtime");
        f.file(
            &format!("{at}/agent"),
            &format!("parent=night\nitem=bb22\nrole=builder{n}\n"),
        );
        f.file(
            &format!("{at}/worker-result"),
            &format!("host=quick\nworker=quick\npid={me}\n"),
        );
        at
    };
    let first = candidate(1);
    assert!(!headless_let_go(&f), "the second could start now");
    candidate(2);
    assert!(headless_let_go(&f), "the third waits for its group");
    f.file(&format!("{first}/.ended"), "");
    assert!(!headless_let_go(&f), "the first left room for the third");
    candidate(3);
    assert!(headless_let_go(&f), "every candidate has its Builder");
}

#[test]
fn a_candidate_nobody_can_start_or_needs_does_not_hold_the_coordinator() {
    use nightshift_domain::competition::{Record, Standing, Verdict};
    use nightshift_domain::judging::{Judging, Without};
    use nightshift_infra::competition;

    let f = helped("gate-candidates-left", "");
    f.file("shifts/night-builder-bb22/runtime/.ended", "");
    let list = |third: &str| {
        f.file(
            "shifts/night/punch-list.md",
            &format!("# Punch List — night\n\n## Items\n\n- [ ] **1. Best of three.** <!-- id: bb22 -->\n  - Candidates: 3\n    - quick\n    - quick\n    - {third}\n"),
        );
    };
    list("missing");
    let me = std::process::id();
    for n in 1..=2 {
        let at = format!("shifts/night/agents/builder{n}-bb22/runtime");
        f.file(
            &format!("{at}/agent"),
            &format!("parent=night\nitem=bb22\nrole=builder{n}\n"),
        );
        f.file(
            &format!("{at}/worker-result"),
            &format!("host=quick\nworker=quick\npid={me}\n"),
        );
    }
    let site = nightshift_infra::site::Site::open(&f.project, Some("night".into()))
        .expect("the site opens");
    assert!(!headless_let_go(&f), "nobody tried to start the third");
    competition::note_start(&site, "bb22", 3, "missing", false).expect("noted");
    assert!(headless_let_go(&f), "its Builder cannot start");
    list("quick");
    assert!(!headless_let_go(&f), "on another seat it can be tried");

    let label = "1. Best of three.";
    let base = nightshift_infra::receipts::base(&site, label, Some("bb22"));
    let file = competition::file(&site, &base);
    let mut judging = Judging::default();
    let decided = Without {
        at: "2026-12-20 06:00".into(),
        why: "two are enough".into(),
    };
    judging.unbuilt.insert(3, decided);
    let mut record = Record {
        judging: Some(judging),
        ..Record::default()
    };
    competition::save(&file, label, &record).expect("the record");
    assert!(headless_let_go(&f), "the Coordinator goes on without it");

    record.judging = None;
    record.verdicts.push(Verdict {
        take: 1,
        with: Vec::new(),
        by: "the coordinator".into(),
        standing: Standing::Chosen,
        at: "2026-12-20 06:00".into(),
        why: "it passes".into(),
    });
    competition::save(&file, label, &record).expect("the record");
    assert!(headless_let_go(&f), "candidate 1 was taken");
}

#[test]
fn a_coordinator_waits_for_items_behind_its_agents_but_never_past_one_it_can_start() {
    let behind = helped("gate-behind-helper", BEHIND);
    assert!(headless_let_go(&behind));
    let free = helped("gate-free-item", &format!("{BEHIND}{FREE}"));
    assert!(!headless_let_go(&free), "item 5 can start now");
}

#[test]
fn a_dead_or_idle_agent_does_not_keep_the_coordinator_waiting() {
    let dead = helped("gate-helper-dead", BEHIND);
    let mut gone = crate::support::sleeper();
    let pid = gone.id();
    gone.kill().expect("it stops");
    gone.wait().expect("it is reaped");
    dead.file(AGENT_LEASE, &format!("h\ncodex\n1\nn2\n{pid}\n\n"));
    assert!(!headless_let_go(&dead), "the helper's process is gone");

    let idle = helped("gate-helper-idle", BEHIND);
    set_modified(
        &idle.project.join(".nightshift").join(AGENT_LEASE),
        std::time::SystemTime::now() - std::time::Duration::from_hours(2),
    );
    assert!(
        !headless_let_go(&idle),
        "the helper wrote nothing for hours"
    );
    idle.file("shifts/night-builder-bb22/runtime/.shift-pulse", "");
    assert!(headless_let_go(&idle), "a tool call shows it is at work");
}

#[test]
fn an_open_conversation_waits_for_agents_only_while_a_watchman_watches() {
    let f = helped("gate-helper-interactive", BEHIND);
    // A conversation in its own window: the shift's lease names no worker.
    f.file("shifts/night/runtime/.shift-lease", "s1\nclaude\n1\n\n\n\n");
    let let_go = || {
        let (out, err, code) = native_hook(&f, &gate("claude", S1, &claude));
        assert_eq!(code, 0, "{err}");
        !out.contains("DO NOT STOP")
    };
    assert!(!let_go(), "nothing would bring the conversation back");
    let mut watchman = crate::support::sleeper();
    let pid = watchman.id().to_string();
    let start = nightshift_infra::process::start_time(&pid);
    f.file(
        "shifts/night/runtime/.watchman",
        &format!("{pid}\nstart:{start}\nscript:/x/watchman.sh\n"),
    );
    let watched = let_go();
    watchman.kill().expect("it stops");
    watchman.wait().expect("it is reaped");
    assert!(watched, "the watchman resumes it");
    assert!(!let_go(), "the watchman is gone");

    #[cfg(unix)]
    {
        let said = conversation_stop(&f, "");
        assert!(
            said.contains("ns wait-agents") && said.contains("as a background command"),
            "{said}"
        );
        let wait = "\"$NS\" wait-agents --shift night > waited 2>&1 & WAIT=$!
until ps -axww -o pid= -o command= | grep \"^ *$WAIT .*wait-agents\" > /dev/null; do sleep 0.1; done";
        let said = conversation_stop(&f, wait);
        assert!(!said.contains("DO NOT STOP"), "its wait wakes it: {said}");
    }
}

#[test]
fn a_headless_coordinator_waits_for_its_agent_and_goes_on_once_it_ended() {
    let f = helped("gate-helper-working", "");
    for _ in 0..4 {
        assert!(headless_let_go(&f));
    }
    let log = std::fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default();
    assert!(
        log.contains("waiting on 1 agent") && !log.contains("blocked worker"),
        "{log}"
    );
    f.file("shifts/night-builder-bb22/runtime/.ended", "shiftId=x\n");
    assert!(!headless_let_go(&f));
}

#[test]
fn a_coordinator_waiting_on_its_own_subagents_is_let_go() {
    let f = Fixture::new("gate-subagent-working");
    coordinating(&f, WORKING);
    assert!(
        !held(&f),
        "a subagent still at work lets the coordinator's turn end"
    );
    let log = std::fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default();
    assert!(log.contains("waiting on 1 subagent"), "{log}");
    assert!(
        f.project
            .join(".nightshift/shifts/night/runtime/.shift-armed")
            .is_file(),
        "the shift stays armed"
    );
}

#[test]
fn a_finished_or_silent_subagent_does_not_hold_the_coordinator_off_work() {
    let done = Fixture::new("gate-subagent-finished");
    coordinating(&done, FINISHED);
    assert!(
        held(&done),
        "a subagent that replied leaves the coordinator held"
    );

    let hung = Fixture::new("gate-subagent-silent");
    coordinating(&hung, WORKING);
    set_modified(
        &hung.project.join(".nightshift/t/subagents/agent-a1.jsonl"),
        std::time::SystemTime::now() - std::time::Duration::from_hours(2),
    );
    assert!(
        held(&hung),
        "a subagent silent past the idle window no longer counts"
    );
}

#[test]
fn an_agent_that_waits_for_its_own_command_goes_on_and_ends_when_it_has_stopped() {
    let f = Fixture::new("gate-helper-waits");
    armed(&f);
    let run = "shifts/night-builder-bb22/runtime";
    f.file(&format!("{run}/agent"), "parent=night\nitem=bb22\n");
    f.file(&format!("{run}/.shift-armed"), "");
    f.file(&format!("{run}/.shift-session"), "a1\n\n\n\nantigravity\n");
    let env = |project: &Path| {
        vec![
            (
                "NIGHTSHIFT_PROJECT_DIR".into(),
                project.display().to_string(),
            ),
            ("NIGHTSHIFT_SHIFT".into(), "night-builder-bb22".into()),
        ]
    };
    let stop = |idle: bool| {
        let payload = format!(
            r#"{{"continuationActive":false,"conversationId":"a1","cwd":"{}","error":"","executionNum":0,"fullyIdle":{idle},"hookEventName":"Stop","terminationReason":"NO_TOOL_CALL"}}"#,
            crate::support::json_path(&f.project)
        );
        native_hook(&f, &gate("antigravity", &payload, &env));
        f.project
            .join(".nightshift")
            .join(run)
            .join(".ended")
            .is_file()
    };
    assert!(
        !stop(false),
        "a turn that waits on its command has not ended"
    );
    assert!(stop(true), "the real stop ends the helper");
}
