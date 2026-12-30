//! Late ticks, the spend inside a window, the usage-limit pauses a window holds and the host-total
//! helpers answer as the shell does, for readings with and without a model.

use std::path::Path;
use std::process::Command;

use crate::support::Fixture;
use nightshift_application::host::usage;
use nightshift_application::project::site::Site;
use nightshift_domain::usage::{hosts_add, merge_hosts, span_marked};
use nightshift_domain::usage_scan::epoch_of;

fn shell(site: &Fixture, call: &str, args: &[&str]) -> (String, bool) {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .arg("bash")
            .arg(site.project.join(".nightshift"))
            .args(args)
            .env("NIGHTSHIFT_SHIFT", "night");
        crate::recorded::shell(&mut command)
    };
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.success(),
    )
}

fn at(iso: &str) -> i64 {
    epoch_of(iso).expect("a real moment")
}

fn count(iso: &str, input: u32, output: u32) -> String {
    format!(
        "{{\"timestamp\":\"{iso}.000Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"info\":{{\"total_token_usage\":{{\"input_tokens\":{input},\"cached_input_tokens\":0,\"output_tokens\":{output},\"reasoning_output_tokens\":0,\"total_tokens\":{}}}}}}}}}\n",
        input + output
    )
}

fn rollout() -> String {
    [
        "{\"timestamp\":\"2026-11-30T10:00:00.000Z\",\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-5.5\"}}\n".to_owned(),
        count("2026-11-30T10:00:00", 1000, 100),
        "{\"timestamp\":\"2026-11-30T10:10:00.000Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"content\":\"the list reads - [x] **2. Second item.**\"}}\n".to_owned(),
        count("2026-11-30T10:15:00", 2000, 200),
        "{\"timestamp\":\"2026-11-30T10:20:00.000Z\",\"type\":\"response_item\",\"payload\":{\"type\":\"custom_tool_call\",\"input\":\"-- [ ] **2. Second item.**\\n+- [x] **2. Second item.**\"}}\n".to_owned(),
        count("2026-11-30T10:40:00", 5000, 500),
    ]
    .concat()
}

fn transcript() -> String {
    [
        r#"{"type":"assistant","timestamp":"2026-11-30T10:01:00.000Z","requestId":"r1","message":{"model":"opus","usage":{"input_tokens":10,"output_tokens":2}}}"#,
        r#"{"type":"user","isMeta":true,"timestamp":"2026-11-30T10:30:00.000Z","message":{"content":"Usage limit reached"}}"#,
        r#"{"type":"user","timestamp":"2026-11-30T11:00:00.000Z","message":{"content":"go on"}}"#,
        r#"{"type":"assistant","timestamp":"2026-11-30T11:01:00.000Z","requestId":"r2","message":{"model":"opus","usage":{"input_tokens":30,"output_tokens":4}}}"#,
    ]
    .iter()
    .fold(String::new(), |out, l| out + l + "\n")
}

/// One site holding the rollout and the session, read through the shell's own writers.
fn readings(site: &Fixture, model: &str) {
    site.file("state-version", "5\n");
    site.file("shifts/night/punch-list.md", "# Punch List — night\n");
    site.file("rollout.jsonl", &rollout());
    site.file("session.jsonl", &transcript());
    let ns = site.project.join(".nightshift");
    let r = ns.join("rollout.jsonl").to_string_lossy().into_owned();
    let t = ns.join("session.jsonl").to_string_lossy().into_owned();
    let arm = at("2026-11-30T09:59:00").to_string();
    let tick = at("2026-11-30T10:05:00").to_string();
    shell(site, "ns_usage_mark \"$1\" arm arm \"$2\"", &[&arm]);
    shell(
        site,
        "ns_usage_record \"$@\"",
        &[
            "codex",
            model,
            "rollout",
            &r,
            "0",
            "input=1000,cache_write=0,cache_read=0,output=100,reasoning=0",
        ],
    );
    shell(
        site,
        "ns_usage_record \"$@\"",
        &[
            "codex",
            model,
            "rollout",
            &r,
            "0",
            "input=5000,cache_write=0,cache_read=0,output=500,reasoning=0",
        ],
    );
    shell(
        site,
        "ns_usage_record \"$@\"",
        &[
            "claude",
            "opus",
            "transcript-incremental",
            &t,
            "10",
            "input=40,output=6",
        ],
    );
    shell(
        site,
        "ns_usage_mark \"$1\" '1. First item.' tick \"$2\"",
        &[&tick],
    );
}

