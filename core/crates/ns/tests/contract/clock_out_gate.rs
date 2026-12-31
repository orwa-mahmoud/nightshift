//! The clock-out gate answers as the shell's does: release when nothing is armed or the stop is
//! the owner's, hold with the contract while items are open, end the shift on a stop-work order,
//! on done and at quitting time, end a stalled shift only on the owner's `stallMax`, let a turn
//! that ended at its usage limit go, and leave another conversation's stop alone. A done shift
//! ends only once every ticked item's closing records are there, the check `ns tick` makes, or
//! once quitting time has passed. A person who writes in a held done shift's conversation takes it
//! back from the background session that works it, as for open work.

use std::path::Path;

use regex::Regex;

use crate::support::{compare_hook, native_hook, set_modified, Fixture, HookCall};
use crate::tick::{lay_out, make_unreadable, unreadable, written, Case, Owed, CASES, ONE_OPEN};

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
    f.file("state-version", "5\n");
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
        |f| f.file("state-version", "5\n"),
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
        // A done shift ends once its ticked item's receipt holds what the worker wrote.
        f.file(
            "shifts/night/receipts/01-done-one-aa11.md",
            "# 1. Done one.\n\n## What was delivered\n\nThe first item, done.\n",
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

/// While items are open, the reminder names the ticked items whose receipt holds nothing the
/// worker wrote; a ticked item that lacks only the diagram is not one of them.
#[test]
fn the_reminder_does_not_count_a_missing_diagram_as_missing_receipt_text() {
    let f = Fixture::new("gate-reminder-diagram-only");
    armed(&f);
    f.file(
        "rules.json",
        r#"{"clockOutMessage":"DO NOT STOP — keep working the punch list at ${punch}.","stallMax":0,"stallWarnEvery":3,"receipts":{"evidence":{"architecture":"on"}}}"#,
    );
    f.file(
        "shifts/night/receipts/01-done-one-aa11.md",
        "# 1. Done one.\n\n## What was delivered\n\nThe first item, done.\n",
    );
    let (out, err, code) = native_hook(&f, &gate("claude", S1, &claude));
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("DO NOT STOP — keep working the punch list"),
        "{out}"
    );
    assert!(!out.contains("Receipts missing model text"), "{out}");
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
    let start = nightshift_application::system::process::start_time(&pid);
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
    use nightshift_application::crew::competition;
    use nightshift_domain::competition::{Record, Standing, Verdict};
    use nightshift_domain::judging::{Judging, Without};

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
    let site = nightshift_application::project::site::Site::open(&f.project, Some("night".into()))
        .expect("the site opens");
    assert!(!headless_let_go(&f), "nobody tried to start the third");
    competition::note_start(&site, "bb22", 3, "missing", false).expect("noted");
    assert!(headless_let_go(&f), "its Builder cannot start");
    list("quick");
    assert!(!headless_let_go(&f), "on another seat it can be tried");

    let label = "1. Best of three.";
    let base = nightshift_application::receipt::receipts::base(&site, label, Some("bb22"));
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
fn a_coordinator_that_only_directs_waits_while_its_builders_are_all_it_may_have() {
    let shift = |lines: &str| format!("## Shift\n\n{lines}\n\n");
    let started = |name: &str, lines: &str| {
        let f = helped(name, FREE);
        let list = f.project.join(".nightshift/shifts/night/punch-list.md");
        let text = crate::support::read_record(&list).expect("the list");
        let with = text.replacen("## Items", &format!("{}## Items", shift(lines)), 1);
        crate::support::write_record(&list, with).expect("the list is written");
        f
    };
    let one = "- Builders: at most 1 at once";
    let two = "- Builders: at most 2 at once";
    let directs = "- Coordinator: directs only";

    let full = started("gate-directs-full", &format!("{one}\n{directs}"));
    assert!(headless_let_go(&full), "its only Builder is at work");
    let room = started("gate-directs-room", &format!("{two}\n{directs}"));
    assert!(!headless_let_go(&room), "a second Builder can take item 5");
    let works = started("gate-works-too", one);
    assert!(!headless_let_go(&works), "it can take item 5 itself");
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
    let start = nightshift_application::system::process::start_time(&pid);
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

/// A done shift laid out as `case` says, its punch list `list`, armed and owned by conversation
/// `s1`. Item 1's tick is already followed, as the runtime follows a tick at the next tool call,
/// so the gate has no tick of its own to catch up and the item's records stand as the case lays
/// them out.
fn done_shift(f: &Fixture, case: &Case, list: &str) {
    lay_out(f, case, list);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        "1700000000\t\t\tarm\t\n1700000060\t1. Import the statements.\t\ttick\t\n",
    );
}

/// `ONE_OPEN` with its item ticked by hand: the file edited, not `ns tick` run.
fn one_ticked() -> String {
    ONE_OPEN.replace("- [ ]", "- [x]")
}

fn case(name: &str) -> &'static Case {
    CASES
        .iter()
        .find(|c| c.name == name)
        .expect("the case is in the table")
}

