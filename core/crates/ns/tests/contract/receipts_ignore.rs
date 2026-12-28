//! What Git keeps of a filed shift is the same in the local receipts repository and in a project
//! that shares its records: the written records, and none of the raw data. Raw data an earlier
//! version let in is named by Doctor with what to do.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use nightshift_application::project::site::Site;
use nightshift_application::receipt::receipts_ignore::complete;

use crate::support::{execute, plugin_root, Fixture};

const RAW: [&str; 4] = [
    "archive/night/runtime/worker-output.log",
    "archive/night/runtime/events/session-a.jsonl",
    "archive/night/agents/builder-aa11/runtime/worker-output.log",
    "archive/night/receipts/01-done-aa11/screen.png",
];
const WRITTEN: [&str; 4] = [
    "archive/night/contract.md",
    "archive/night/items/01-done-aa11.md",
    "archive/night/receipts/01-done-aa11.md",
    "archive/night/inbox/snag-log.md",
];

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn filed(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    for path in RAW.iter().chain(&WRITTEN) {
        f.file(path, "text\n");
    }
    f
}

fn tracked(repository: &Path, state: &Path) -> BTreeSet<String> {
    git(repository, &["add", "-A"]);
    git(state, &["ls-files", "archive"])
        .lines()
        .map(str::to_owned)
        .collect()
}

fn doctor(f: &Fixture) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["doctor", "--project"])
        .arg(&f.project)
        .env("HOME", f.project.join(".home"))
        .env_remove("NIGHTSHIFT_SHIFT");
    let (said, why, code) = execute(command, None);
    assert_eq!(code, 0, "{why}");
    said
}

#[test]
fn both_repositories_keep_the_written_records_and_none_of_the_raw_data() {
    let expected: BTreeSet<String> = WRITTEN.map(str::to_owned).into();

    let shared = filed("ri-shared");
    let shipped = plugin_root().join("skills/nightshift/references/templates/gitignore.txt");
    shared.file(
        ".gitignore",
        &crate::support::read_record(shipped).expect("the shipped rules"),
    );
    git(&shared.project, &["init", "-q", "-b", "main"]);
    let state = shared.project.join(".nightshift");
    assert_eq!(tracked(&shared.project, &state), expected);

    let local = filed("ri-receipts");
    let state = local.project.join(".nightshift");
    git(&state, &["init", "-q", "-b", "main"]);
    local.file(".gitignore", "STOP\n/runtime/\n/shifts/*/runtime/\n");
    let site = Site::open(&local.project, None).expect("the site opens");
    assert!(complete(&site).expect("the file is completed"));
    assert!(!complete(&site).expect("it needs nothing more"));
    assert_eq!(tracked(&state, &state), expected);
}

#[test]
fn doctor_names_raw_data_committed_before_and_its_command_untracks_it() {
    let f = filed("ri-doctor");
    let state = f.project.join(".nightshift");
    git(&f.project, &["init", "-q", "-b", "main"]);
    git(&f.project, &["add", "-A"]);
    git(&f.project, &["commit", "-qm", "history"]);
    let said = doctor(&f);
    let line = said
        .lines()
        .find(|l| l.contains("raw data"))
        .unwrap_or_else(|| panic!("{said}"));
    assert!(line.contains("Git tracks 4 files"), "{line}");
    let patterns: Vec<&str> = line
        .split('\'')
        .filter(|part| part.starts_with(":(glob)"))
        .collect();
    let mut untrack = vec!["rm", "-r", "--cached", "--quiet", "--ignore-unmatch", "--"];
    untrack.extend(&patterns);
    git(&state, &untrack);
    assert!(!doctor(&f).contains("raw data"));
    for path in RAW {
        assert!(state.join(path).is_file(), "{path} stays on disk");
    }
}
