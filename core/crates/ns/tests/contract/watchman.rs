//! The native watchman acts as each host's shell watchman does: it stands down on a stop-work
//! order, an ended shift and a clean session end, revives a dead site through the owner's agent
//! and clocks it out once every box is ticked, retries an agent that fails, clocks out a ticked
//! shift, and on Cursor clocks a quiet shift out itself. A ticked shift whose items' closing
//! records are missing is not done: the watchman keeps it as it keeps a shift with an open box
//! instead of clocking it out, and a Cursor worker's ending leaves it armed. Past quitting time
//! Cursor's own clock-out ends that shift, naming the missing records unless its blocking evidence
//! is missing too. A worker it revives, resumed or fresh, is handed the tools its rules choose for
//! its host, read again at the revival, with any tool it cannot run without that the list leaves
//! out added, which the shift log says once, and a Codex one keeps its shell. An owner's watch agent
//! keeps a list it sets itself, is handed the words of the launch its own command makes, and is
//! handed none when it is not the host's CLI.

use std::path::Path;
use std::process::Command;

use nightshift_domain::outage::{self, Outage};
use regex::Regex;

use crate::support::{
    compare_watchman, execute, native_watchman, set_modified, Fixture, WatchCall,
};
#[cfg(unix)]
use crate::worker_start::{
    keeps_its_shell, selection_words, CLAUDE_TOOLS, EVERY_CODEX_FAMILY_OFF, SKILL_ADDED,
};

fn normal(t: &str) -> String {
    let t = Regex::new(r"[0-9]{4}-[0-9]{2}-[0-9]{2}[ T][0-9:]{5,8}( \(UTC[+-][0-9:]+\))?")
        .expect("compiles")
        .replace_all(t, "<time>");
    let t = Regex::new(r"\b1[0-9]{9}\b")
        .expect("compiles")
        .replace_all(&t, "<epoch>");
    // Process ids and their start times, and the lease's nonce, are each run's own.
    let t = Regex::new(r"(?m)^[0-9]{2,7}$")
        .expect("compiles")
        .replace_all(&t, "<pid>");
    let t = Regex::new(r"\b[0-9a-f]{16,64}\b")
        .expect("compiles")
        .replace_all(&t, "<nonce>");
    let t = Regex::new(r"(?m)^[A-Z][a-z]{2} [A-Z][a-z]{2} +[0-9]+ [0-9:]{8} [0-9]{4}$")
        .expect("compiles")
        .replace_all(&t, "<start>");
    t.into_owned()
}

/// An agent that logs its call, then ticks the first open box, or ends the shift when none is
/// left, as a revived session would.
const TICK: &str = r#"#!/usr/bin/env bash
echo called >>.nightshift/agent-calls
if ! grep -qE '^- \[ \]' .nightshift/punch-list.md; then
  : >.nightshift/.ended
  rm -f .nightshift/.shift-armed .nightshift/.shift-lease
  exit 0
fi
awk 'BEGIN{d=0} !d && /^- \[ \]/{sub(/\[ \]/,"[x]");d=1} {print}' .nightshift/punch-list.md >.nightshift/pl.tmp
mv .nightshift/pl.tmp .nightshift/punch-list.md
"#;

/// An agent that logs its call and fails: the API-down shape.
const FAIL: &str = "#!/usr/bin/env bash\necho called >>.nightshift/agent-calls\nexit 1\n";

/// The two agents as Windows runs them.
const TICK_PS: &str = r#"[IO.File]::AppendAllText((Join-Path (Get-Location) '.nightshift/agent-calls'), "called`n")
$list = Join-Path (Get-Location) '.nightshift/punch-list.md'
$text = [IO.File]::ReadAllText($list)
$open = [regex]'(?m)^- \[ \]'
if (-not $open.IsMatch($text)) {
  [IO.File]::WriteAllText((Join-Path (Get-Location) '.nightshift/.ended'), '')
  Remove-Item -Force -ErrorAction SilentlyContinue '.nightshift/.shift-armed', '.nightshift/.shift-lease'
  exit 0
}
[IO.File]::WriteAllText($list, $open.Replace($text, '- [x]', 1))
"#;
const FAIL_PS: &str = "[IO.File]::AppendAllText((Join-Path (Get-Location) '.nightshift/agent-calls'), \"called`n\")\nexit 1\n";

/// The start of an agent that fails twelve times, does its work once, fails three more times and
/// then works, each time for the same cause with another request id.
const OUTAGE: &str = r#"#!/usr/bin/env bash
before=$(grep -c called .nightshift/agent-calls 2>/dev/null)
before=${before:-0}
if [ "$before" -lt 12 ] || { [ "$before" -gt 12 ] && [ "$before" -lt 16 ]; }; then
  echo called >>.nightshift/agent-calls
  echo "model not found (request req_$before)"
  exit 1
fi
"#;
const OUTAGE_PS: &str = r#"$calls = Join-Path (Get-Location) '.nightshift/agent-calls'
$before = 0
if (Test-Path $calls) { $before = [IO.File]::ReadAllLines($calls).Length }
if ($before -lt 12 -or ($before -gt 12 -and $before -lt 16)) {
  [IO.File]::AppendAllText($calls, "called`n")
  "model not found (request req_$before)"
  exit 1
}
"#;

fn rules() -> String {
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/config/nightshift-rules-template.json");
    std::fs::read_to_string(template).expect("the rules template reads")
}

/// An armed single-shift site owned by `host`, with one open box and the two agents beside it.
fn site(f: &Fixture, host: &str, punch: &str) {
    f.file("rules.json", &rules());
    f.file("punch-list.md", punch);
    f.file(".shift-armed", "");
    f.file(".shift-session", &format!("s1\n\n\n\n{host}\n"));
    for (name, body) in [
        ("tick.sh", TICK),
        ("fail.sh", FAIL),
        ("tick.ps1", TICK_PS),
        ("fail.ps1", FAIL_PS),
    ] {
        let path = f.project.join(name);
        std::fs::write(&path, body).expect("the agent is written");
    }
    std::fs::create_dir_all(f.project.join("claude-config")).expect("the config folder is made");
}

/// The records the one item closes with while receipts and the diagram are on, as the template
/// has them: its receipt, holding what the worker wrote, and the shift's architecture page.
fn closing_records(f: &Fixture) {
    f.file("receipts/1.md", "# 1.\n\nShipped the one item.\n");
    f.file(
        "receipts/architecture.md",
        "# Architecture\n\nOne module.\n",
    );
}

const OPEN: &str = "## Items\n- [ ] **1.**\n";
const TICKED: &str = "## Items\n- [x] **1.**\n";

/// A `claude` whose agent registry lists no conversation, first on the path, so the registry
/// check reads the same answer on every machine.
fn stub_path() -> &'static [(String, String)] {
    static ENV: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    ENV.get_or_init(|| {
        let bin = std::env::temp_dir().join(format!("ns-contract-{}-bin", std::process::id()));
        std::fs::create_dir_all(&bin).expect("the stub folder is made");
        crate::support::fake_program(
            &bin,
            "claude",
            &[crate::support::Answer {
                arg: "agents",
                out: &["[]"],
                err: &[],
            }],
        );
        let mut dirs = vec![bin];
        dirs.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        let path = std::env::join_paths(dirs).expect("the folders join");
        vec![("PATH".to_owned(), path.to_string_lossy().into_owned())]
    })
}