#[test]
fn windows_and_late_ticks_match_the_shell() {
    for model in ["gpt-5.5", ""] {
        let shell_site = Fixture::new(&format!("window-shell-{}", model.len()));
        let native_site = Fixture::new(&format!("window-native-{}", model.len()));
        for site in [&shell_site, &native_site] {
            readings(site, model);
        }
        std::env::set_var("NIGHTSHIFT_SHIFT", "night");
        let native =
            Site::open(&native_site.project, Some("night".to_owned())).expect("the site opens");
        let since = at("2026-11-30T10:05:00");
        for label in ["2. Second item.", "3. Third item."] {
            let (expected, _) = shell(
                &shell_site,
                "ns_usage_late_tick \"$1\" \"$2\" \"$3\"",
                &[label, &since.to_string()],
            );
            assert_eq!(
                !expected.is_empty(),
                label.starts_with('2'),
                "the shell's tick for {label}: {expected:?}"
            );
            let ours = usage::late_tick(&native, label, since).unwrap_or_default();
            assert_eq!(
                ours.replace(&native_site.project.display().to_string(), "<p>"),
                expected.replace(&shell_site.project.display().to_string(), "<p>"),
                "{label} with model {model:?}"
            );
        }
        let (start, end) = (at("2026-11-30T10:05:00"), at("2026-11-30T11:30:00"));
        let (expected, _) = shell(
            &shell_site,
            "_ns_usage_window \"$1\" \"$2\" \"$3\"",
            &[&start.to_string(), &end.to_string()],
        );
        assert_eq!(
            usage::window(&native, start, end).unwrap_or_default(),
            expected,
            "the window with model {model:?}"
        );
        shell(
            &shell_site,
            "_ns_usage_apply_limits \"$1\" \"$2\" \"$3\"",
            &[&start.to_string(), &end.to_string()],
        );
        usage::apply_limits(&native, start, end).expect("the limits apply");
        let pauses = std::fs::read_to_string(
            shell_site
                .project
                .join(".nightshift/shifts/night/runtime/usage/pauses.tsv"),
        )
        .unwrap_or_default();
        assert!(
            pauses.contains("usage limit"),
            "the shell's pauses: {pauses:?}"
        );
        for name in ["pauses.tsv", "resumes.tsv", "pause-open"] {
            let read = |s: &Fixture| {
                std::fs::read_to_string(
                    s.project
                        .join(".nightshift/shifts/night/runtime/usage")
                        .join(name),
                )
                .ok()
            };
            assert_eq!(
                read(&native_site),
                read(&shell_site),
                "{name} with model {model:?}"
            );
        }
    }
}

#[test]
fn host_helpers_match_the_shell() {
    let site = Fixture::new("host-helpers");
    site.file("state-version", "5\n");
    let base = "codex/gpt:input=5;claude/opus:input=1";
    for (key, add) in [
        ("claude/opus", "input=2,output=1"),
        ("cursor/-", "input=4"),
        ("", "input=1"),
        ("codex/gpt", ""),
    ] {
        let (expected, _) = shell(
            &site,
            "_ns_usage_hosts_add \"$2\" \"$3\" \"$4\"",
            &[base, key, add],
        );
        assert_eq!(hosts_add(base, key, add), expected, "{key} {add}");
    }
    let extra = "cursor/grok:input=3;claude/opus:output=9";
    assert_eq!(
        merge_hosts(base, extra),
        shell(&site, "_ns_usage_merge_hosts \"$2\" \"$3\"", &[base, extra]).0
    );
    let marks = "100\tarm\t\t\t\n200\t1. One\t\ttick\t\n";
    site.file("marks.tsv", marks);
    let file = site
        .project
        .join(".nightshift/marks.tsv")
        .to_string_lossy()
        .into_owned();
    for (start, end) in [(50, 150), (100, 200), (199, 300), (200, 300)] {
        let (_, ok) = shell(
            &site,
            "_ns_usage_span_marked \"$2\" \"$3\" \"$4\"",
            &[&file, &start.to_string(), &end.to_string()],
        );
        assert_eq!(span_marked(marks, start, end), ok, "{start}..{end}");
    }
}
