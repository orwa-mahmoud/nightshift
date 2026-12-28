//! What a host says is left of its subscription reaches the shift's event log from the hooks that
//! already run, once per change, with the account as a digest and nothing private beside it.

use std::path::Path;

use nightshift_application::host::allowance;
use nightshift_application::project::site::Site;
use nightshift_application::system::clock;
use nightshift_domain::allowance::{standing, Availability, Standing, Window};

use crate::support::{native_hook, Fixture, HookCall};

const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";

fn armed(f: &Fixture, host: &str) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", PUNCH);
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file(
        "shifts/night/runtime/.shift-session",
        &format!("s1\n\n\n\n{host}\n"),
    );
}

fn signed_in(project: &Path) -> Vec<(String, String)> {
    let at = |rel: &str| project.join(rel).display().to_string();
    let mut env: Vec<(String, String)> = [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CODEX_API_KEY",
    ]
    .map(|name| (name.to_owned(), String::new()))
    .to_vec();
    env.extend([
        ("CLAUDE_CODE_ENTRYPOINT".into(), "cli".into()),
        ("CLAUDE_CONFIG_DIR".into(), at(".nightshift/claude")),
        ("CODEX_HOME".into(), at(".nightshift/codex")),
        ("CLAUDE_PROJECT_DIR".into(), project.display().to_string()),
        ("CODEX_PROJECT_DIR".into(), project.display().to_string()),
    ]);
    env
}

fn hook(f: &Fixture, host: &str, hook: &str) {
    let env = signed_in;
    let (_, err, code) = native_hook(
        f,
        &HookCall {
            host,
            hook,
            payload: r#"{"session_id":"s1","tool_name":"Bash","transcript_path":"<project>/.nightshift/t.jsonl"}"#,
            env: &env,
        },
    );
    assert_eq!(code, 0, "{err}");
}

fn recorded(f: &Fixture) -> (Vec<Standing>, usize, String) {
    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let seen = allowance::read(&site);
    let dir = site.path("events").expect("an events folder");
    let text: String = std::fs::read_dir(dir)
        .expect("the events are there")
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("allowance"))
        .filter_map(|e| crate::support::read_record(e.path()).ok())
        .collect();
    (standing(&seen, clock::epoch_now()), seen.len(), text)
}

#[test]
fn a_claude_refusal_is_recorded_when_the_turn_ends() {
    let f = Fixture::new("allowance-claude");
    armed(&f, "claude");
    f.file(
        "claude/.claude.json",
        r#"{"oauthAccount":{"accountUuid":"account-id","organizationUuid":"organization-id","emailAddress":"someone@example.invalid"}}"#,
    );
    f.file("t.jsonl", "{\"type\":\"user\"}\n");
    hook(&f, "claude", "pulse");
    let (now, count, _) = recorded(&f);
    assert_eq!(count, 1);
    assert_eq!(now[0].workers, ["s1"]);
    assert!(now[0].source.account.is_some() && now[0].readings.is_empty());

    f.file(
        "t.jsonl",
        r#"{"type":"assistant","timestamp":"2026-12-12T10:00:00.120Z","isApiErrorMessage":true,"error":"rate_limit","message":{"model":"<synthetic>","content":[{"type":"text","text":"You've hit your usage limit"}]},"quotaLimits":{"status":"rejected","resetsAt":4000000000,"rateLimitType":"seven_day"}}
"#,
    );
    hook(&f, "claude", "clock-out-gate");
    hook(&f, "claude", "clock-out-gate");
    let (now, count, text) = recorded(&f);
    assert_eq!(count, 2, "the refusal once: {text}");
    let week = &now[0].readings[0];
    assert_eq!(week.window, Window::Weekly);
    assert_eq!(week.availability, Availability::Limited);
    assert_eq!(week.resets_at, Some(4_000_000_000));
    for private in [
        "account-id",
        "organization-id",
        "example.invalid",
        "hit your",
    ] {
        assert!(!text.contains(private), "{private} is in {text}");
    }
}

#[test]
fn a_codex_pulse_records_what_is_left_of_each_window() {
    let f = Fixture::new("allowance-codex");
    armed(&f, "codex");
    f.file(
        "t.jsonl",
        r#"{"timestamp":"2026-12-12T10:00:00.120Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{"limit_id":"codex","primary":{"used_percent":12.0,"window_minutes":300,"resets_at":3999999000},"secondary":{"used_percent":40.0,"window_minutes":10080,"resets_at":4000000000},"plan_type":"plus"}}}
"#,
    );
    hook(&f, "codex", "pulse");
    hook(&f, "codex", "pulse");
    let (now, count, text) = recorded(&f);
    assert_eq!(count, 2, "{text}");
    assert_eq!(now[0].source.account, None, "nobody is signed in");
    let left: Vec<Option<f64>> = now[0].readings.iter().map(|r| r.remaining).collect();
    assert_eq!(left, [Some(88.0), Some(60.0)]);
}