fn call<'a>(host: &'a str, args: &'a [&'a str]) -> WatchCall<'a> {
    WatchCall {
        host,
        args,
        env: stub_path(),
    }
}

#[test]
fn stands_down_on_stop_ended_and_session_end() {
    for (name, marker, text) in [
        ("stop", "STOP", ""),
        ("ended", ".ended", ""),
        (
            "session-end",
            ".session-end",
            "clean session end (prompt_input_exit)\n",
        ),
    ] {
        compare_watchman(
            &format!("watch-{name}"),
            |f| {
                site(f, "claude", OPEN);
                f.file(marker, text);
            },
            &call(
                "claude",
                &["--agent", "bash <project>/tick.sh", "--max-wakes", "3"],
            ),
            &normal,
        );
    }
}

#[test]
fn a_disarmed_watchman_exits_at_once() {
    compare_watchman(
        "watch-zero",
        |f| site(f, "claude", OPEN),
        &call("claude", &["--interval", "0"]),
        &normal,
    );
}

#[test]
fn a_dead_site_is_revived_then_clocked_out() {
    for host in ["claude", "codex", "antigravity"] {
        compare_watchman(
            &format!("watch-revive-{host}"),
            |f| {
                site(f, host, OPEN);
                closing_records(f);
            },
            &call(
                host,
                &["--agent", "bash <project>/tick.sh", "--max-wakes", "5"],
            ),
            &normal,
        );
    }
}

#[test]
fn a_failing_agent_is_retried_every_wake() {
    for host in ["claude", "codex", "antigravity"] {
        compare_watchman(
            &format!("watch-fail-{host}"),
            |f| site(f, host, OPEN),
            &call(
                host,
                &["--agent", "bash <project>/fail.sh", "--max-wakes", "2"],
            ),
            &normal,
        );
    }
}

#[test]
fn an_agent_brought_back_to_a_done_shift_is_told_what_is_missing_and_the_shift_ends() {
    for host in ["claude", "codex", "antigravity"] {
        let f = Fixture::new(&format!("watch-held-{host}"));
        site(&f, host, TICKED);
        f.file("receipts/1.md", "# 1.\n\nShipped the one item.\n");
        // Its last tool call was long enough ago for every host to call the session gone.
        let last = nightshift_application::system::clock::epoch_now() - 3_600;
        f.file(".shift-pulse", &format!("{last} - - 0 -\n"));
        // It writes the page only when its order names it, as an agent that sees every item done does.
        for (name, body) in [
            (
                "obey.sh",
                "#!/usr/bin/env bash\necho called >>.nightshift/agent-calls\ncase \"$*\" in\n*receipts/architecture.md*) printf '# Architecture\\n\\nOne module.\\n' >.nightshift/receipts/architecture.md ;;\nesac\n",
            ),
            (
                "obey.ps1",
                "[IO.File]::AppendAllText((Join-Path (Get-Location) '.nightshift/agent-calls'), \"called`n\")\nif (\"$args\" -like '*receipts/architecture.md*') { [IO.File]::WriteAllText((Join-Path (Get-Location) '.nightshift/receipts/architecture.md'), \"# Architecture`n`nOne module.`n\") }\n",
            ),
        ] {
            std::fs::write(f.project.join(name), body).expect("the agent is written");
        }
        let args = ["--agent", "bash <project>/obey.sh", "--max-wakes", "5"];
        let (_, err, _) = native_watchman(&f, &call(host, &args));
        let ended = f.project.join(".nightshift/.ended").exists();
        assert!(
            ended,
            "{host}: the shift ended: {err}{}",
            read(&f, "shift-log.md")
        );
        // Once to write what is missing, once to clock out.
        assert_eq!(read(&f, "agent-calls").lines().count(), 2, "{host}: {err}");
    }
}

#[test]
fn a_shift_whose_agent_runs_no_hooks_keeps_its_watchman_after_failed_tries() {
    let f = Fixture::new("watch-no-hooks");
    site(&f, "codex", OPEN);
    // No hook ran, so no conversation is recorded: only the launch says whose shift it is.
    std::fs::remove_file(f.project.join(".nightshift/.shift-session")).expect("no session");
    f.file("worker-result", "host=codex\nexit=0\n");
    let last = nightshift_application::system::clock::epoch_now() - 3_600;
    f.file(".shift-pulse", &format!("{last} - - 0 -\n"));
    let args = ["--agent", "bash <project>/fail.sh", "--max-wakes", "2"];
    let (_, err, _) = native_watchman(&f, &call("codex", &args));
    let log = read(&f, "shift-log.md");
    assert!(!log.contains("shift is owned by"), "{log}{err}");
    assert!(read(&f, "agent-calls").lines().count() > 3, "{log}{err}");
}

/// The owner's rules, with `agent`, one of the scripts beside the site, as the one that brings the
/// shift back.
fn rules_with_agent(f: &Fixture, agent: &str) -> String {
    let script = f.project.join(agent).display().to_string();
    let command = if cfg!(windows) {
        format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -File {script}.ps1")
    } else {
        format!("bash {script}.sh")
    };
    let mut all: serde_json::Value = serde_json::from_str(&rules()).expect("the rules are JSON");
    all["watchAgent"] = command.into();
    all.to_string()
}

#[test]
fn a_rule_changed_while_the_watch_runs_holds_from_its_next_look() {
    let f = Fixture::new("watch-follows-rules");
    site(&f, "claude", OPEN);
    closing_records(&f);
    // The first agent brings nothing back, and the owner names another while it runs.
    for (name, body) in [
        (
            "swap.sh",
            "#!/usr/bin/env bash\ncp .nightshift/next.json .nightshift/rules.json\nexit 1\n",
        ),
        (
            "swap.ps1",
            "Copy-Item -Force '.nightshift/next.json' '.nightshift/rules.json'\nexit 1\n",
        ),
    ] {
        std::fs::write(f.project.join(name), body).expect("the agent is written");
    }
    f.file("rules.json", &rules_with_agent(&f, "swap"));
    f.file("next.json", &rules_with_agent(&f, "tick"));
    let (_, err, _) = native_watchman(&f, &call("claude", &["--max-wakes", "5"]));
    let list = std::fs::read_to_string(f.project.join(".nightshift/punch-list.md")).expect("reads");
    assert!(list.contains("- [x]"), "the second agent worked: {err}");
}

#[test]
fn the_time_a_dead_session_lay_there_is_not_work() {
    let f = Fixture::new("watch-gap");
    site(&f, "claude", OPEN);
    let last = nightshift_application::system::clock::epoch_now() - 3_600;
    f.file(".shift-pulse", &format!("{last} - - 0 -\n"));
    // Two rounds fail to bring it back: the gap is one, from its last tool call on.
    let args = ["--agent", "bash <project>/fail.sh", "--max-wakes", "2"];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    let pauses = read(&f, "usage/pauses.tsv");
    let gone = format!(
        "{}\tthe session ended and the shift was revived\n",
        last + 1
    );
    assert_eq!(pauses, gone, "{err}");
}

