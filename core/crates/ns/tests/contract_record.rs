//! Record headers read and change exactly as the shell runtime reads and changes them, on every
//! real decision file and on edge cases.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::record::{body, get, set};

fn shell(call: &str, file: &Path, args: &[&str]) -> Vec<u8> {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let mut quoted = String::new();
    for arg in args {
        quoted.push_str(" '");
        quoted.push_str(&arg.replace('\'', "'\\''"));
        quoted.push('\'');
    }
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(
            ". '{}'; {call} '{}'{quoted}",
            lib.display(),
            file.display()
        ))
        .output()
        .expect("bash runs");
    out.stdout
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
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../app/fixtures"),
    ] {
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    if !path.ends_with("worktrees")
                        && !path.ends_with(".git")
                        && !path.ends_with("node_modules")
                    {
                        stack.push(path);
                    }
                } else if path.parent().is_some_and(|p| p.ends_with("decisions")) {
                    files.push(path);
                }
            }
        }
    }
    let dir = std::env::temp_dir().join(format!("ns-record-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the folder is created");
    for (i, text) in [
        "---\r\nkind: decision\r\nstatus: open\r\nby:\r\n---\r\n# Title\r\n",
        "---\nstatus: open\n---\n# no trailing newline",
        "no header\n",
        "---\nkey:value\nkey: real\n---\n",
        "",
    ]
    .iter()
    .enumerate()
    {
        let file = dir.join(format!("edge-{i}.md"));
        std::fs::write(&file, text).expect("the edge case is written");
        files.push(file);
    }
    files.sort();
    files
}

#[test]
fn headers_read_and_change_as_the_shell_does() {
    let scratch = std::env::temp_dir().join(format!("ns-record-set-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("the folder is created");
    for file in corpus() {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for key in ["status", "kind", "by", "answered", "key", "id"] {
            assert_eq!(
                get(&text, key).as_bytes(),
                shell("ns_record_header_get", &file, &[key]),
                "{key} of {}",
                file.display()
            );
        }
        assert_eq!(
            body(&text).as_bytes(),
            shell("ns_record_header_body", &file, &[]),
            "body of {}",
            file.display()
        );
        for (key, value) in [
            ("status", "approved"),
            ("answered", "2026-12-12 10:00 (UTC+04:00)"),
            ("by", ""),
        ] {
            let copy = scratch.join("copy.md");
            std::fs::write(&copy, &text).expect("the copy is written");
            shell("ns_record_header_set", &copy, &[key, value]);
            let expected = std::fs::read_to_string(&copy).unwrap_or_default();
            let actual = set(&text, key, value).unwrap_or_else(|| text.clone());
            assert_eq!(actual, expected, "set {key} in {}", file.display());
        }
    }
}