/// What a headless `claude` prints of its weekly window, with `used` of it spent.
fn weekly(used: f64) -> String {
    serde_json::json!({ "type": "rate_limit_event", "session_id": "s1", "rate_limit_info": {
        "status": "allowed", "resetsAt": 4_000_000_000_i64, "rateLimitType": "seven_day", "overageStatus": "rejected", "isUsingOverage": false,
        "unifiedWindows": { "seven_day": { "utilization": used, "resetsAt": 4_000_000_000_i64, "status": "allowed" } },
    } })
    .to_string()
}

#[test]
fn what_a_claude_conversation_prints_is_kept_once_it_works_a_shift() {
    let f = Fixture::new("allowance-claude-chat");
    let adapter =
        nightshift_application::host::host_adapter::for_host("claude").expect("its adapter");
    let says = |used: f64, at: i64| {
        allowance::observe_chat(&f.project, adapter, "s1", &weekly(used), at).expect("it is kept")
    };
    assert!(!says(0.08, 1_797_069_600), "no shift yet");
    armed(&f, "claude");
    assert!(says(0.08, 1_797_069_600));
    assert!(says(0.08, 1_797_069_700));
    assert!(says(0.093, 1_797_069_800));
    let (now, count, text) = recorded(&f);
    assert_eq!(count, 2, "{text}");
    assert_eq!(now[0].workers, ["s1"]);
    assert_eq!(now[0].readings[0].remaining, Some(90.7));
}

/// A stand-in for the CLI that prints its usage only when it is asked for a stream, as Claude Code
/// does, and fails with `error` when there is one.
#[cfg(unix)]
fn background_worker(name: &str, error: &str) -> (Fixture, Site) {
    let f = crate::competition::shift(name, "- [ ] **1. One.** <!-- id: aa11 -->\n");
    let bin = f.project.join(".home/bin");
    std::fs::create_dir_all(&bin).expect("a folder");
    let result = serde_json::json!({ "type": "result", "subtype": "success", "is_error": !error.is_empty(), "result": if error.is_empty() { "Done." } else { error } });
    let reply = serde_json::json!({ "type": "assistant", "timestamp": "2026-12-18T05:00:00.000Z", "message": { "content": [{ "type": "text", "text": "The API said Credit balance is too low in the test." }] } });
    crate::support::write_record(
        bin.join("stream"),
        format!("{reply}\n{}\n{result}\n", weekly(0.25)),
    )
    .expect("its stream");
    crate::agents_gone::stand_in(
        &f,
        &bin.join("claude"),
        &format!(
            "sleep 3\ncase \"$*\" in *'--output-format stream-json --verbose'*) cat '{}';; esac\nexit {}\n",
            bin.join("stream").display(),
            i32::from(!error.is_empty())
        ),
    );
    let path = std::env::var("PATH").unwrap_or_default();
    let (out, err, code) = crate::competition::ns_with(
        &f,
        &["start-agent", "--item", "aa11", "--host", "claude"],
        &[
            ("PATH", format!("{}:{path}", bin.display())),
            ("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "1".to_owned()),
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while nightshift_application::crew::agents::worker_result(&site, "night-builder-aa11", "exit")
        .is_none()
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the worker never ended"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    (f, site)
}

#[cfg(unix)]
#[test]
fn a_background_claude_worker_leaves_what_it_printed_of_its_allowance() {
    let (_f, site) = background_worker("allowance-worker", "");
    let seen = allowance::read(&site.for_shift("night-builder-aa11"));
    let left: Vec<_> = seen
        .iter()
        .filter_map(|o| o.reading.as_ref())
        .map(|r| (r.at, r.window, r.remaining))
        .collect();
    assert_eq!(left, [(1_797_570_000, Window::Weekly, Some(75.0))]);
    let log =
        crate::support::read_record(site.path("shift-log").expect("its path")).expect("the log");
    assert!(
        log.contains("Builder of item aa11 clocked out: its process finished"),
        "{log}"
    );
}

#[cfg(unix)]
#[test]
fn a_background_claude_worker_that_streams_still_says_why_it_failed() {
    let (_f, site) = background_worker(
        "allowance-worker-failed",
        "You've hit your weekly limit · resets 9am (Asia/Dubai)",
    );
    let log =
        crate::support::read_record(site.path("shift-log").expect("its path")).expect("the log");
    assert!(
        log.contains("Builder of item aa11 left: out of usage · “You've hit your weekly limit · resets 9am (Asia/Dubai)”"),
        "{log}"
    );
}