#[test]
fn only_a_usage_limit_is_told_as_one() {
    for (name, words, is_limit) in [
        (
            "connection",
            "API Error: Can't reach the API server (ENOTFOUND)",
            false,
        ),
        ("limit", "You've hit your 5-hour limit", true),
    ] {
        let f = Fixture::new(&format!("watch-cause-{name}"));
        site(&f, "claude", OPEN);
        let record = f.project.join("conversation.jsonl");
        let error = serde_json::json!({
            "type": "assistant",
            "isApiErrorMessage": true,
            "message": { "content": [{ "type": "text", "text": words }] },
        });
        std::fs::write(&record, format!("{error}\n")).expect("the conversation is written");
        f.file(
            ".shift-session",
            &format!("s1\n{}\n\n\nclaude\n", record.display()),
        );
        set_modified(
            &record,
            std::time::SystemTime::now() - std::time::Duration::from_hours(1),
        );
        for (script, body) in [
            (
                "says.sh",
                format!("#!/usr/bin/env bash\necho \"{words}\"\nexit 1\n"),
            ),
            ("says.ps1", format!("\"{words}\"\nexit 1\n")),
        ] {
            std::fs::write(f.project.join(script), body).expect("the agent is written");
        }
        let args = ["--agent", "bash <project>/says.sh", "--max-wakes", "1"];
        let (_, err, _) = native_watchman(&f, &call("claude", &args));
        let (log, pauses) = (read(&f, "shift-log.md"), read(&f, "usage/pauses.tsv"));
        assert_eq!(
            log.contains(&outage::started_line(outage::USAGE_LIMIT)),
            is_limit,
            "{log}{err}"
        );
        if is_limit {
            assert!(!log.contains(words), "{log}{err}");
        } else {
            assert!(
                log.contains(&outage::started_line(outage::NETWORK)),
                "{log}{err}"
            );
        }
        assert_eq!(pauses.contains("usage limit"), is_limit, "{pauses}{err}");
    }
}

fn rules_with_fallback(after: Option<i64>) -> String {
    let mut rules: serde_json::Value =
        serde_json::from_str(&rules()).expect("the rules template is JSON");
    rules["agents"]["coordinator"]["fallback"] = serde_json::json!([{ "host": "codex" }]);
    if let Some(after) = after {
        rules["agents"]["fallbackAfter"] = after.into();
    }
    rules.to_string()
}

fn moved_or_tried(log: &str) -> bool {
    log.contains("moved the coordinator") || log.contains("could not start the Coordinator")
}

const LOST: &str = r#"#!/usr/bin/env bash
before=$(grep -c called .nightshift/agent-calls 2>/dev/null)
before=${before:-0}
echo called >>.nightshift/agent-calls
if [ "$before" -lt 4 ]; then
  echo "API Error: Can't reach the API server (ENOTFOUND)"
  exit 1
fi
"#;

const LOST_PS: &str = r#"$calls = Join-Path (Get-Location) '.nightshift/agent-calls'
$before = 0
if (Test-Path $calls) { $before = [IO.File]::ReadAllLines($calls).Length }
[IO.File]::AppendAllText($calls, "called`n")
if ($before -lt 4) {
  "API Error: Can't reach the API server (ENOTFOUND)"
  exit 1
}
"#;

#[test]
fn a_network_error_never_moves_the_coordinator_and_the_shift_goes_on() {
    let f = Fixture::new("watch-network-fallback");
    site(&f, "claude", OPEN);
    f.file("rules.json", &rules_with_fallback(Some(2)));
    closing_records(&f);
    for (name, body) in [
        ("lost.sh", [LOST, TICK].concat()),
        ("lost.ps1", [LOST_PS, TICK_PS].concat()),
    ] {
        std::fs::write(f.project.join(name), body).expect("the agent is written");
    }
    let args = ["--agent", "bash <project>/lost.sh", "--max-wakes", "6"];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    let log = read(&f, "shift-log.md");
    assert!(
        !moved_or_tried(&log),
        "a lost connection stays on this host: {log}{err}"
    );
    assert!(
        read(&f, "punch-list.md").contains("- [x]"),
        "the shift goes on once the connection is back: {log}{err}"
    );
    assert!(
        read(&f, ".shift-session").contains("claude"),
        "the same host still owns the shift"
    );
}

#[test]
fn another_error_moves_the_coordinator_after_the_tries_that_are_set() {
    let f = Fixture::new("watch-other-fallback");
    site(&f, "claude", OPEN);
    f.file("rules.json", &rules_with_fallback(Some(2)));
    for (name, body) in [
        (
            "other.sh",
            "#!/usr/bin/env bash\necho called >>.nightshift/agent-calls\necho \"model not found\"\nexit 1\n",
        ),
        (
            "other.ps1",
            "[IO.File]::AppendAllText((Join-Path (Get-Location) '.nightshift/agent-calls'), \"called`n\")\n\"model not found\"\nexit 1\n",
        ),
    ] {
        std::fs::write(f.project.join(name), body).expect("the agent is written");
    }
    let args = ["--agent", "bash <project>/other.sh", "--max-wakes", "2"];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    let log = read(&f, "shift-log.md");
    assert!(
        moved_or_tried(&log),
        "another error still moves it: {log}{err}"
    );
}

#[test]
fn an_outage_takes_two_lines_and_its_tries_come_further_apart_until_the_shift_moves() {
    let f = Fixture::new("watch-outage");
    site(&f, "claude", "## Items\n- [ ] **1.**\n- [ ] **2.**\n");
    closing_records(&f);
    f.file("receipts/2.md", "# 2.\n\nShipped the other item.\n");
    for (name, body) in [
        ("outage.sh", [OUTAGE, TICK].concat()),
        ("outage.ps1", [OUTAGE_PS, TICK_PS].concat()),
    ] {
        std::fs::write(f.project.join(name), body).expect("the agent is written");
    }
    let args = ["--agent", "bash <project>/outage.sh", "--max-wakes", "9"];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    let log = std::fs::read_to_string(f.project.join(".nightshift/shift-log.md")).expect("reads");
    let over: Vec<Outage> = log.lines().filter_map(Outage::of_line).collect();
    let tries: Vec<usize> = over.iter().map(|o| o.tries).collect();
    assert_eq!(tries, [13, 4], "{log}\n{err}");
    assert!(over
        .iter()
        .all(|o| o.cause.contains("model not found") && o.ended == outage::BROUGHT_BACK));
    assert_eq!(log.matches("outage started").count(), 2, "{log}");
    assert_eq!(log.matches("resumed session returned").count(), 2, "{log}");
    assert_eq!(
        log.lines().count(),
        8,
        "armed, two outages and a clock-out: {log}"
    );
    let waits: Vec<&str> = err
        .lines()
        .filter_map(|l| l.split_once("next look in ").map(|(_, wait)| wait))
        .collect();
    assert_eq!(waits, ["20m", "40m", "60m", "60m", "20m"], "{err}");
}