/// The hold a done shift gets while `owed` is missing: each reason with its repair.
fn closing_hold(owed: &[Owed]) -> String {
    let missing = owed
        .iter()
        .map(|o| format!(" {}: {}.", o.reason, o.repair))
        .collect::<Vec<_>>()
        .concat();
    format!("DO NOT STOP — every item is ticked, but a ticked item's closing records are missing.{missing} Write what is missing, then stop again.")
}

/// The gate's answer to one stop by `s1`: the hold's reason, or `None` when it let the stop go.
fn stop_answer(f: &Fixture) -> Option<String> {
    stop_answer_with(f, &claude)
}

/// The gate's answer to one stop by `s1` run with `env`.
fn stop_answer_with(f: &Fixture, env: &dyn Fn(&Path) -> Vec<(String, String)>) -> Option<String> {
    let (out, err, code) = native_hook(f, &gate("claude", S1, env));
    assert_eq!(code, 0, "{err}");
    if out.trim().is_empty() {
        return None;
    }
    let reply: serde_json::Value = serde_json::from_str(&out).expect("the hold is JSON");
    Some(
        reply["reason"]
            .as_str()
            .expect("a hold has a reason")
            .to_owned(),
    )
}

fn ended(f: &Fixture) -> bool {
    f.project
        .join(".nightshift/shifts/night/runtime/.ended")
        .is_file()
}

fn shift_log(f: &Fixture) -> String {
    std::fs::read_to_string(
        f.project
            .join(".nightshift/shifts/night/runtime/shift-log.md"),
    )
    .unwrap_or_default()
}

#[test]
fn a_done_shift_ends_only_once_its_ticked_items_closing_records_are_there() {
    for case in CASES {
        let f = Fixture::new(&format!("gate-closing-{}", case.name));
        done_shift(&f, case, &one_ticked());
        let answer = stop_answer(&f);
        if case.owed.is_empty() {
            assert_eq!(answer, None, "{} lets the done shift end", case.name);
            assert!(ended(&f), "{} ends the shift", case.name);
            continue;
        }
        assert_eq!(answer, Some(closing_hold(case.owed)), "{}", case.name);
        assert!(!ended(&f), "{} keeps the shift open", case.name);
        assert!(
            shift_log(&f).contains("closing records missing"),
            "{}: {}",
            case.name,
            shift_log(&f)
        );
    }
}

/// What the owner wrote after the shift's last tool call is heard before the shift ends: the stop is
/// held once with the words, and the next one ends it.
#[test]
fn a_done_shift_hears_the_owners_last_message_before_it_ends() {
    let f = Fixture::new("gate-last-message");
    done_shift(&f, case("both-settings-off"), &one_ticked());
    f.file(
        "shifts/night/inbox/messages.md",
        "# Messages\n\n## Owner · 2026-12-28 03:00:00 (UTC+04:00)\n\nUse the second store.\n",
    );
    let held = stop_answer(&f).expect("the stop is held");
    assert!(held.contains("Use the second store."), "{held}");
    assert!(!ended(&f));
    assert_eq!(stop_answer(&f), None);
    assert!(ended(&f));
}

