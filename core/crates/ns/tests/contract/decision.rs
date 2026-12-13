//! A parking-lot bullet reads into the same title, status, answerer, prose and markers as the
//! shell's decision parser, for every real parking-lot entry and for crafted ones.

use std::path::Path;
use std::process::Command;

use nightshift_domain::decision::parse;
use nightshift_domain::inbox::{read, Piece};

fn shell(bullet: &str) -> String {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; _ns_decision_parse \"$1\"", lib.display()))
            .arg("bash")
            .arg(bullet);
        crate::recorded::shell(&mut command)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn native(bullet: &str) -> String {
    let b = parse(bullet);
    let mut out = format!(
        "T\t{}\nS\t{}\nB\t{}\nR\t{}\n",
        b.title, b.status, b.by, b.rest
    );
    for marker in b.markers {
        out.push_str("M\t");
        out.push_str(&marker);
        out.push('\n');
    }
    out
}

#[test]
fn bullets_parse_as_the_shell_parses_them() {
    let mut bullets: Vec<String> = vec![
        "- Which DB? · default Postgres · why".into(),
        "- Ship it? · Default: yes · answered by Ana: go ahead".into(),
        "- Plain title".into(),
        "- T · x · rejected-because too slow · fixed".into(),
        "- Wrapped\n  over two lines · answered\n  - Default: keep\n- **Rollback:** revert".into(),
        "- [notice] revived the shift · ignored".into(),
        "-  spaced   title  ·  rest  ".into(),
        "- T · ANSWERED BY Bo".into(),
    ];
    for root in crate::support::sample_states() {
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    if !path.ends_with("worktrees") && !path.ends_with(".git") {
                        stack.push(path);
                    }
                } else if path.file_name().is_some_and(|n| n == "parking-lot.md") {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    for piece in read(&text).pieces {
                        if let Piece::Entry { text, .. } = piece {
                            bullets.push(text);
                        }
                    }
                }
            }
        }
    }
    for bullet in &bullets {
        assert_eq!(native(bullet), shell(bullet), "the bullet {bullet:?}");
    }
}

#[test]
fn decision_files_render_as_the_shell_renders_them() {
    use nightshift_domain::decision::bullet;
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let mut files = Vec::new();
    for root in crate::support::sample_states() {
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    if !path.ends_with("worktrees") && !path.ends_with(".git") {
                        stack.push(path);
                    }
                } else if path.parent().is_some_and(|p| p.ends_with("decisions")) {
                    files.push(path);
                }
            }
        }
    }
    assert!(!files.is_empty(), "decision files to compare");
    // The recorded answers are numbered in path order, which no file system's own order is.
    files.sort();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let out = {
            let mut command = Command::new("bash");
            command
                .arg("-c")
                .arg(format!(". '{}'; _ns_parking_bullet \"$1\"", lib.display()))
                .arg("bash")
                .arg(&file)
                .env(
                    "NS_REVIEW_DISPOSITIONS",
                    "fixed|ignored|answered|rejected-because|accepted-tradeoff",
                );
            crate::recorded::shell(&mut command)
        };
        assert_eq!(
            bullet(&text),
            String::from_utf8_lossy(&out.stdout),
            "the bullet of {}",
            file.display()
        );
    }
}