#[test]
fn a_ticked_shift_is_clocked_out_once() {
    for host in ["claude", "codex", "antigravity"] {
        compare_watchman(
            &format!("watch-ticked-{host}"),
            |f| {
                site(f, host, TICKED);
                closing_records(f);
            },
            &call(
                host,
                &["--agent", "bash <project>/tick.sh", "--max-wakes", "3"],
            ),
            &normal,
        );
    }
}

/// The agent sent to clock a finished shift out comes back and the shift still stands, as it does
/// while an agent holds the plugin's hooks back: the watchman ends it, and once.
#[test]
fn a_finished_shift_its_agent_cannot_clock_out_is_ended_by_the_watchman() {
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_hours(2);
    for host in ["claude", "codex", "antigravity"] {
        let f = Fixture::new(&format!("watch-no-hook-{host}"));
        site(&f, host, TICKED);
        closing_records(&f);
        for quiet in [".shift-armed", ".shift-session", "punch-list.md"] {
            set_modified(&f.project.join(".nightshift").join(quiet), long_ago);
        }
        let args = ["--agent", "bash <project>/fail.sh", "--max-wakes", "3"];
        let (_, err, code) = native_watchman(&f, &call(host, &args));
        assert_eq!(code, 0, "{host}: {err}");
        let log = read(&f, "shift-log.md");
        assert!(
            f.project.join(".nightshift/.ended").exists()
                && !f.project.join(".nightshift/.shift-armed").exists(),
            "{host}: the shift ended: {log}{err}"
        );
        assert_eq!(read(&f, "agent-calls"), "called\n", "{host}: {log}");
        let why = read(&f, ".watch-reason");
        assert_eq!(why.lines().next(), Some("completed"), "{host}: {log}");
    }
}

#[test]
fn cursor_clocks_a_quiet_shift_out_itself() {
    for (name, punch, stop) in [
        ("ticked", TICKED, None),
        ("stop", OPEN, Some("owner asked\n")),
        ("open", OPEN, None),
    ] {
        compare_watchman(
            &format!("watch-cursor-{name}"),
            |f| {
                site(f, "cursor", punch);
                closing_records(f);
                if let Some(reason) = stop {
                    f.file("STOP", reason);
                }
            },
            &call(
                "cursor",
                &["--agent", "bash <project>/tick.sh", "--max-wakes", "3"],
            ),
            &normal,
        );
    }
}

/// A Claude site whose recorded conversation names its transcript, with one subagent beside it
/// still at work, last written `written`.
fn waiting_on_a_subagent(f: &Fixture, written: std::time::SystemTime) {
    site(f, "claude", OPEN);
    let t = f.project.join(".nightshift/t.jsonl");
    f.file(
        ".shift-session",
        &format!("s1\n{}\n\n\nclaude\n", t.display()),
    );
    f.file(
        "t.jsonl",
        "{\"type\":\"user\",\"message\":{\"content\":\"go\"}}\n",
    );
    f.file(
        "t/subagents/agent-a1.jsonl",
        "{\"type\":\"assistant\",\"isSidechain\":true,\"message\":{\"stop_reason\":\"tool_use\"}}\n",
    );
    set_modified(
        &f.project.join(".nightshift/t/subagents/agent-a1.jsonl"),
        written,
    );
}

#[test]
fn a_session_waiting_on_its_working_subagents_is_not_revived() {
    let args = ["--agent", "bash <project>/tick.sh", "--max-wakes", "3"];
    let punch = |f: &Fixture| {
        std::fs::read_to_string(f.project.join(".nightshift/punch-list.md")).expect("reads")
    };
    // Later than every wake of the watchman here, as a subagent that keeps writing.
    let throughout = std::time::SystemTime::now() + std::time::Duration::from_hours(1);
    let waiting = Fixture::new("watch-subagent-working");
    waiting_on_a_subagent(&waiting, throughout);
    let (_, err, _) = native_watchman(&waiting, &call("claude", &args));
    assert_eq!(
        punch(&waiting),
        OPEN,
        "no revival while a subagent works: {err}"
    );

    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_hours(2);
    let quiet = Fixture::new("watch-subagent-silent");
    waiting_on_a_subagent(&quiet, long_ago);
    let (_, err, _) = native_watchman(&quiet, &call("claude", &args));
    assert_eq!(
        punch(&quiet),
        TICKED,
        "a session whose subagent went silent is revived: {err}"
    );
}

fn read(f: &Fixture, rel: &str) -> String {
    std::fs::read_to_string(f.project.join(".nightshift").join(rel)).unwrap_or_default()
}

/// Every box is ticked but the item's receipt and the diagram were never written: the shift is
/// not over, so the watchman keeps it as it keeps a shift with an open box, reviving where it
/// would revive one, instead of clocking it out.
#[test]
fn a_ticked_shift_missing_its_closing_records_is_watched_as_an_open_one() {
    let args = ["--agent", "bash <project>/fail.sh", "--max-wakes", "2"];
    for host in ["claude", "cursor"] {
        let watched = |name: &str, punch: &str| {
            let f = Fixture::new(&format!("watch-{name}-{host}"));
            site(&f, host, punch);
            let (_, err, _) = native_watchman(&f, &call(host, &args));
            let ended = f.project.join(".nightshift/.ended").exists();
            (
                normal(&read(&f, "shift-log.md")),
                read(&f, "agent-calls"),
                ended,
                err,
            )
        };
        let (open_log, open_calls, open_ended, _) = watched("open-unclosed", OPEN);
        let (log, calls, ended, err) = watched("ticked-unclosed", TICKED);
        assert!(
            !log.contains("every box ticked but the shift never clocked out"),
            "{host}: a ticked shift missing its records is not clocked out: {log}{err}"
        );
        assert!(
            !log.contains("open boxes"),
            "{host}: no box is open, and the log says none is: {log}"
        );
        assert_eq!(
            (log.as_str(), calls.as_str(), ended),
            (open_log.as_str(), open_calls.as_str(), open_ended),
            "{host}: watched as the open shift is: {err}"
        );
    }
}

/// The owner's notify command, which keeps the summary it is given, in each platform's shell.
const KEEP_SUMMARY: &str = if cfg!(windows) {
    "[IO.File]::WriteAllText((Join-Path (Get-Location) '.nightshift/summary'), $env:NIGHTSHIFT_SUMMARY)"
} else {
    "printf '%s' \"$NIGHTSHIFT_SUMMARY\" >.nightshift/summary"
};

