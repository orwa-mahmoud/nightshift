//! What a host says is left of its subscription reaches the shift's event log from the hooks that
//! already run, once per change, with the account as a digest and nothing private beside it.

use std::path::Path;

use nightshift_domain::allowance::{standing, Availability, Standing, Window};
use nightshift_infra::{allowance, clock, site::Site};

use crate::support::{native_hook, Fixture, HookCall};

const PUNCH: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";

fn armed(f: &Fixture, host: &str) {
    f.file("state-version", "4\n");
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
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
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