/// A copy of the shift's folder, made while it was at work, never holds the conversation of the
/// shift that ended; another shift of the same conversation still does.
#[test]
fn a_copy_of_an_ended_shift_does_not_hold_its_conversation() {
    let started = "# Shift Log\n2026-12-24 23:24:47 (UTC+04:00) · shift started (claude)\n";
    let later = "# Shift Log\n2026-12-25 08:00:00 (UTC+04:00) · shift started (claude)\n";
    for (log, held) in [(started, false), (later, true)] {
        let f = Fixture::new(&format!("gate-copy-{held}"));
        done_shift(&f, case("both-settings-off"), &one_ticked());
        f.file(
            "shifts/night/runtime/shift-log.md",
            &format!("{started}2026-12-25 03:00:00 (UTC+04:00) · item 1 done\n"),
        );
        let copy = "shifts/night copy";
        f.file(&format!("{copy}/punch-list.md"), ONE_OPEN);
        f.file(&format!("{copy}/runtime/.shift-armed"), "");
        f.file(
            &format!("{copy}/runtime/.shift-session"),
            "s1\n\n\n\nclaude\n",
        );
        f.file(&format!("{copy}/runtime/shift-log.md"), log);
        assert_eq!(stop_answer(&f), None, "the done shift ends");
        assert!(ended(&f));
        assert_eq!(stop_answer(&f).is_some(), held, "{}", shift_log(&f));
    }
}

/// A receipt that cannot be read never holds the shift: a record that is there but cannot be read
/// as text lets a done shift end.
#[test]
fn a_done_shift_whose_records_cannot_be_read_as_text_ends() {
    for u in unreadable() {
        let f = Fixture::new(&format!("gate-unreadable-{}", u.name));
        done_shift(&f, written(), &one_ticked());
        make_unreadable(&f, u);
        assert_eq!(stop_answer(&f), None, "{} lets the done shift end", u.name);
        assert!(ended(&f), "{} ends the shift", u.name);
    }
}

/// A list that cannot be read is not a done one, and the hold says what is wrong with it.
#[test]
fn a_shift_whose_list_is_damaged_is_held_and_told_which_line() {
    let f = Fixture::new("gate-damaged-list");
    done_shift(&f, written(), &one_ticked());
    let list = f.project.join(".nightshift/shifts/night/contract.md");
    let item = nightshift_application::shift::punch_file::item_files(&list).remove(0);
    let mut bytes = std::fs::read(&item).expect("the item's file");
    let line = bytes.split(|b| *b == b'\n').count();
    bytes.push(0xe2);
    std::fs::write(item, bytes).expect("the damaged list");
    let held = stop_answer(&f).expect("the shift is held");
    assert!(
        held.contains(&format!("line {line} holds bytes that are not UTF-8")),
        "{held}"
    );
    assert!(!ended(&f));
}

/// Open boxes under a heading renamed in the middle of a shift are work left, not a done list.
#[test]
fn a_shift_whose_items_heading_was_renamed_is_held_and_told_to_put_it_back() {
    let f = Fixture::new("gate-renamed-heading");
    done_shift(&f, written(), &one_ticked());
    let renamed = ONE_OPEN.replace("## Items", "## Tonight");
    f.file("shifts/night/punch-list.md", &renamed);
    let held = stop_answer(&f).expect("the shift is held");
    assert!(held.contains("write the heading `## Items`"), "{held}");
    assert!(!ended(&f));
}