/// Quitting time passes on a quiet Cursor site with nobody to clock it out. A ticked shift missing
/// its closing records ends as the clock-out gate ends one: as done, with no stop-work order, and
/// with each missing record named on the morning page. A shift with an open box is cut short, and
/// so is one whose blocking evidence is missing too, which the gate would hold.
#[test]
fn cursor_calls_a_shift_done_at_quitting_time_when_only_its_closing_records_are_missing() {
    let named = "quitting time — the done shift ends with closing records missing: 1. has no receipt at .nightshift/receipts/1.md; receipts.evidence.architecture is on and .nightshift/receipts/architecture.md is not there";
    let left_open = "quitting time — shift ended, 1/2 done, items left open";
    for (name, punch, line, other_line, summary, stop) in [
        (
            "ticked",
            TICKED,
            named,
            "items left open",
            "shift done: 1/1",
            "",
        ),
        (
            "open",
            "## Items\n- [x] **1.**\n- [ ] **2.**\n",
            left_open,
            "closing records missing",
            "quitting time: 1/2 done, items left open",
            "deadline\n",
        ),
        (
            "evidence",
            "## Items\n- [x] **1.**\n  - Evidence: `ledger.csv`\n",
            "quitting time — shift ended, 1/1 done, items left open",
            "closing records missing",
            "quitting time: 1/1 done, items left open",
            "deadline\n",
        ),
    ] {
        let f = Fixture::new(&format!("watch-cursor-deadline-{name}"));
        site(&f, "cursor", punch);
        let mut rules: serde_json::Value =
            serde_json::from_str(&rules()).expect("the rules template is JSON");
        rules["notifyCommand"] = KEEP_SUMMARY.into();
        rules["receipts"]["evidence"]["check"] = "block".into();
        f.file("rules.json", &rules.to_string());
        f.file("deadline", "1700000000\n");
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_hours(2);
        set_modified(&f.project.join(".nightshift/.shift-armed"), long_ago);
        let args = ["--agent", "bash <project>/fail.sh", "--max-wakes", "2"];
        let (_, err, code) = native_watchman(&f, &call("cursor", &args));
        assert_eq!(code, 0, "{name}: {err}");
        let log = read(&f, "shift-log.md");
        assert!(
            f.project.join(".nightshift/.ended").exists(),
            "{name}: the shift ended: {log}{err}"
        );
        assert_eq!(read(&f, "agent-calls"), "", "{name}: no agent was called");
        let page = morning_page(&f);
        for (what, text) in [("shift log", &log), ("morning page", &page)] {
            assert!(text.contains(line), "{name}: the {what} says why: {text}");
            assert!(!text.contains(other_line), "{name}: the {what}: {text}");
        }
        assert_eq!(read(&f, "summary"), summary, "{name}: the owner is told");
        assert_eq!(read(&f, "STOP"), stop, "{name}: the stop-work order");
    }
}

/// The morning page the shift's ending wrote.
fn morning_page(f: &Fixture) -> String {
    std::fs::read_dir(f.project.join(".nightshift/receipts"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .find(|e| e.file_name().to_string_lossy().starts_with("morning-"))
        .and_then(|e| std::fs::read_to_string(e.path()).ok())
        .unwrap_or_default()
}

/// A background worker whose agent ran no hook exits with every box ticked, as a headless Cursor
/// always does and Codex does until its person trusts the hooks: its ending ends the shift only once
/// the item's receipt and the diagram are written, and says what is missing in the shift log until
/// then.
#[test]
fn worker_done_ends_a_ticked_shift_only_once_its_closing_records_are_there() {
    let each = ["cursor", "codex"].map(|host| [(host, false), (host, true)]);
    for (host, written) in each.into_iter().flatten() {
        let f = Fixture::new(&format!("worker-done-records-{host}-{written}"));
        site(&f, host, TICKED);
        f.file(".shift-lease", &format!("s1\n{host}\n1\nnonce1\n\n\n"));
        if written {
            closing_records(&f);
        }
        let result = f.project.join("worker-result");
        std::fs::write(&result, "").expect("the result file is made");
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(["worker-done", &result.display().to_string(), "0"])
            .arg(f.project.display().to_string())
            .args(["", "nonce1"])
            .current_dir(&f.project)
            .env("HOME", &f.project)
            .env("NIGHTSHIFT_LEASE_NONCE", "nonce1")
            .env("NIGHTSHIFT_LEASE_GENERATION", "1")
            .env("NIGHTSHIFT_HOST", host)
            .env(
                "NIGHTSHIFT_PLUGIN_ROOT",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
            );
        let (_, err, code) = execute(command, None);
        assert_eq!(code, 0, "worker-done records the ending either way: {err}");
        let log = read(&f, "shift-log.md");
        let ended = f.project.join(".nightshift/.ended").exists();
        let armed = f.project.join(".nightshift/.shift-armed").exists();
        assert_eq!(
            (ended, armed),
            (written, !written),
            "ended only with its records written: {log}{err}"
        );
        let refused = "worker: clock-out refused: DO NOT STOP — every item is ticked, but a ticked item's closing records are missing. 1. has no receipt at .nightshift/receipts/1.md: write the item's receipt at .nightshift/receipts/1.md.";
        assert_eq!(
            log.contains(refused),
            !written,
            "the refusal names what is missing: {log}"
        );
    }
}

/// The words that turn all ten of Codex's tool families off on `codex exec resume`, in its
/// descriptor's order: those of `codex exec`, with the key `--no-subagents` sets in place of that
/// flag, which `codex exec resume` does not take.
#[cfg(unix)]
const EVERY_CODEX_FAMILY_OFF_ON_RESUME: [&str; 24] = [
    "-c",
    "web_search=\"disabled\"",
    "--disable",
    "view_image",
    "--disable",
    "multi_agent_v2",
    "--disable",
    "multi_agent",
    "-c",
    "agents.enabled=false",
    "-c",
    "tools.update_plan.enabled=false",
    "-c",
    "tools.experimental_request_user_input.enabled=false",
    "--disable",
    "apps",
    "--disable",
    "image_generation",
    "--disable",
    "goals",
    "--disable",
    "sleep_tool",
    "--disable",
    "tool_suggest",
];

/// The Codex thread a revival resumes.
#[cfg(unix)]
const THREAD: &str = "0e6b6f0e-1111-4222-8333-444455556666";

/// A stand-in host CLI: it answers the registry probe, and as a revived worker records the command
/// line it is handed, one word to a line and ended by `===`, then fails, so the watchman goes on to
/// its next revival.
#[cfg(unix)]
const RECORDS_EACH_REVIVAL: &str = r#"case "$*" in
  agents*) echo '[]' ;;
  *' -p'*|exec*|*' exec '*)
    printf '%s\n' "$@" === >> "$HOME/revivals"
    cat > /dev/null
    exit 1 ;;
esac
"#;

/// The shift `night`, whose worker on `host` died long ago with the conversation `session`
/// recorded, its last pulse long stale, and a stand-in for the host's CLI first on the path. With
/// `on`, the rules turn on the template's tool selection for both hosts that can select.
#[cfg(unix)]
fn died_on(name: &str, host: &str, session: &str, on: bool) -> Fixture {
    let f = crate::competition::shift(name, "- [ ] **1. One.** <!-- id: aa11 -->\n");
    let bin = f.project.join(".home/bin");
    std::fs::create_dir_all(&bin).expect("a folder");
    crate::agents_gone::stand_in(&f, &bin.join(host), RECORDS_EACH_REVIVAL);
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!("{session}\n\n\n\n{host}\n"),
    );
    f.file(
        "shifts/night/runtime/.shift-pulse",
        &format!("1000000000 {session}\n"),
    );
    if on {
        crate::worker_start::turn_tool_selection_on(&f);
    }
    f
}

