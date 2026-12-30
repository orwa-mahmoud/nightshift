//! The host readers give the same readings as the shell on real transcripts: Claude Code sessions
//! read from the start, from midway and with a carried identity; Codex rollouts; Cursor payloads;
//! and the subagent transcripts beside a session.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_application::host::usage;

fn shell(call: &str, args: &[&str]) -> (String, bool) {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .arg("bash")
            .args(args);
        crate::recorded::shell(&mut command)
    };
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.success(),
    )
}

fn files(root: &Path, keep: impl Fn(&Path) -> bool, limit: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                stack.push(path);
            } else if keep(&path) && out.len() < limit {
                out.push(path);
            }
        }
    }
    out
}

#[test]
fn claude_readings_match_the_shell() {
    let transcripts = files(
        &crate::support::sample_transcripts(),
        |p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("claude"))
                && p.extension().is_some_and(|e| e == "jsonl")
        },
        40,
    );
    for t in &transcripts {
        let path = t.to_string_lossy();
        let size = std::fs::metadata(t).map_or(0, |m| m.len());
        for offset in [
            "0".to_owned(),
            (size / 2).to_string(),
            size.to_string(),
            (size + 5).to_string(),
        ] {
            let (expected, ok) = shell("ns_usage_read_claude \"$@\"", &[&path, &offset, ""]);
            let ours = usage::read_claude(t, &offset, "");
            assert_eq!(ours.is_some(), ok, "{path} at {offset}");
            assert_eq!(
                ours.clone().unwrap_or_default(),
                expected,
                "{path} at {offset}"
            );
            let carry = expected.rsplit('\t').next().unwrap_or("").to_owned();
            let (expected, _) = shell("ns_usage_read_claude \"$@\"", &[&path, "0", &carry]);
            assert_eq!(
                usage::read_claude(t, "0", &carry).unwrap_or_default(),
                expected,
                "{path} carrying {carry}"
            );
        }
        let (expected, _) = shell("ns_usage_subagents \"$1\"", &[&path]);
        let ours = usage::subagents(t).iter().fold(String::new(), |out, p| {
            out + &p.to_string_lossy()
                + "
"
        });
        assert_eq!(ours, expected, "the subagents of {path}");
    }
}

#[test]
fn a_reply_still_being_written_is_counted_once_it_is_whole() {
    let f = crate::support::Fixture::new("usage-half-line");
    let transcript = f.project.join("one.jsonl");
    let reply = |id: &str, tokens: u32| {
        format!("{{\"requestId\":\"{id}\",\"message\":{{\"model\":\"opus\",\"usage\":{{\"input_tokens\":{tokens},\"output_tokens\":1}}}}}}\n")
    };
    let (first, second) = (reply("a", 5), reply("b", 7));
    let read = |text: &str, offset: &str, carry: &str| {
        std::fs::write(&transcript, text).expect("the transcript is written");
        let reading = usage::read_claude(&transcript, offset, carry).expect("a reading");
        let cells: Vec<String> = reading.split('\t').map(str::to_owned).collect();
        (cells[0].clone(), cells[1].clone(), cells[4].clone())
    };

    let (spent, offset, carry) = read(&format!("{first}{}", &second[..20]), "0", "");
    assert!(spent.starts_with("input=5,"), "{spent}");
    let (spent, ..) = read(&format!("{first}{second}"), &offset, &carry);
    assert!(spent.starts_with("input=7,"), "{spent}");
}

#[test]
fn codex_readings_match_the_shell() {
    for rollout in files(
        &crate::support::sample_transcripts(),
        |p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("codex"))
                && p.to_string_lossy().ends_with(".jsonl")
        },
        20,
    ) {
        let path = rollout.to_string_lossy();
        let (expected, ok) = shell("ns_usage_read_codex \"$1\"", &[&path]);
        let ours = usage::read_codex(&rollout);
        assert_eq!(ours.is_some(), ok, "{path}");
        assert_eq!(ours.unwrap_or_default(), expected, "{path}");
    }
}

#[test]
fn cursor_readings_match_the_shell() {
    for payload in [
        r#"{"input_tokens":120,"output_tokens":30,"cache_read_tokens":400,"cache_write_tokens":9,"model":"grok-4.7","generation_id":"g-1"}"#,
        r#"{"output_tokens":5,"model":"auto"}"#,
        r#"{"input_tokens":7}"#,
        r#"{"status":"completed"}"#,
        "",
    ] {
        let (expected, ok) = shell("ns_usage_read_cursor \"$1\"", &[payload]);
        let ours = usage::read_cursor(payload);
        assert_eq!(ours.is_some(), ok, "{payload}");
        assert_eq!(ours.unwrap_or_default(), expected, "{payload}");
    }
}
