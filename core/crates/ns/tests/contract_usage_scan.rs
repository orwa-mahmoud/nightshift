//! The transcript scan answers as the shell does on real transcripts: the latest stamp, the line a
//! moment cuts at, what was spent between two moments, and the usage-limit pauses, including the
//! transcripts on the developer's laptop that hit a limit.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::usage_scan;
use nightshift_infra::usage;

fn shell(call: &str, args: &[&str]) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(". '{}'; {call}", lib.display()))
        .arg("bash")
        .args(args)
        .output()
        .expect("bash runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn transcripts() -> Vec<(PathBuf, &'static str)> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut out = Vec::new();
    for (root, needle, kind, limit) in [
        (
            home.join(".claude/projects"),
            "Usage limit reached",
            "transcript-incremental",
            4,
        ),
        (
            home.join(".claude/projects"),
            "\"timestamp\"",
            "transcript",
            8,
        ),
        (
            home.join(".codex/sessions"),
            "usage_limit_exceeded",
            "rollout",
            4,
        ),
        (home.join(".codex/sessions"), "token_count", "rollout", 4),
    ] {
        let found = Command::new("grep")
            .args(["-rl", "--include=*.jsonl", needle])
            .arg(&root)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        // A few megabytes is enough of a transcript; the shell rescans the file for every case.
        let mut paths: Vec<&str> = found
            .lines()
            .filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() < 2_000_000))
            .collect();
        paths.sort_unstable();
        out.extend(
            paths
                .into_iter()
                .take(limit)
                .map(|p| (PathBuf::from(p), kind)),
        );
    }
    out
}

#[test]
fn transcript_scans_match_the_shell() {
    for (path, kind) in transcripts() {
        let name = path.to_string_lossy().into_owned();
        let text = String::from_utf8_lossy(&std::fs::read(&path).expect("the transcript reads"))
            .into_owned();
        let last = shell("_ns_usage_last_epoch \"$1\"", &[&name]);
        assert_eq!(
            usage::last_epoch(&path)
                .map(|e| e.to_string())
                .unwrap_or_default(),
            last,
            "the last stamp of {name}"
        );
        let end: i64 = last.parse().unwrap_or(0);
        let first = text.lines().find_map(usage_scan::line_epoch).unwrap_or(0);
        let middle = first + (end - first) / 2;
        for bound in [0, first, middle, end, end + 60] {
            let b = bound.to_string();
            assert_eq!(
                usage_scan::cut(&text, bound).to_string(),
                shell("_ns_usage_cut_line \"$1\" \"$2\"", &[&name, &b]),
                "{name} cut at {bound}"
            );
        }
        for (start, stop) in [(0, end), (first, middle), (middle, end), (middle, middle)] {
            let (s, e) = (start.to_string(), stop.to_string());
            let expected = shell("ns_usage_transcript_spent \"$@\"", &[&name, kind, &s, &e]);
            assert_eq!(
                usage::transcript_spent(&path, kind, start, stop).unwrap_or_default(),
                expected,
                "{name} spent {start}..{stop}"
            );
        }
        assert_eq!(
            usage::limit_intervals(&path, kind),
            shell("_ns_usage_limit_intervals \"$1\" \"$2\"", &[&name, kind]),
            "the pauses in {name}"
        );
    }
}