/// Wakes the watchman of `f`'s shift on `host` once, retrying at once, with `more` after its own
/// arguments, and gives back, word by word, the command line of each revival in turn: at least two.
#[cfg(unix)]
fn revivals(f: &Fixture, host: &str, more: &[&str]) -> Vec<Vec<String>> {
    let home = f.project.join(".home");
    let path = std::env::var("PATH").unwrap_or_default();
    let mut args = vec![
        "watchman",
        "--host",
        host,
        "--interval",
        "20",
        "--max-wakes",
        "1",
    ];
    args.extend(more);
    let (out, err, _) = crate::competition::ns_with(
        f,
        &args,
        &[
            ("PATH", format!("{}:{path}", home.join("bin").display())),
            ("NIGHTSHIFT_WATCH_SLEEP", "0".to_owned()),
            ("NIGHTSHIFT_WATCH_RETRY", "0 0".to_owned()),
            (
                "CLAUDE_CONFIG_DIR",
                home.join(".claude").display().to_string(),
            ),
            ("CODEX_HOME", home.join(".codex").display().to_string()),
        ],
    );
    let recorded = std::fs::read_to_string(home.join("revivals")).unwrap_or_default();
    let words: Vec<String> = recorded.lines().map(str::to_owned).collect();
    let lines: Vec<Vec<String>> = words
        .split(|word| word == "===")
        .filter(|line| !line.is_empty())
        .map(<[String]>::to_vec)
        .collect();
    let log = read(f, "shifts/night/runtime/shift-log.md");
    assert!(lines.len() >= 2, "two revivals: {lines:?} {out}{err}{log}");
    lines
}

/// The command line, word by word, of the first revival the watchman of `f`'s shift on `host`
/// makes on one wake, which resumes the recorded conversation, and of its last, which starts a
/// fresh one.
#[cfg(unix)]
fn revived(f: &Fixture, host: &str) -> [Vec<String>; 2] {
    let lines = revivals(f, host, &[]);
    let [resumed, .., fresh] = lines.as_slice() else {
        unreachable!("revivals gives two or more");
    };
    let continues = |line: &[String]| {
        line.iter()
            .any(|w| ["--resume", "--continue", "resume"].contains(&w.as_str()))
    };
    assert!(
        continues(resumed) && !continues(fresh),
        "{resumed:?} {fresh:?}"
    );
    [resumed.clone(), fresh.clone()]
}

/// A Claude Code worker the watchman revives, resumed or fresh, is handed the list its rules choose,
/// read again at the revival.
#[cfg(unix)]
#[test]
fn a_revived_claude_worker_is_handed_its_tools_resumed_or_fresh() {
    let f = died_on("revived-tools-claude", "claude", "s1", true);
    let [resumed, fresh] = revived(&f, "claude");
    assert!(
        resumed.windows(2).any(|w| w == ["--resume", "s1"]),
        "{resumed:?}"
    );
    for line in [&resumed, &fresh] {
        assert_eq!(selection_words(line), [CLAUDE_TOOLS], "{line:?}");
    }
}

/// A Codex worker the watchman revives is handed the words that turn each family its list leaves out
/// off for the launch it gets: those of `codex exec resume` when it resumes the recorded thread,
/// those of `codex exec` when it starts afresh. Neither command line, the words the watchman builds
/// and those the revival adds, names the shell.
#[cfg(unix)]
#[test]
fn a_revived_codex_worker_is_handed_the_switches_of_its_launch_and_keeps_its_shell() {
    let f = died_on("revived-tools-codex", "codex", THREAD, true);
    let [resumed, fresh] = revived(&f, "codex");
    assert_eq!(resumed[..2], ["exec", "resume"], "{resumed:?}");
    assert!(resumed.iter().any(|w| w == THREAD), "{resumed:?}");
    assert!(
        resumed
            .windows(EVERY_CODEX_FAMILY_OFF_ON_RESUME.len())
            .any(|w| w == EVERY_CODEX_FAMILY_OFF_ON_RESUME),
        "{resumed:?}"
    );
    assert!(
        !resumed.iter().any(|w| w == "--no-subagents"),
        "{resumed:?}"
    );
    assert_eq!(fresh[0], "exec", "{fresh:?}");
    assert!(
        fresh
            .windows(EVERY_CODEX_FAMILY_OFF.len())
            .any(|w| w == EVERY_CODEX_FAMILY_OFF),
        "{fresh:?}"
    );
    keeps_its_shell(&resumed);
    keeps_its_shell(&fresh);
}

/// Gives `f`'s shift the claude list of the template without `tool`.
#[cfg(unix)]
fn leave_out_of_the_claude_list(f: &Fixture, tool: &str) {
    let listed: Vec<&str> = CLAUDE_TOOLS
        .trim_start_matches("--tools=")
        .split(',')
        .collect();
    assert!(listed.contains(&tool), "the template lists {tool}");
    let rest: Vec<&str> = listed.into_iter().filter(|name| *name != tool).collect();
    let at = ["agents", "toolSelection", "claude", "tools"];
    crate::support::shift_rule(f, "night", &at, rest.into());
}

/// A Claude Code worker the watchman revives under a list that leaves out a tool it cannot run
/// without is handed the list with that tool added, resumed and fresh, and the shift log says so
/// once.
#[cfg(unix)]
#[test]
fn a_revived_claude_worker_gets_a_tool_its_list_leaves_out_and_the_log_says_so_once() {
    let f = died_on("revived-tools-added", "claude", "s1", true);
    leave_out_of_the_claude_list(&f, "Skill");
    let completed = "--tools=Bash,Read,Edit,Write,ToolSearch,PowerShell,Monitor,Skill";
    for line in revived(&f, "claude") {
        assert_eq!(selection_words(&line), [completed], "{line:?}");
    }
    let log = read(&f, "shifts/night/runtime/shift-log.md");
    assert_eq!(log.matches(SKILL_ADDED).count(), 1, "{log}");
}

/// A Codex worker the watchman revives under a list that names no family gets nothing added, and
/// the shift log says nothing of it.
#[cfg(unix)]
#[test]
fn a_revived_codex_worker_gets_nothing_added() {
    let f = died_on("revived-tools-added-codex", "codex", THREAD, true);
    let [_, fresh] = revived(&f, "codex");
    assert!(
        fresh
            .windows(EVERY_CODEX_FAMILY_OFF.len())
            .any(|w| w == EVERY_CODEX_FAMILY_OFF),
        "{fresh:?}"
    );
    let log = read(&f, "shifts/night/runtime/shift-log.md");
    assert!(!log.contains("tools added"), "{log}");
}