/// A done shift the gate still holds is worked on, so a person who writes in its conversation while
/// a background session works it takes the shift back: that session ends, and the person's tools
/// are theirs.
#[cfg(unix)]
#[test]
fn a_person_who_writes_takes_a_held_done_shift_back_from_its_background_session() {
    use nightshift_application::project::site::Site;
    use nightshift_application::shift::lease;
    use nightshift_application::system::process::{self, Signal};
    let f = Fixture::new("gate-held-handover");
    done_shift(&f, case("receipt-missing"), &one_ticked());
    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let mut worker = crate::support::sleeper();
    let worker_pid = worker.id();
    let pid = worker_pid.to_string();
    // Reaped as the watchman reaps its own, so its end shows.
    let (sent, reaped) = std::sync::mpsc::channel();
    std::thread::spawn(move || sent.send(worker.wait()));
    lease::takeover(&site, "s1", "claude").expect("the first worker");
    let (generation, nonce) = lease::takeover(&site, "s1", "claude").expect("the revival");
    let start = process::start_time(&pid);
    lease::attach_process(&site, "claude", &nonce, generation, &pid, &start).expect("attached");
    let prompt = HookCall {
        host: "claude",
        hook: "prompt-submit",
        payload: r#"{"session_id":"s1","prompt":"I am back: what is left?"}"#,
        env: &claude,
    };
    let (out, err, code) = native_hook(&f, &prompt);
    // The hand-over waits until the process it ends is gone: one still there after this was not
    // ended.
    let ended = reaped.recv_timeout(std::time::Duration::from_secs(10));
    if ended.is_err() {
        let _ = process::signal(worker_pid, Signal::Kill);
    }
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("That background session has ended, and the shift is yours again"),
        "the person is told the shift is theirs: {out}"
    );
    assert!(
        ended.is_ok_and(|exit| exit.is_ok()),
        "the background session ended"
    );
    let tool = serde_json::json!({
        "session_id": "s1",
        "tool_name": "Bash",
        "tool_input": {"command": "git status"},
        "cwd": f.project.display().to_string(),
    })
    .to_string();
    let next = HookCall {
        host: "claude",
        hook: "hardhat",
        payload: &tool,
        env: &claude,
    };
    let (out, err, code) = native_hook(&f, &next);
    assert_eq!(
        (out.as_str(), code),
        ("", 0),
        "the person's tool is allowed: {err}"
    );
}

const TWO_OPEN: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. Import the statements.** <!-- id: aa11 -->\n- [ ] **2. Reconcile the ledger.** <!-- id: bb22 -->\n";

/// What item 2 owes once the gate has followed its tick: the receipt the runtime started for it,
/// holding only the runtime's lines.
const SECOND_WITHOUT_TEXT: Owed = Owed {
    topic: "receipt",
    reason: "the receipt of 2. Reconcile the ledger. at .nightshift/shifts/night/receipts/02-reconcile-the-ledger-bb22.md holds nothing you wrote",
    repair: "write the item's receipt in .nightshift/shifts/night/receipts/02-reconcile-the-ledger-bb22.md; the lines Nightshift writes there do not count",
};

#[test]
fn a_hand_tick_without_its_receipt_holds_the_done_shift_and_names_only_that_item() {
    let f = Fixture::new("gate-closing-hand-tick");
    done_shift(&f, case("receipt-written"), TWO_OPEN);
    // Both boxes ticked by editing the file: item 1 has its receipt and its tick was followed;
    // item 2 was ticked in the last turn, with no receipt and no tool call after it.
    f.file(
        "shifts/night/punch-list.md",
        &TWO_OPEN.replace("- [ ]", "- [x]"),
    );
    assert_eq!(stop_answer(&f), Some(closing_hold(&[SECOND_WITHOUT_TEXT])));
    assert!(!ended(&f), "the shift stays open");
}

#[test]
fn a_diagram_two_ticked_items_owe_is_named_once() {
    let f = Fixture::new("gate-closing-diagram-once");
    let missing = case("page-missing");
    done_shift(&f, missing, &TWO_OPEN.replace("- [ ]", "- [x]"));
    // Both ticks already followed, and both receipts written: only the diagram is missing.
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        "1700000000\t\t\tarm\t\n1700000060\t1. Import the statements.\t\ttick\t\n1700000120\t2. Reconcile the ledger.\t\ttick\t\n",
    );
    f.file(
        "shifts/night/receipts/02-reconcile-the-ledger-bb22.md",
        "# 2. Reconcile the ledger.\n\n## What was delivered\n\nThe ledger now matches the bank's November statement.\n",
    );
    assert_eq!(stop_answer(&f), Some(closing_hold(missing.owed)));
    assert!(!ended(&f), "the shift stays open");
}

