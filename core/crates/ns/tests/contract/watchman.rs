//! The native watchman acts as each host's shell watchman does: it stands down on a stop-work
//! order, an ended shift and a clean session end, revives a dead site through the owner's agent
//! and clocks it out once every box is ticked, retries an agent that fails, clocks out a ticked
//! shift, and on Cursor clocks a quiet shift out itself.

use std::path::Path;

use nightshift_domain::outage::{self, Outage};
use regex::Regex;

use crate::support::{compare_watchman, native_watchman, set_modified, Fixture, WatchCall};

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
            |f| site(f, host, OPEN),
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
fn an_outage_takes_two_lines_and_its_tries_come_further_apart_until_the_shift_moves() {
    let f = Fixture::new("watch-outage");
    site(&f, "claude", "## Items\n- [ ] **1.**\n- [ ] **2.**\n");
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
            |f| site(f, host, TICKED),
            &call(
                host,
                &["--agent", "bash <project>/tick.sh", "--max-wakes", "3"],
            ),
            &normal,
        );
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
    let soon = std::time::SystemTime::now() + std::time::Duration::from_hours(1);
    let waiting = Fixture::new("watch-subagent-working");
    waiting_on_a_subagent(&waiting, soon);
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