/// With tool selection off, no worker the watchman revives, resumed or fresh, is handed a list or a
/// switch, and a Codex one keeps its shell.
#[cfg(unix)]
#[test]
fn with_tool_selection_off_no_revived_worker_is_handed_a_tool_flag() {
    for (host, session) in [("claude", "s1"), ("codex", THREAD)] {
        let f = died_on(&format!("revived-tools-off-{host}"), host, session, false);
        for line in revived(&f, host) {
            assert_eq!(
                selection_words(&line),
                [] as [&String; 0],
                "{host}: {line:?}"
            );
            keeps_its_shell(&line);
        }
    }
}

/// The owner's own watch agent, a Claude Code command that sets its own list, keeps that list at
/// every revival: the rules' list is not added beside it.
#[cfg(unix)]
#[test]
fn an_owners_own_list_wins_over_the_rules_at_every_revival() {
    let f = died_on("revived-tools-owners-list", "claude", "s1", true);
    let agent = ["--agent", "claude --tools=Read -p"];
    for line in revivals(&f, "claude", &agent) {
        assert_eq!(selection_words(&line), ["--tools=Read"], "{line:?}");
    }
}

/// The owner's own watch agent, a program other than the host's CLI, is handed no list: its command
/// line is the owner's to make.
#[cfg(unix)]
#[test]
fn an_owners_watch_agent_that_is_not_the_hosts_cli_is_handed_no_list() {
    let f = died_on("revived-tools-owners-script", "claude", "s1", true);
    let script = f.project.join(".home/bin/claude");
    let agent = format!("sh {} --verbose -p", script.display());
    for line in revivals(&f, "claude", &["--agent", &agent]) {
        assert_eq!(line[..2], ["--verbose", "-p"], "{line:?}");
        assert_eq!(selection_words(&line), [] as [&String; 0], "{line:?}");
    }
}

/// The owner's own watch agent, the CLI of a host other than its shift's, is handed none of either
/// host's tool flags at any revival: a claude shift's that starts Codex gets no list, and a codex
/// shift's that starts Claude Code no switches.
#[cfg(unix)]
#[test]
fn an_owners_watch_agent_that_starts_another_hosts_cli_is_handed_no_tools_at_any_revival() {
    for (host, session, other, agent) in [
        ("claude", "s1", "codex", "codex exec"),
        ("codex", THREAD, "claude", "claude --verbose -p"),
    ] {
        let f = died_on(
            &format!("revived-tools-other-cli-{host}"),
            host,
            session,
            true,
        );
        let other_cli = f.project.join(".home/bin").join(other);
        crate::agents_gone::stand_in(&f, &other_cli, RECORDS_EACH_REVIVAL);
        let its_words: Vec<&str> = agent.split_whitespace().skip(1).collect();
        for line in revivals(&f, host, &["--agent", agent]) {
            assert_eq!(line[..its_words.len()], its_words[..], "{host}: {line:?}");
            assert_eq!(
                selection_words(&line),
                [] as [&String; 0],
                "{host}: {line:?}"
            );
        }
    }
}

/// The owner's own watch agent, a Codex command that resumes a thread, is handed the words of
/// `codex exec resume` at every revival, the later ones too: the command it runs, not the revival's
/// turn, says it resumes, an option before `resume` or before `exec` too.
#[cfg(unix)]
#[test]
fn an_owners_codex_command_that_resumes_is_handed_the_resume_switches_at_every_revival() {
    for (name, agent) in [
        ("revived-tools-owners-resume", "codex exec resume --last"),
        (
            "revived-tools-owners-resume-config-first",
            "codex -c model=o3 exec resume --last",
        ),
        (
            "revived-tools-owners-resume-option-between",
            "codex exec --skip-git-repo-check resume --last",
        ),
    ] {
        let f = died_on(name, "codex", THREAD, true);
        let its_words: Vec<&str> = agent.split_whitespace().skip(1).collect();
        for line in revivals(&f, "codex", &["--agent", agent]) {
            assert_eq!(line[..its_words.len()], its_words[..], "{line:?}");
            assert!(
                line.windows(EVERY_CODEX_FAMILY_OFF_ON_RESUME.len())
                    .any(|w| w == EVERY_CODEX_FAMILY_OFF_ON_RESUME),
                "{line:?}"
            );
            assert!(!line.iter().any(|w| w == "--no-subagents"), "{line:?}");
            keeps_its_shell(&line);
        }
    }
}

/// A project Git repository, so a revival can prove itself with a commit and leave the punch list
/// as it is.
fn as_repo(f: &Fixture) {
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(&f.project)
            .status()
            .expect("git runs");
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    std::fs::write(f.project.join("work.txt"), "start\n").expect("the work file is written");
    git(&["add", "work.txt"]);
    git(&["commit", "-q", "-m", "start"]);
}

fn rules_with_tell(after: Option<i64>, notify: Option<&str>) -> String {
    let mut rules: serde_json::Value =
        serde_json::from_str(&rules()).expect("the rules template is JSON");
    if let Some(after) = after {
        rules["recovery"]["tellAfterDeaths"] = after.into();
    }
    if let Some(notify) = notify {
        rules["notifyCommand"] = notify.into();
    }
    rules.to_string()
}

/// Notices the watchman parked on the shift's page.
fn notices(f: &Fixture) -> Vec<String> {
    read(f, "parking-lot.md")
        .lines()
        .filter(|l| l.contains("[notice]"))
        .map(str::to_owned)
        .collect()
}

/// An agent that logs its call, commits so the revival takes, and names `cause`.
fn dies_of(cause: &str) -> (String, String) {
    (
        format!(
            "#!/usr/bin/env bash\necho called >>.nightshift/agent-calls\nn=$(grep -c called .nightshift/agent-calls)\necho \"work $n\" > work.txt\ngit add work.txt\ngit commit -q -m \"work $n\"\necho \"{cause}\"\nexit 1\n"
        ),
        format!(
            "[IO.File]::AppendAllText((Join-Path (Get-Location) '.nightshift/agent-calls'), \"called`n\")\n$n = [IO.File]::ReadAllLines((Join-Path (Get-Location) '.nightshift/agent-calls')).Length\nSet-Content -Path work.txt -Value \"work $n\"\ngit add work.txt\ngit commit -q -m \"work $n\"\n\"{cause}\"\nexit 1\n"
        ),
    )
}

fn write_agent(f: &Fixture, name: &str, body: &(String, String)) {
    std::fs::write(f.project.join(format!("{name}.sh")), &body.0).expect("the agent is written");
    std::fs::write(f.project.join(format!("{name}.ps1")), &body.1).expect("the agent is written");
}

const KEEP_TELLS: &str = if cfg!(windows) {
    "[IO.File]::AppendAllText((Join-Path (Get-Location) '.nightshift/notify-runs'), $env:NIGHTSHIFT_SUMMARY + [Environment]::NewLine)"
} else {
    "printf '%s\\n' \"$NIGHTSHIFT_SUMMARY\" >>.nightshift/notify-runs"
};