#[test]
fn a_ticked_item_missing_its_evidence_and_its_receipt_is_held_for_the_evidence_first() {
    let f = Fixture::new("gate-closing-after-evidence");
    let missing = case("receipt-missing");
    let list = "# Punch List — night\n\n## Items\n\n- [x] **1. Import the statements.** <!-- id: aa11 -->\n  - Evidence: `ledger.csv` check: block\n";
    done_shift(&f, missing, list);
    let answer = stop_answer(&f).expect("the done shift is held");
    assert!(
        answer.starts_with(
            "DO NOT STOP — 1. Import the statements. is ticked and its evidence is not present: "
        ),
        "{answer}"
    );
    assert!(
        shift_log(&f).contains("evidence missing"),
        "{}",
        shift_log(&f)
    );
}

/// The environment of a headless worker holding the shift's lease, `n1`.
fn worker(project: &Path) -> Vec<(String, String)> {
    let mut env = claude(project);
    env.push(("NIGHTSHIFT_LEASE_NONCE".into(), "n1".into()));
    env.push(("NIGHTSHIFT_LEASE_GENERATION".into(), "1".into()));
    env
}

/// A headless worker that moved nothing since its launch is told, at done, what records are
/// missing, not to park what blocks it: the instruction to park is for a shift with open items.
#[test]
fn a_headless_worker_held_at_done_is_told_the_missing_records_not_to_park_a_blocker() {
    let f = Fixture::new("gate-closing-worker");
    let missing = case("receipt-missing");
    done_shift(&f, missing, &one_ticked());
    // Artifact work is read in full without a repository, so the guard counts each stop.
    f.file("runtime/work-mode", "artifact\n");
    f.file(
        "rules.json",
        r#"{"stallMax": 0, "stallWarnEvery": 2, "receipts": {"evidence": {"architecture": "off"}}}"#,
    );
    let me = std::process::id();
    f.file(
        "shifts/night/runtime/.shift-lease",
        &format!("s1\nclaude\n1\nn1\n{me}\n\n"),
    );
    // The first stop records the shift's progress in the stall marker; the worker is the one
    // launched at that progress, so the warning that comes at the second stop finds it blocked.
    let first = stop_answer_with(&f, &worker);
    assert_eq!(first, Some(closing_hold(missing.owed)), "the first stop");
    let stall = std::fs::read_to_string(f.project.join(".nightshift/shifts/night/runtime/.stall"))
        .expect("the stall marker is written");
    let mark = stall.lines().next().unwrap_or_default();
    f.file(
        "shifts/night/runtime/.worker-mark",
        &format!("n1\n{mark}\n"),
    );
    let second = stop_answer_with(&f, &worker);
    assert_eq!(second, Some(closing_hold(missing.owed)), "the second stop");
    let log = shift_log(&f);
    assert!(log.contains("stall warning"), "{log}");
    assert!(!log.contains("blocked worker"), "{log}");
}

#[test]
fn a_shift_held_at_done_is_ended_by_the_owners_stall_max() {
    let f = Fixture::new("gate-closing-stall-max");
    let missing = case("receipt-missing");
    done_shift(&f, missing, &one_ticked());
    // Artifact work is read in full without a repository, so the guard counts each stop.
    f.file("runtime/work-mode", "artifact\n");
    f.file(
        "rules.json",
        r#"{"stallMax": 2, "stallWarnEvery": 3, "receipts": {"evidence": {"architecture": "off"}}}"#,
    );
    assert_eq!(
        stop_answer(&f),
        Some(closing_hold(missing.owed)),
        "the first stop is held"
    );
    assert_eq!(
        stop_answer(&f),
        None,
        "the second stop with nothing moved ends the shift"
    );
    assert!(ended(&f), "the shift ended");
    // Every item is ticked: what the stall leaves is the closing records, not open items.
    assert!(
        shift_log(&f).contains(
            "stalled — auto-ended, 2 attempts no progress, 1/1 done, closing records missing"
        ),
        "{}",
        shift_log(&f)
    );
}

