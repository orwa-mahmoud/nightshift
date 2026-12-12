//! The parking lot and snag log read entry by entry exactly as inbox-entries.awk reads them.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::inbox::read;

const DISPOSITIONS: &str = "fixed|rejected-because|accepted-tradeoff|answered|ignored";
const MARKER: &str = "waiting for owner";

fn awk(op: &str, file: &Path, filed: &Path) -> String {
    let program = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/inbox-entries.awk");
    let _ = std::fs::remove_file(filed);
    let out = Command::new("awk")
        .args([
            "-v",
            &format!("op={op}"),
            "-v",
            &format!("dispositions={DISPOSITIONS}"),
            "-v",
        ])
        .arg(format!("marker={MARKER}"))
        .arg("-v")
        .arg(format!("filed={}", filed.display()))
        .arg("-f")
        .arg(program)
        .arg(file)
        .output()
        .expect("awk runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn corpus() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut files = Vec::new();
    for root in [
        home.join("Developer/oss/nightshift/.nightshift"),
        home.join("Developer/sample/.nightshift"),
        home.join("Developer/oss/adapttable/.nightshift"),
    ] {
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
                } else if path
                    .file_name()
                    .is_some_and(|n| n == "parking-lot.md" || n == "snag-log.md")
                {
                    files.push(path);
                }
            }
        }
    }
    let dir = std::env::temp_dir().join(format!("ns-inbox-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the folder is created");
    let edge = dir.join("edge.md");
    std::fs::write(
        &edge,
        "# Parking lot\n\nintro text\n---\n- A · default x · waiting for owner\n  wrapped\n\n  indented after blank\nDefault: keep\n- B · fixed\r\n- **Default:** none\nstray paragraph\nsecond line\n\n(empty)\n- Filed: x\n- C · answered by ana: yes\n",
    )
    .expect("the edge case is written");
    files.push(edge);
    files.sort();
    files
}

#[test]
fn the_inbox_reads_as_the_shell_reads_it() {
    let filed = std::env::temp_dir().join(format!("ns-inbox-filed-{}", std::process::id()));
    for file in corpus() {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let inbox = read(&text);
        let lines = |rows: Vec<(usize, String)>| {
            rows.iter().fold(String::new(), |out, (n, t)| {
                out + &n.to_string() + "\t" + t + "\n"
            })
        };
        let firsts = |rows: Vec<(usize, String)>| {
            rows.iter()
                .fold(String::new(), |out, (_, t)| out + t + "\n")
        };
        let plain = |rows: Vec<String>| rows.iter().fold(String::new(), |out, t| out + t + "\n");
        assert_eq!(
            firsts(inbox.open(DISPOSITIONS)),
            awk("open", &file, &filed),
            "open of {}",
            file.display()
        );
        assert_eq!(
            lines(inbox.open(DISPOSITIONS)),
            awk("openlines", &file, &filed),
            "openlines of {}",
            file.display()
        );
        assert_eq!(
            plain(inbox.keys()),
            awk("keys", &file, &filed),
            "keys of {}",
            file.display()
        );
        assert_eq!(
            plain(inbox.waiting(DISPOSITIONS, MARKER)),
            awk("waiting", &file, &filed),
            "waiting of {}",
            file.display()
        );
        assert_eq!(
            lines(inbox.strays()),
            awk("strays", &file, &filed),
            "strays of {}",
            file.display()
        );
        for (op, lift) in [("file", false), ("lift", true)] {
            let (stays, gone) = inbox.split(DISPOSITIONS, lift);
            assert_eq!(stays, awk(op, &file, &filed), "{op} of {}", file.display());
            assert_eq!(
                gone,
                std::fs::read_to_string(&filed).unwrap_or_default(),
                "{op} filed of {}",
                file.display()
            );
        }
    }
}