#[test]
fn three_deaths_of_one_cause_tell_once_and_the_watchman_goes_on() {
    let f = Fixture::new("watch-tell-deaths");
    site(&f, "claude", OPEN);
    as_repo(&f);
    f.file("rules.json", &rules_with_tell(None, Some(KEEP_TELLS)));
    write_agent(&f, "dies", &dies_of("model not found"));
    let args = ["--agent", "bash <project>/dies.sh", "--max-wakes", "3"];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    let told = notices(&f);
    assert_eq!(told.len(), 1, "told once at the third death: {told:?}{err}");
    assert!(
        told[0].contains("model not found") && told[0].contains("Open item: 1"),
        "the notice names the cause and the open item: {told:?}"
    );
    let runs = read(&f, "notify-runs");
    assert_eq!(
        runs.lines().count(),
        1,
        "the notify command runs once: {runs}{err}"
    );
    let args = ["--agent", "bash <project>/dies.sh", "--max-wakes", "1"];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    assert_eq!(
        notices(&f).len(),
        1,
        "the fourth death does not tell again: {err}"
    );
    assert_eq!(
        read(&f, "notify-runs").lines().count(),
        1,
        "the notify command does not run again: {err}"
    );
    assert!(
        f.project.join(".nightshift/.shift-armed").exists(),
        "the shift stays armed"
    );
    assert!(
        read(&f, "agent-calls").lines().count() >= 4,
        "the watchman kept trying"
    );
}

const TICK_ON_SECOND: &str = r#"#!/usr/bin/env bash
echo called >>.nightshift/agent-calls
n=$(grep -c called .nightshift/agent-calls)
echo "work $n" > work.txt
git add work.txt
git commit -q -m "work $n"
if [ "$n" -eq 2 ]; then
  awk 'BEGIN{d=0} !d && /^- \[ \]/{sub(/\[ \]/,"[x]");d=1} {print}' .nightshift/punch-list.md >.nightshift/pl.tmp
  mv .nightshift/pl.tmp .nightshift/punch-list.md
fi
echo "model not found"
exit 1
"#;

const TICK_ON_SECOND_PS: &str = r#"[IO.File]::AppendAllText((Join-Path (Get-Location) '.nightshift/agent-calls'), "called`n")
$n = [IO.File]::ReadAllLines((Join-Path (Get-Location) '.nightshift/agent-calls')).Length
Set-Content -Path work.txt -Value "work $n"
git add work.txt
git commit -q -m "work $n"
if ($n -eq 2) {
  $list = Join-Path (Get-Location) '.nightshift/punch-list.md'
  $text = [IO.File]::ReadAllText($list)
  $open = [regex]'(?m)^- \[ \]'
  [IO.File]::WriteAllText($list, $open.Replace($text, '- [x]', 1))
}
"model not found"
exit 1
"#;

#[test]
fn a_tick_between_deaths_starts_the_count_again() {
    let f = Fixture::new("watch-tell-tick");
    site(&f, "claude", "## Items\n- [ ] **1.**\n- [ ] **2.**\n");
    as_repo(&f);
    write_agent(
        &f,
        "tick-second",
        &(TICK_ON_SECOND.to_owned(), TICK_ON_SECOND_PS.to_owned()),
    );
    let args = [
        "--agent",
        "bash <project>/tick-second.sh",
        "--max-wakes",
        "4",
    ];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    assert!(
        notices(&f).is_empty(),
        "a tick after the second death starts the count again: {}{err}",
        read(&f, "parking-lot.md")
    );
    let args = [
        "--agent",
        "bash <project>/tick-second.sh",
        "--max-wakes",
        "1",
    ];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    assert_eq!(
        notices(&f).len(),
        1,
        "three deaths after the tick tell once: {err}"
    );
}

const TWO_CAUSES: &str = r#"#!/usr/bin/env bash
echo called >>.nightshift/agent-calls
n=$(grep -c called .nightshift/agent-calls)
echo "work $n" > work.txt
git add work.txt
git commit -q -m "work $n"
if [ "$n" -le 2 ]; then
  echo "model not found"
else
  echo "disk full"
fi
exit 1
"#;

const TWO_CAUSES_PS: &str = r#"[IO.File]::AppendAllText((Join-Path (Get-Location) '.nightshift/agent-calls'), "called`n")
$n = [IO.File]::ReadAllLines((Join-Path (Get-Location) '.nightshift/agent-calls')).Length
Set-Content -Path work.txt -Value "work $n"
git add work.txt
git commit -q -m "work $n"
if ($n -le 2) { "model not found" } else { "disk full" }
exit 1
"#;

#[test]
fn another_cause_starts_the_death_count_again() {
    let f = Fixture::new("watch-tell-cause");
    site(&f, "claude", OPEN);
    as_repo(&f);
    write_agent(
        &f,
        "two-causes",
        &(TWO_CAUSES.to_owned(), TWO_CAUSES_PS.to_owned()),
    );
    let args = [
        "--agent",
        "bash <project>/two-causes.sh",
        "--max-wakes",
        "4",
    ];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    assert!(
        notices(&f).is_empty(),
        "another cause starts the count again: {}{err}",
        read(&f, "parking-lot.md")
    );
    let args = [
        "--agent",
        "bash <project>/two-causes.sh",
        "--max-wakes",
        "1",
    ];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    let told = notices(&f);
    assert_eq!(
        told.len(),
        1,
        "three deaths of the new cause tell once: {err}"
    );
    assert!(
        told[0].contains("disk full"),
        "the notice names the cause that counted: {told:?}"
    );
}

#[test]
fn tell_after_deaths_zero_tells_nothing() {
    let f = Fixture::new("watch-tell-off");
    site(&f, "claude", OPEN);
    as_repo(&f);
    f.file("rules.json", &rules_with_tell(Some(0), Some(KEEP_TELLS)));
    write_agent(&f, "dies", &dies_of("model not found"));
    let args = ["--agent", "bash <project>/dies.sh", "--max-wakes", "4"];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    assert!(
        notices(&f).is_empty(),
        "0 tells nothing: {}{err}",
        read(&f, "parking-lot.md")
    );
    assert_eq!(
        read(&f, "notify-runs"),
        "",
        "the notify command stays quiet: {err}"
    );
    assert!(
        read(&f, "agent-calls").lines().count() >= 4,
        "the watchman kept trying"
    );
}

#[test]
fn a_session_that_ends_its_turn_well_is_no_death() {
    let f = Fixture::new("watch-tell-well");
    site(&f, "claude", OPEN);
    as_repo(&f);
    let (sh, ps) = dies_of("Waiting for the agents.");
    write_agent(
        &f,
        "waits",
        &(
            sh.replace("exit 1", "exit 0"),
            ps.replace("exit 1", "exit 0"),
        ),
    );
    let args = ["--agent", "bash <project>/waits.sh", "--max-wakes", "4"];
    let (_, err, _) = native_watchman(&f, &call("claude", &args));
    assert!(
        read(&f, "agent-calls").lines().count() >= 4,
        "the watchman brought it back each time: {err}"
    );
    assert!(
        notices(&f).is_empty(),
        "nothing failed, so nothing is told: {}",
        read(&f, "parking-lot.md")
    );
}
