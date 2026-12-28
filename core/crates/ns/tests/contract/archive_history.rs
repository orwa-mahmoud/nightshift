//! Filing a shift writes its history-index entry from the records. Filing again, or finding the
//! entry already there, never adds a second one and never rewrites the words already written.

use std::fs;
use std::process::Command;

use nightshift_domain::history_entry;
use nightshift_domain::history_index;

use crate::support::{execute, plugin_root, without_worker_marks, Fixture};

const LIST: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n";
const OPEN: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n\
- [ ] **2. Two.** <!-- id: bb22 -->\n";
const KEPT: &str = "# Archived shifts\n\n## night — Kept as written (unavailable)\n\n\
outcome: kept as written\nevidence: night/\n";

fn ns(f: &Fixture, args: &[&str]) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg(args[0])
        .arg("--project")
        .arg(&f.project)
        .args(&args[1..])
        .current_dir(&f.project)
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    without_worker_marks(&mut command);
    let (out, err, code) = execute(command, None);
    (format!("{out}{err}"), code)
}

fn finished(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("rules.json", "{}\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        "# 1. One\n\nDone.\n",
    );
    f.file(
        "shifts/night/runtime/.ended",
        "shiftId=abcdef0123456789\nshiftName=night\nhost=claude\n",
    );
    f.file(
        "shifts/night/runtime/shift-policy.json",
        r#"{"schemaVersion":1,"shiftId":"abcdef0123456789","createdAt":"2026-12-12T08:00:00Z","source":"start-defaults","verificationLevel":"none","toolingPolicy":"auto-add"}"#,
    );
    f.file(
        "shifts/night/runtime/shift-log.md",
        "# Shift Log\n2026-12-12 01:00 · shift started\n",
    );
    f
}

fn index(f: &Fixture) -> String {
    crate::support::read_record(f.project.join(".nightshift/archive/history-index.md"))
        .unwrap_or_default()
}

fn entries(text: &str) -> usize {
    history_index::parse(text).0.len()
}

fn filed_folder(f: &Fixture) -> String {
    let archive = f.project.join(".nightshift/archive");
    let mut names: Vec<String> = fs::read_dir(&archive)
        .expect("the archive")
        .filter_map(Result::ok)
        .filter(|e| crate::support::has_record(e.path().join("punch-list.md")))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.into_iter().next().expect("a filed folder")
}

#[test]
fn filing_writes_one_history_entry_from_the_records() {
    let f = finished("history-filed-once");
    let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let folder = filed_folder(&f);
    let text = index(&f);
    assert_eq!(entries(&text), 1, "{text}");
    assert!(history_entry::covers(&text, &folder), "{text}");
    assert!(text.contains("1 of 1 ticked"), "{text}");
    assert!(text.contains("<!-- nightshift:history -->"), "{text}");
    assert!(
        !f.project.join(".nightshift/shifts/night").exists(),
        "the live folder is filed"
    );
}

#[test]
fn filing_again_never_adds_a_second_entry() {
    let f = finished("history-filed-again");
    let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let first = index(&f);
    let _ = ns(&f, &["archive-receipts", "--shift", "night"]);
    let (again, code) = ns(&f, &["archive-receipts", "--index-missing"]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(index(&f), first);
    assert_eq!(entries(&first), 1, "{first}");
}

#[test]
fn an_entry_already_there_keeps_its_text() {
    let f = finished("history-kept");
    f.file("archive/history-index.md", KEPT);
    let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let text = index(&f);
    assert!(text.contains("outcome: kept as written"), "{text}");
    assert_eq!(entries(&text), 1, "{text}");
}

#[test]
fn a_paused_shift_is_not_filed_and_gets_no_entry() {
    let f = Fixture::new("history-paused");
    f.file("state-version", "5\n");
    f.file("rules.json", "{}\n");
    f.file("shifts/night/punch-list.md", OPEN);
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        "# 1. One\n\nDone.\n",
    );
    let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        f.project.join(".nightshift/shifts/night").is_dir(),
        "the paused shift stays live"
    );
    assert!(
        !f.project
            .join(".nightshift/archive/history-index.md")
            .exists(),
        "a paused shift gets no history entry"
    );
}

#[test]
fn index_missing_writes_an_entry_for_a_filed_folder_that_has_none() {
    let f = Fixture::new("history-index-missing");
    f.file("state-version", "5\n");
    f.file("rules.json", "{}\n");
    f.file("archive/night/punch-list.md", LIST);
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    f.file(
        "archive/night/runtime/.ended",
        "shiftId=abcdef0123456789\nshiftName=night\nhost=claude\n",
    );
    let (out, code) = ns(&f, &["archive-receipts", "--index-missing"]);
    assert_eq!(code, 0, "{out}");
    let text = index(&f);
    assert_eq!(entries(&text), 1, "{text}");
    assert!(history_entry::covers(&text, "night"), "{text}");
    let (again, code) = ns(&f, &["archive-receipts", "--index-missing"]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(index(&f), text);
}

#[test]
fn filing_creates_the_index_when_it_was_absent() {
    let f = finished("history-index-absent");
    assert!(!f
        .project
        .join(".nightshift/archive/history-index.md")
        .exists());
    let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let text = index(&f);
    assert!(text.starts_with("# Archived shifts"), "{text}");
    assert_eq!(entries(&text), 1, "{text}");
}