#[test]
fn a_shift_held_at_done_is_warned_about_and_kept_while_stall_max_is_zero() {
    let f = Fixture::new("gate-closing-stall-warn");
    let missing = case("receipt-missing");
    done_shift(&f, missing, &one_ticked());
    // Artifact work is read in full without a repository, so the guard counts each stop.
    f.file("runtime/work-mode", "artifact\n");
    f.file(
        "rules.json",
        r#"{"stallMax": 0, "stallWarnEvery": 3, "receipts": {"evidence": {"architecture": "off"}}}"#,
    );
    for n in 1..=4 {
        assert_eq!(
            stop_answer(&f),
            Some(closing_hold(missing.owed)),
            "stop {n} is held"
        );
    }
    assert!(!ended(&f), "the shift stays open");
    assert!(
        shift_log(&f)
            .contains("stall warning — session active, no progress since the last 3 stop attempts"),
        "{}",
        shift_log(&f)
    );
}

/// The Interruptions section of the morning page the clock-out gate wrote for the shift.
fn morning_interruptions(f: &Fixture) -> String {
    let page = std::fs::read_dir(f.project.join(".nightshift/shifts/night/receipts"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .find(|e| e.file_name().to_string_lossy().starts_with("morning-"))
        .and_then(|e| std::fs::read_to_string(e.path()).ok())
        .unwrap_or_default();
    page.split("## Interruptions")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .unwrap_or_default()
        .to_owned()
}

/// Past quitting time a done shift is not held for its closing records: it ends, and the morning
/// page names what is missing among the shift's interruptions.
#[test]
fn a_done_shift_past_quitting_time_ends_and_its_morning_page_names_the_missing_records() {
    let f = Fixture::new("gate-closing-quitting-time");
    let missing = case("receipt-and-page-missing");
    done_shift(&f, missing, &one_ticked());
    f.file("shifts/night/runtime/deadline", "1700000000\n");
    assert_eq!(
        stop_answer(&f),
        None,
        "quitting time lets the done shift end"
    );
    assert!(ended(&f), "the shift ended");
    let interruptions = morning_interruptions(&f);
    for owed in missing.owed {
        assert!(
            interruptions.contains(owed.reason),
            "{}: {interruptions}",
            owed.reason
        );
    }
}

/// Quitting time is asked before the owner's `stallMax`: a stop that both would end is not called
/// a stall, which would name no record on the morning page.
#[test]
fn a_done_shift_past_quitting_time_is_not_ended_as_a_stalled_one() {
    let f = Fixture::new("gate-closing-quitting-time-stall-max");
    let missing = case("receipt-and-page-missing");
    done_shift(&f, missing, &one_ticked());
    // Artifact work is read in full without a repository, so the guard counts each stop.
    f.file("runtime/work-mode", "artifact\n");
    f.file(
        "rules.json",
        r#"{"stallMax": 1, "stallWarnEvery": 3, "receipts": {"evidence": {"architecture": "on"}}}"#,
    );
    f.file("shifts/night/runtime/deadline", "1700000000\n");
    assert_eq!(
        stop_answer(&f),
        None,
        "quitting time lets the done shift end"
    );
    assert!(ended(&f), "the shift ended");
    let log = shift_log(&f);
    assert!(!log.contains("stalled"), "no stall is logged: {log}");
    assert!(
        !f.project.join(".nightshift/shifts/night/STOP").exists(),
        "no stop-work order is written"
    );
    let interruptions = morning_interruptions(&f);
    for owed in missing.owed {
        assert!(
            interruptions.contains(owed.reason),
            "{}: {interruptions}",
            owed.reason
        );
    }
}
