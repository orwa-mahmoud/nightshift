//! `ns retain-history` expires history only as the owner's rules say and only what the owner
//! approved: a preview writes nothing; limits hold at their boundary, zero keeps everything and
//! the strictest limit decides; malformed folders and settings are named; pins, exclusions, open
//! work, interrupted archives, kept links, signed actions and disputes keep what they need; an
//! apply rechecks each approved candidate under the lock and records every removal and skip; an
//! export verifies before it counts and restores into a fresh clone; Git is never changed.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::support::{execute, symlink, tree, Fixture};

const DAY: u64 = 86_400;
const DONE: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n";
const RECEIPT: &str = "# 1. Done\n\n[output](../runtime/evidence/aa11/out.txt)\n";
const OPEN: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. Open.** <!-- id: bb22 -->\n";

fn ns(f: &Fixture, rest: &[&str], env: &[(&str, &str)]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg("retain-history")
        .arg("--project")
        .arg(&f.project)
        .args(rest)
        .env("HOME", f.project.join(".home"))
        .env_remove("NIGHTSHIFT_RETENTION_ARCHIVE_DAYS")
        .env_remove("NIGHTSHIFT_RETENTION_RUNTIME_LOG_DAYS")
        .envs(env.iter().copied());
    execute(command, None)
}

fn preview(f: &Fixture) -> Value {
    let (out, err, code) = ns(f, &["--json"], &[]);
    assert_eq!(code, 0, "{err}");
    serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"))
}

fn at(f: &Fixture, rel: &str) -> PathBuf {
    f.project.join(".nightshift").join(rel)
}

fn rules(f: &Fixture, retention: &str) {
    f.file(
        "rules.json",
        &format!("{{\n  \"retention\": {retention}\n}}\n"),
    );
}

/// A filed shift `name` with one receipt and its evidence; `open` leaves its item unticked.
fn shift(f: &Fixture, name: &str, open: bool) {
    f.file("state-version", "5\n");
    let run = format!("archive/{name}");
    f.file(
        &format!("{run}/punch-list.md"),
        if open { OPEN } else { DONE },
    );
    f.file(&format!("{run}/receipts/01-done-aa11.md"), RECEIPT);
    f.file(&format!("{run}/runtime/evidence/aa11/out.txt"), "ok\n");
}

/// A shift folder no date names, claimed by a shift, whose run ended `ago` seconds before now.
fn ended(f: &Fixture, name: &str, ago: u64) {
    shift(f, name, false);
    f.file(&format!("archive/{name}/.shift-id"), "abc\n");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    f.file(
        &format!("archive/{name}/runtime/.ended"),
        &format!("shiftId=abc\nendedAt={}\n", now - ago),
    );
}

fn paths(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|c| c["path"].as_str().unwrap().to_owned())
        .collect()
}

fn named(f: &Fixture, list: &Value) -> Vec<String> {
    let ns = at(f, "");
    paths(list)
        .into_iter()
        .map(|p| {
            let (path, ns) = (
                crate::support::spelled(&p),
                crate::support::spelled(&ns.display().to_string()),
            );
            path.strip_prefix(&format!("{}/", ns.trim_end_matches('/')))
                .unwrap_or_else(|| panic!("{path} is not under {ns}"))
                .to_owned()
        })
        .collect()
}

fn find<'a>(f: &Fixture, list: &'a Value, rel: &str) -> &'a Value {
    let want = at(f, rel).display().to_string();
    list.as_array()
        .unwrap()
        .iter()
        .find(|c| {
            c["path"]
                .as_str()
                .is_some_and(|path| crate::support::spelled(path) == crate::support::spelled(&want))
        })
        .unwrap_or_else(|| panic!("{rel} is not listed: {list}"))
}

fn approve(f: &Fixture, p: &Value, rel: &str) -> String {
    let c = find(f, &p["candidates"], rel);
    format!("{}:{rel}", c["fingerprint"].as_str().unwrap())
}

fn log(f: &Fixture) -> String {
    crate::support::read_record(at(f, "archive/retention-log.md")).unwrap_or_default()
}

#[test]
fn a_preview_writes_nothing_and_shows_each_candidate_with_its_facts() {
    let f = Fixture::new("rh-preview");
    shift(&f, "2024-01-01", false);
    f.file(
        "archive/history-index.md",
        "# Archived shifts\n\n- [2024-01-01](2024-01-01/runs/night/README.md)\n",
    );
    f.file("runtime/scheduled.log", "line\n");
    rules(&f, r#"{ "runtimeLogDays": 0, "archiveDays": 30 }"#);
    let before = tree(&at(&f, ""), &f.project);
    let p = preview(&f);
    assert_eq!(
        tree(&at(&f, ""), &f.project),
        before,
        "a preview writes nothing"
    );
    assert_eq!(named(&f, &p["candidates"]), ["archive/2024-01-01"]);
    let c = &p["candidates"][0];
    assert_eq!(c["category"], "filedShifts");
    assert_eq!(c["rule"], "archiveDays=30");
    assert_eq!(c["ageFrom"], "name", "a dated folder is as old as its date");
    let held: Vec<_> = before
        .iter()
        .filter(|(rel, _)| rel.starts_with("archive/2024-01-01/"))
        .collect();
    let bytes: usize = held.iter().map(|(_, text)| text.len()).sum();
    assert!(
        c["bytes"].as_u64().unwrap() >= bytes as u64,
        "the room it takes on the disk is no less than what it holds: {c}"
    );
    assert_eq!(c["files"], held.len());
    assert_eq!(c["tracked"], false);
    assert_eq!(c["exported"], false);
    assert!(c["collaborators"]
        .as_str()
        .unwrap()
        .contains("no other clone has it"));
    assert_eq!(
        named(
            &f,
            &serde_json::json!(c["dependencies"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| serde_json::json!({ "path": d }))
                .collect::<Vec<_>>())
        ),
        ["archive/history-index.md"],
        "an index that links to it is a dependency, never a reason to keep it"
    );
    let storage: Vec<(String, u64)> = p["storage"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["category"].as_str().unwrap().to_owned(),
                s["items"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        storage,
        [
            ("filedShifts".into(), 1),
            ("runtimeLogs".into(), 1),
            ("evidence".into(), 1),
            ("receipts".into(), 1),
            ("historyDetail".into(), 0)
        ]
    );
    let (text, _, code) = ns(&f, &[], &[]);
    assert_eq!(code, 0);
    assert!(
        text.contains(&format!(
            "--approve {}:archive/2024-01-01",
            c["fingerprint"].as_str().unwrap()
        )),
        "{text}"
    );
}

#[test]
fn the_command_a_preview_offers_keeps_a_name_with_blanks_whole() {
    let f = Fixture::new("rh-blanks");
    ended(&f, "night one", 40 * DAY);
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let (out, err, code) = ns(&f, &[], &[]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains(":archive/night\\ one"), "{out}");
}

#[test]
fn limits_hold_at_their_boundary_and_age_comes_from_the_recorded_end() {
    let f = Fixture::new("rh-boundary");
    ended(&f, "under", 30 * DAY - 3600);
    ended(&f, "at-limit", 30 * DAY + 60);
    ended(&f, "over", 31 * DAY + 60);
    rules(&f, r#"{ "archiveDays": 30 }"#);
    // A later write inside a filed shift does not make it young again.
    for name in ["under", "at-limit", "over"] {
        f.file(&format!("archive/{name}/README.md"), "regenerated\n");
    }
    let p = preview(&f);
    assert_eq!(
        named(&f, &p["candidates"]),
        ["archive/at-limit", "archive/over"]
    );
    assert_eq!(
        find(&f, &p["candidates"], "archive/at-limit")["ageDays"],
        30
    );
    assert_eq!(
        find(&f, &p["candidates"], "archive/over")["ageFrom"],
        "ended"
    );
}

#[test]
fn zero_keeps_everything_and_the_strictest_limit_decides() {
    let f = Fixture::new("rh-strictest");
    for name in ["2024-01-01", "2024-02-01", "2024-03-01"] {
        shift(&f, name, false);
    }
    rules(
        &f,
        r#"{ "archiveDays": 0, "policies": [{ "category": "filedShifts", "maxAgeDays": 0, "maxCount": 0 }] }"#,
    );
    let p = preview(&f);
    assert!(p["candidates"].as_array().unwrap().is_empty(), "{p}");
    let (text, _, _) = ns(&f, &[], &[]);
    assert!(text.contains("Every limit is 0"), "{text}");

    rules(
        &f,
        r#"{ "archiveDays": 100000, "policies": [{ "category": "filedShifts", "maxCount": 1 }, { "category": "receipts", "maxAgeDays": 0 }] }"#,
    );
    let p = preview(&f);
    assert_eq!(
        named(&f, &p["candidates"]),
        ["archive/2024-01-01", "archive/2024-02-01"],
        "the count limit is stricter than the age limit"
    );
    assert_eq!(
        find(&f, &p["candidates"], "archive/2024-01-01")["rule"],
        "policies[0].maxCount=1"
    );

    rules(
        &f,
        r#"{ "archiveDays": 30, "policies": [{ "category": "filedShifts", "maxAgeDays": 36500 }] }"#,
    );
    assert_eq!(
        named(&f, &preview(&f)["candidates"]).len(),
        3,
        "a looser policy never overrides a stricter day setting"
    );
    rules(
        &f,
        r#"{ "archiveDays": 30, "policies": [{ "category": "filedShifts", "scope": "archive/2024-03-*", "maxCount": 0 }], "exclude": ["archive/2024-02-01"] }"#,
    );
    let p = preview(&f);
    assert_eq!(
        named(&f, &p["candidates"]),
        ["archive/2024-01-01", "archive/2024-03-01"]
    );
    assert_eq!(
        named(&f, &p["excluded"]),
        ["archive/2024-02-01"],
        "an exclusion comes before every policy"
    );
}

#[test]
fn malformed_folders_and_settings_are_named_and_never_removed() {
    let f = Fixture::new("rh-malformed");
    shift(&f, "2024-01-01", false);
    f.file("archive/notes/readme.md", "x\n");
    f.file("archive/2024-01-01-shift-x/punch-list.md", "## Items\n");
    f.file("archive/stray.txt", "x\n");
    symlink(&at(&f, "archive/notes"), &at(&f, "archive/2024-05-05"));
    rules(&f, r#"{ "archiveDays": 30, "pin": [] }"#);
    let p = preview(&f);
    let skipped = named(&f, &p["skipped"]);
    for rel in [
        "archive/2024-01-01-shift-x",
        "archive/2024-05-05",
        "archive/notes",
        "archive/stray.txt",
    ] {
        assert!(skipped.contains(&rel.to_owned()), "{rel} is named: {p}");
    }
    assert_eq!(named(&f, &p["candidates"]), ["archive/2024-01-01"]);

    let (out, _, _) = ns(
        &f,
        &["--json"],
        &[("NIGHTSHIFT_RETENTION_ARCHIVE_DAYS", "1.5")],
    );
    let p: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(p["candidates"], serde_json::json!([]));
    assert!(
        p["problems"][0]
            .as_str()
            .unwrap()
            .contains("NIGHTSHIFT_RETENTION_ARCHIVE_DAYS is \"1.5\""),
        "{p}"
    );

    rules(&f, r#"{ "archiveDays": "30" }"#);
    let p = preview(&f);
    assert!(
        p["problems"][0]
            .as_str()
            .unwrap()
            .contains("cannot be read"),
        "{p}"
    );
    let (_, err, code) = ns(
        &f,
        &["--apply", "--approve", "0000:archive/2024-01-01"],
        &[],
    );
    assert_eq!(code, 2, "rules that do not read remove nothing: {err}");
    assert!(at(&f, "archive/2024-01-01").is_dir());
}

#[test]
fn pins_open_work_and_an_interrupted_archive_protect_what_they_name() {
    let f = Fixture::new("rh-protect");
    for name in ["2024-01-01", "2024-02-01", "2024-03-01", "2024-04-01"] {
        shift(&f, name, name == "2024-02-01");
    }
    f.file(
        "runtime/filing-day.journal",
        "run=day\nshift=abc\ndest=archive/2024-03-01\ndate=2024-03-01\ncarry=false\nstarted=x\n",
    );
    rules(
        &f,
        r#"{ "archiveDays": 30, "pin": ["archive/2024-01-01/receipts/01-done-aa11.md"] }"#,
    );
    let p = preview(&f);
    assert_eq!(named(&f, &p["candidates"]), ["archive/2024-04-01"]);
    let why = |rel: &str| {
        find(&f, &p["protected"], rel)["why"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(
        why("archive/2024-01-01"),
        "pinned",
        "a pin inside a shift keeps the shift"
    );
    assert_eq!(why("archive/2024-02-01"), "active");
    assert_eq!(why("archive/2024-03-01"), "recoveryCritical");
}

#[test]
fn a_condensed_shift_whose_summary_leaves_out_a_completed_item_is_refused_by_name() {
    let f = Fixture::new("rh-covered");
    for name in ["2024-01-01", "2024-02-01"] {
        shift(&f, name, false);
    }
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let covered = "# Night\nItems: 1\n\n## 1. Done. <!-- id: aa11 -->\nOutcome: It is in.\nVerification: `make test` passed\n";
    f.file("archive/history/shifts/2024-01-01.md", covered);
    let approved = approve(&f, &preview(&f), "archive/2024-02-01");
    f.file(
        "archive/history/shifts/2024-02-01.md",
        "# Night\nItems: 1\n",
    );
    let p = preview(&f);
    assert_eq!(named(&f, &p["candidates"]), ["archive/2024-01-01"]);
    let kept = find(&f, &p["protected"], "archive/2024-02-01");
    assert_eq!(kept["why"], "notCovered");
    assert!(kept["detail"].as_str().unwrap().contains("1. Done."));
    let (out, err, _) = ns(&f, &["--apply", "--approve", &approved], &[]);
    assert!(format!("{out}{err}").contains("1. Done."), "{out}{err}");
    assert!(at(&f, "archive/2024-02-01").is_dir());
}

#[test]
fn condensed_shifts_are_candidates_without_a_policy_and_only_the_approved_ones_go() {
    let f = Fixture::new("rh-condensed");
    let covered = "# Night\nItems: 1\n\n## 1. Done. <!-- id: aa11 -->\nOutcome: It is in.\nVerification: `make test` passed\n";
    for name in ["2024-01-01", "2024-02-01", "2024-03-01", "2024-04-01"] {
        shift(&f, name, false);
    }
    rules(&f, "{}");
    for name in ["2024-01-01", "2024-02-01"] {
        f.file(&format!("archive/history/shifts/{name}.md"), covered);
    }
    f.file(
        "archive/history/shifts/2024-03-01.md",
        "# Night\nItems: 1\n",
    );
    f.file(
        "archive/history/export.md",
        "# Export\n\nFrom [its receipt](../2024-01-01/receipts/01-done-aa11.md).\n",
    );
    let (out, err, _) = ns(&f, &["--condensed", "--json"], &[]);
    let p: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}{err}"));
    assert_eq!(
        named(&f, &p["candidates"]),
        ["archive/2024-01-01", "archive/2024-02-01"]
    );
    assert_eq!(named(&f, &p["protected"]), ["archive/2024-03-01"]);
    let first = find(&f, &p["candidates"], "archive/2024-01-01");
    assert_eq!(first["contents"].as_array().map(Vec::len), Some(6));
    assert_eq!(preview(&f)["candidates"], serde_json::json!([]));
    let approved = approve(&f, &p, "archive/2024-01-01");
    let (_, err, code) = ns(&f, &["--condensed", "--apply", "--approve", &approved], &[]);
    assert_eq!(code, 0, "{err}");
    assert!(!at(&f, "archive/2024-01-01").exists());
    assert!(at(&f, "archive/2024-02-01").is_dir());
    assert!(log(&f).contains("2024-01-01"), "{}", log(&f));
}

#[test]
fn a_kept_record_that_links_into_a_candidate_keeps_it_until_it_goes_too() {
    let f = Fixture::new("rh-shared");
    shift(&f, "2024-01-01", false);
    f.file(
        "archive/history/export-notes.md",
        "Decided in [the receipt](../2024-01-01/runs/night/receipts/01-done-aa11.md).\n",
    );
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let p = preview(&f);
    let kept = find(&f, &p["protected"], "archive/2024-01-01");
    assert_eq!(kept["why"], "referenced");
    assert!(kept["detail"]
        .as_str()
        .unwrap()
        .contains("archive/history/export-notes.md"));

    // The receipts policy alone expires the receipt; its evidence stays, for the receipt is kept.
    rules(
        &f,
        r#"{ "policies": [{ "category": "evidence", "maxCount": 0, "maxAgeDays": 30 }] }"#,
    );
    let p = preview(&f);
    assert_eq!(
        find(
            &f,
            &p["protected"],
            "archive/2024-01-01/runtime/evidence/aa11"
        )["why"],
        "referenced"
    );

    // When the record that links goes too, nothing kept needs the shift.
    crate::support::set_modified(
        &at(&f, "archive/history/export-notes.md"),
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(DAY),
    );
    rules(
        &f,
        r#"{ "archiveDays": 30, "policies": [{ "category": "historyDetail", "maxAgeDays": 30 }] }"#,
    );
    let p = preview(&f);
    assert_eq!(
        named(&f, &p["candidates"]),
        ["archive/2024-01-01", "archive/history/export-notes.md"]
    );
}

#[test]
fn an_escaped_link_is_read_as_the_name_it_stands_for() {
    let f = Fixture::new("rh-escaped");
    shift(&f, "2024-01-01", false);
    f.file("archive/2024-01-01/my notes.md", "It went well.\n");
    f.file("archive/2024-01-01/100%25.md", "As it is written.\n");
    f.file(
        "archive/history/export-notes.md",
        "[a](../2024-01-01/my%20notes.md) [b](../2024-01-01/100%25.md) [c](../2024-01-01/no%20such.md)\n",
    );
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let p = preview(&f);
    let missing: Vec<&str> = p["missing"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["from"].as_str().unwrap().ends_with("export-notes.md"))
        .map(|m| m["to"].as_str().unwrap().rsplit('/').next().unwrap())
        .collect();
    assert_eq!(missing, ["no such.md"]);
    // The link alone keeps the shift.
    f.file(
        "archive/history/export-notes.md",
        "[a](../2024-01-01/my%20notes.md)\n",
    );
    let p = preview(&f);
    assert_eq!(
        find(&f, &p["protected"], "archive/2024-01-01")["why"],
        "referenced"
    );
}

#[test]
fn an_apply_removes_only_the_approved_that_still_qualify_and_records_each() {
    let f = Fixture::new("rh-apply");
    for name in ["2024-01-01", "2024-02-01", "2024-03-01", "2024-04-01"] {
        shift(&f, name, false);
    }
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let p = preview(&f);
    let tokens: Vec<String> = ["2024-01-01", "2024-02-01", "2024-03-01", "2024-04-01"]
        .map(|name| approve(&f, &p, &format!("archive/{name}")))
        .into();
    assert_eq!(
        ns(&f, &["--apply"], &[]).2,
        1,
        "an apply names what was approved"
    );
    // Between the preview and the apply: one changes, one is gone, one gains a kept link, and a
    // new shift becomes eligible without being shown.
    f.file("archive/2024-02-01/receipts/02-late.md", "# late\n");
    std::fs::remove_dir_all(at(&f, "archive/2024-03-01")).unwrap();
    f.file(
        "archive/history/notes.md",
        "[see](../2024-04-01/runs/night/punch-list.md)\n",
    );
    shift(&f, "2024-05-01", false);
    let mut args = vec!["--apply", "--json"];
    for t in &tokens {
        args.extend(["--approve", t.as_str()]);
    }
    let (out, err, code) = ns(&f, &args, &[]);
    assert_eq!(code, 0, "{err}");
    let done: Value = serde_json::from_str(&out).unwrap();
    let removed: Vec<(String, bool)> = done["removed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["path"]
                    .as_str()
                    .unwrap()
                    .rsplit('/')
                    .next()
                    .unwrap()
                    .to_owned(),
                r["missing"].as_bool().unwrap(),
            )
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(
        removed,
        [
            ("2024-01-01".to_owned(), false),
            ("2024-03-01".to_owned(), true)
        ]
    );
    let skipped = named(&f, &done["skipped"]);
    assert_eq!(skipped, ["archive/2024-02-01", "archive/2024-04-01"]);
    assert!(done["skipped"][0]["reason"]
        .as_str()
        .unwrap()
        .contains("changed since the preview"));
    assert!(done["skipped"][1]["reason"]
        .as_str()
        .unwrap()
        .contains("protected now"));
    assert!(!at(&f, "archive/2024-01-01").exists());
    for kept in [
        "archive/2024-02-01",
        "archive/2024-04-01",
        "archive/2024-05-01",
    ] {
        assert!(at(&f, kept).is_dir(), "{kept} stays");
    }
    let log = log(&f);
    assert!(
        log.contains("· expired · archive/2024-01-01 · filedShifts, archiveDays=30"),
        "{log}"
    );
    assert!(
        log.contains("· missing · archive/2024-03-01 · approved, and already gone"),
        "{log}"
    );
    assert!(
        log.contains("· skipped · archive/2024-02-01 · it changed since the preview"),
        "{log}"
    );
}

#[test]
fn a_link_to_an_expired_record_reads_as_expired_and_any_other_as_missing() {
    let f = Fixture::new("rh-missing");
    shift(&f, "2024-01-01", false);
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let token = approve(&f, &preview(&f), "archive/2024-01-01");
    assert_eq!(ns(&f, &["--apply", "--approve", &token], &[]).2, 0);
    // A link left to the removed shift reads as expired, and one to a path never removed as missing.
    f.file(
        "archive/history/older.md",
        "[a](../2024-01-01/runs/night/punch-list.md) [b](../2023-01-01/punch-list.md)\n",
    );
    let p = preview(&f);
    let missing: Vec<(String, Value)> = p["missing"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["to"]
                    .as_str()
                    .unwrap()
                    .rsplit("archive/")
                    .next()
                    .unwrap()
                    .to_owned(),
                m["expiredOn"].clone(),
            )
        })
        .filter(|(to, _)| to.starts_with("2023") || to.starts_with("2024-01-01"))
        .collect();
    assert!(
        missing
            .iter()
            .any(|(to, on)| to.starts_with("2024-01-01") && on.is_string()),
        "{missing:?}"
    );
    assert!(
        missing
            .iter()
            .any(|(to, on)| to.starts_with("2023") && on.is_null()),
        "{missing:?}"
    );
    // A person reads how many there are, and each of them on asking.
    let (short, _, _) = ns(&f, &[], &[]);
    assert!(
        short.contains("Links to records that are gone: 2, 1 of them removed by retention."),
        "{short}"
    );
    assert!(!short.contains("2023-01-01"), "{short}");
    let (listed, _, _) = ns(&f, &["--links"], &[]);
    assert!(
        listed.contains(
            "Missing   archive/history/older.md links to archive/2023-01-01/punch-list.md"
        ),
        "{listed}"
    );
    assert!(
        listed.contains("Expired   archive/history/older.md"),
        "{listed}"
    );
}

#[test]
fn nothing_is_removed_while_a_run_is_armed() {
    let f = Fixture::new("rh-armed");
    shift(&f, "2024-01-01", false);
    f.file("shifts/day/punch-list.md", OPEN);
    f.file("shifts/day/runtime/.shift-armed", "");
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let p = preview(&f);
    assert_eq!(p["armed"], "day");
    let (_, err, code) = ns(
        &f,
        &[
            "--apply",
            "--approve",
            &approve(&f, &p, "archive/2024-01-01"),
        ],
        &[],
    );
    assert_eq!(code, 2);
    assert!(
        err.contains("refuse to delete while the shift day is armed"),
        "{err}"
    );
    assert!(at(&f, "archive/2024-01-01").is_dir());
}

fn export_dir(f: &Fixture) -> PathBuf {
    let dir = f.project.join("exports");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn an_export_verifies_before_it_counts_and_restores_into_a_fresh_clone() {
    let f = Fixture::new("rh-export");
    shift(&f, "2024-01-01", false);
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let dir = export_dir(&f);
    let p = preview(&f);
    let token = approve(&f, &p, "archive/2024-01-01");
    let (out, err, code) = ns(
        &f,
        &[
            "--apply",
            "--json",
            "--approve",
            &token,
            "--export",
            dir.to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    let done: Value = serde_json::from_str(&out).unwrap();
    let archive = done["export"]["archive"].as_str().unwrap().to_owned();
    assert_eq!(done["export"]["verified"], true);
    assert_eq!(done["export"]["files"], 6);
    assert!(archive.ends_with(".tar.gz") && Path::new(&archive).is_file());
    let left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left.len(), 1, "no partial or staging file stays: {left:?}");
    assert!(!at(&f, "archive/2024-01-01").exists());
    let archive_path = crate::support::spelled(&archive);
    assert!(crate::support::spelled(&log(&f)).contains(&format!("exported to {archive_path}")));

    let clone = Fixture::new("rh-export-clone");
    clone.file("state-version", "5\n");
    let (out, err, code) = ns(&clone, &["--restore", &archive, "--json"], &[]);
    assert_eq!(code, 0, "{err}");
    let restored: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(restored["restored"].as_array().unwrap().len(), 6);
    assert_eq!(
        crate::support::read_record(at(&clone, "archive/2024-01-01/punch-list.md")).unwrap(),
        DONE
    );
    assert!(log(&clone).contains("· restored · archive/2024-01-01 · from "));
    let (out, _, code) = ns(&clone, &["--restore", &archive], &[]);
    assert_eq!(code, 0);
    assert!(
        out.contains("restored 0 of 5") && out.contains("already there, unchanged"),
        "{out}"
    );
}

#[test]
fn a_partial_or_altered_export_is_never_trusted() {
    let f = Fixture::new("rh-partial");
    shift(&f, "2024-01-01", false);
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let dir = export_dir(&f);
    let (out, err, code) = ns(&f, &["--export", dir.to_str().unwrap(), "--json"], &[]);
    assert_eq!(code, 0, "{err}");
    let archive = serde_json::from_str::<Value>(&out).unwrap()["archive"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        preview(&f)["candidates"][0]["exportedTo"],
        archive.as_str(),
        "a verified export makes it recoverable"
    );

    // Cut short: the archive no longer has the size it was verified at, and does not restore.
    let bytes = std::fs::read(&archive).unwrap();
    crate::support::write_record(&archive, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(preview(&f)["candidates"][0]["exported"], false);
    let clone = Fixture::new("rh-partial-clone");
    clone.file("state-version", "5\n");
    let (_, err, code) = ns(&clone, &["--restore", &archive], &[]);
    assert_eq!(code, 3, "{err}");
    assert!(
        !at(&clone, "archive").exists(),
        "nothing is restored from a cut archive"
    );

    // Altered: a file that no longer matches its manifest refuses the whole restore.
    let work = f.project.join("work");
    std::fs::create_dir_all(&work).unwrap();
    crate::support::write_record(&archive, &bytes).unwrap();
    assert!(Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(&work)
        .status()
        .unwrap()
        .success());
    crate::support::write_record(work.join("archive/2024-01-01/punch-list.md"), "forged\n")
        .unwrap();
    let forged = dir.join("forged.tar.gz");
    assert!(Command::new("tar")
        .arg("-czf")
        .arg(&forged)
        .arg("-C")
        .arg(&work)
        .arg(".")
        .status()
        .unwrap()
        .success());
    let (_, err, code) = ns(&clone, &["--restore", forged.to_str().unwrap()], &[]);
    assert_eq!(code, 3);
    assert!(err.contains("does not match its digest"), "{err}");
    assert!(!at(&clone, "archive").exists());
}

fn action(id: &str, verb: &str, targets: &[&str], signed: bool) -> String {
    let payload = serde_json::json!({
        "v": 1, "action": verb, "actionId": id, "workspace": "w", "targets": targets, "revision": "r",
        "outcome": "ok", "at": "2026-01-01T00:00:00Z", "actor": "ana", "role": "approved",
        "character": null, "delegation": null, "agent": null, "keyId": if signed { "k1" } else { "" },
    });
    let signature = if signed {
        Value::from("-----BEGIN SSH SIGNATURE-----")
    } else {
        Value::Null
    };
    format!(
        "{}\n",
        serde_json::json!({ "id": id, "at": 1, "kind": "action", "worker": "", "item": "", "reason": "", "data": { "payload": payload, "signature": signature } })
    )
}

#[test]
fn signed_actions_disputes_and_the_roster_keep_what_verification_needs() {
    let f = Fixture::new("rh-signed");
    for name in [
        "2024-01-01",
        "2024-02-01",
        "2024-03-01",
        "2024-04-01",
        "2024-05-01",
    ] {
        shift(&f, name, false);
    }
    f.file("plans/p/punch-list.md", "# Plan\n");
    f.file("roster/ana.jsonl", "{\"key\":\"k1\"}\n");
    // An old shift whose signed approval acts on a kept plan.
    f.file(
        "archive/2024-01-01/runtime/events/ana.jsonl",
        &action(
            "a1",
            "plan.approve",
            &["file:.nightshift/plans/p/punch-list.md"],
            true,
        ),
    );
    // An old shift holding a record a kept, signed approval acted on.
    f.file("shifts/day/punch-list.md", DONE);
    f.file(
        "shifts/day/runtime/events/ana.jsonl",
        &action(
            "a2",
            "receipt.approve",
            &["file:.nightshift/archive/2024-02-01/receipts/01-done-aa11.md"],
            true,
        ),
    );
    // An old shift whose action a kept stream disputes.
    f.file(
        "archive/2024-03-01/runtime/events/bo.jsonl",
        &action("a3", "item.execute", &["item:zz99"], false),
    );
    f.file(
        "shifts/day/runtime/events/bo.jsonl",
        &action("a4", "action.dispute", &["action:a3"], true),
    );
    // An old shift whose signed approval acts only on its own records goes with them.
    f.file(
        "archive/2024-04-01/runtime/events/ana.jsonl",
        &action(
            "a5",
            "receipt.approve",
            &["file:.nightshift/archive/2024-04-01/receipts/01-done-aa11.md"],
            true,
        ),
    );
    rules(&f, r#"{ "archiveDays": 30 }"#);
    let p = preview(&f);
    let why = |rel: &str| {
        find(&f, &p["protected"], rel)["why"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(why("archive/2024-01-01"), "signed");
    assert_eq!(why("archive/2024-02-01"), "signed");
    assert_eq!(why("archive/2024-03-01"), "disputed");
    assert_eq!(
        named(&f, &p["candidates"]),
        ["archive/2024-04-01", "archive/2024-05-01"]
    );

    // Expiring the others leaves every kept approval, its record and the roster as they were.
    let kept = |f: &Fixture| {
        [
            "roster",
            "shifts/day",
            "staging",
            "archive/2024-01-01",
            "archive/2024-02-01",
            "archive/2024-03-01",
        ]
        .map(|rel| tree(&at(f, rel), &f.project))
    };
    let before = kept(&f);
    let tokens: Vec<String> = ["archive/2024-04-01", "archive/2024-05-01"]
        .map(|r| approve(&f, &p, r))
        .into();
    let mut args = vec!["--apply"];
    for t in &tokens {
        args.extend(["--approve", t.as_str()]);
    }
    let (_, err, code) = ns(&f, &args, &[]);
    assert_eq!(code, 0, "{err}");
    assert!(!at(&f, "archive/2024-04-01").exists() && !at(&f, "archive/2024-05-01").exists());
    assert_eq!(
        kept(&f),
        before,
        "a retained approval keeps everything it verifies with"
    );
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn removal_is_local_and_never_touches_git() {
    let f = Fixture::new("rh-git");
    shift(&f, "2024-01-01", false);
    rules(&f, r#"{ "archiveDays": 30 }"#);
    git(&f.project, &["init", "-q"]);
    git(&f.project, &["add", ".nightshift/archive"]);
    git(&f.project, &["commit", "-qm", "history"]);
    git(
        &f.project,
        &["remote", "add", "origin", "https://example.invalid/x.git"],
    );
    let p = preview(&f);
    let c = &p["candidates"][0];
    assert_eq!(c["tracked"], true);
    assert_eq!(
        c["trackedIn"],
        serde_json::json!(["the project repository"])
    );
    assert!(
        c["collaborators"]
            .as_str()
            .unwrap()
            .contains("in every clone that has it"),
        "{c}"
    );
    let head = git(&f.project, &["rev-parse", "HEAD"]);
    let (_, err, code) = ns(
        &f,
        &[
            "--apply",
            "--approve",
            &approve(&f, &p, "archive/2024-01-01"),
        ],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(git(&f.project, &["rev-parse", "HEAD"]), head, "no commit");
    assert!(
        git(&f.project, &["diff", "--cached", "--name-only"]).is_empty(),
        "nothing staged"
    );
    assert!(
        git(&f.project, &["ls-files"]).contains(".nightshift/archive/2024-01-01/contract.md"),
        "the index still has it: no git rm"
    );
}

fn raw(f: &Fixture) -> Value {
    let (out, err, code) = ns(f, &["--raw", "--json"], &[]);
    assert_eq!(code, 0, "{err}");
    serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"))
}

/// A filed shift with an agent's output, an event log, a screenshot its receipt shows and a page
/// of notes kept as evidence. Its name goes on after the word a second shift of a day is numbered by.
const FILED: &str = "archive/2024-01-01-shift-words-in-the-app";

fn with_raw_data(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file(&format!("{FILED}/.shift-id"), "0123456789abcdef\n");
    f.file(&format!("{FILED}/punch-list.md"), DONE);
    f.file(
        &format!("{FILED}/receipts/01-done-aa11.md"),
        "# 1. Done\n\n![the screen](./01-done-aa11/screen.png)\n",
    );
    f.file(
        &format!("{FILED}/receipts/01-done-aa11/screen.png"),
        &"p".repeat(20_000),
    );
    f.file(
        &format!("{FILED}/receipts/02-notes-bb22/notes.md"),
        "# What was compared\n",
    );
    f.file(
        &format!("{FILED}/agents/builder-aa11/runtime/worker-output.log"),
        &"o".repeat(50_000),
    );
    f.file(
        &format!("{FILED}/runtime/events/session-a.jsonl"),
        &"e".repeat(30_000),
    );
    f.file(
        &format!("{FILED}/runtime/shift-log.md"),
        "2024-01-01 10:00 · started\n",
    );
}

/// An archive folder with only what a start keeps for itself is offered whole; one that holds a log,
/// a list or a file somebody put there never is, nor the folder of a shift that waits to be filed.
#[test]
fn what_an_interrupted_start_left_in_the_archive_is_offered_whole() {
    let f = Fixture::new("rh-left");
    with_raw_data(&f);
    for (folder, extra) in [
        ("2024-01-02-left", None),
        ("2024-01-03-log", Some("runtime/shift-log.md")),
        ("2024-01-04-list", Some("punch-list.md")),
        ("2024-01-05-note", Some("why.txt")),
    ] {
        f.file(&format!("archive/{folder}/.shift-id"), "00ff\n");
        f.file(
            &format!("archive/{folder}/runtime/shift-policy.json"),
            "{}\n",
        );
        f.file(
            &format!("archive/{folder}/runtime/usage/turns.tsv"),
            "1\t2\n",
        );
        if let Some(rel) = extra {
            f.file(&format!("archive/{folder}/{rel}"), DONE);
        }
    }
    f.file("archive/2024-01-06-waits/.shift-id", "00aa\n");
    f.file("archive/2024-01-06-waits/runtime/shift-policy.json", "{}\n");
    f.file("shifts/waits/punch-list.md", DONE);
    f.file("shifts/waits/runtime/.ended", "shiftId=00aa\n");
    let p = raw(&f);
    let offered: Vec<String> = named(&f, &p["candidates"])
        .into_iter()
        .filter(|c| !c.starts_with(FILED))
        .collect();
    assert_eq!(offered, ["archive/2024-01-02-left"]);
    let token = approve(&f, &p, "archive/2024-01-02-left");
    let (_, err, code) = ns(&f, &["--raw", "--apply", "--approve", &token], &[]);
    assert_eq!(code, 0, "{err}");
    let archive = f.project.join(".nightshift/archive");
    assert!(!archive.join("2024-01-02-left").exists());
    assert!(archive.join("2024-01-05-note/why.txt").is_file());
}

#[test]
fn raw_data_is_offered_the_biggest_first_and_no_written_record_with_it() {
    let f = Fixture::new("rh-raw");
    with_raw_data(&f);
    let output = format!("{FILED}/agents/builder-aa11/runtime/worker-output.log");
    let p = raw(&f);
    assert_eq!(
        named(&f, &p["candidates"]),
        [
            output.clone(),
            format!("{FILED}/runtime/events"),
            format!("{FILED}/receipts/01-done-aa11"),
        ]
    );
    // The written records take the room of many small files, more on some file systems than on others.
    let room: Vec<u64> = p["room"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| {
            !r["what"]
                .as_str()
                .unwrap()
                .starts_with("the written records")
        })
        .map(|r| r["bytes"].as_u64().unwrap())
        .collect();
    assert_eq!(room.len(), 3, "{}", p["room"]);
    for (taken, held) in room.iter().zip([50_000, 30_000, 20_000]) {
        assert!(
            (held..held + 10_000).contains(taken),
            "{taken} for {held}: {}",
            p["room"]
        );
    }
    let picture = find(
        &f,
        &p["candidates"],
        &format!("{FILED}/receipts/01-done-aa11"),
    );
    assert_eq!(
        named(
            &f,
            &serde_json::json!([{ "path": picture["dependencies"][0] }])
        ),
        [format!("{FILED}/receipts/01-done-aa11.md")],
        "the receipt that shows it is named"
    );

    let token = approve(&f, &p, &output);
    let dir = export_dir(&f);
    let (out, err, code) = ns(
        &f,
        &[
            "--raw",
            "--apply",
            "--approve",
            &token,
            "--export",
            dir.to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("--restore brings it back"), "{out}");
    assert!(!at(&f, &output).exists());
    for kept in [
        "contract.md",
        "items/01-done-aa11.md",
        "runtime/shift-log.md",
        "runtime/events",
    ] {
        assert!(at(&f, &format!("{FILED}/{kept}")).exists(), "{kept}");
    }
    let (_, err, code) = ns(&f, &["--raw", "--apply", "--approve", &token], &[]);
    assert_eq!(code, 0, "asked twice, it is gone already: {err}");
}

#[test]
fn what_a_removal_can_bring_back_is_said_of_the_files_as_they_are_now() {
    let f = Fixture::new("rh-back");
    with_raw_data(&f);
    let output = format!("{FILED}/agents/builder-aa11/runtime/worker-output.log");
    let said = |f: &Fixture| {
        let p = raw(f);
        find(f, &p["candidates"], &output)["recoverable"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    git(&f.project, &["init", "-q"]);
    git(&f.project, &["add", "-f", ".nightshift/archive"]);
    assert!(said(&f).starts_with("no:"), "added and never committed");
    git(&f.project, &["commit", "-qm", "history"]);
    assert!(said(&f).starts_with("only from a commit"));
    f.file(&output, &"n".repeat(50_000));
    assert!(said(&f).starts_with("no:"), "changed since the commit");
}

#[test]
fn logs_are_offered_without_evidence_or_a_written_record() {
    let f = Fixture::new("rh-logs");
    with_raw_data(&f);
    let output = format!("{FILED}/agents/builder-aa11/runtime/worker-output.log");
    let (out, err, code) = ns(&f, &["--logs", "--json"], &[]);
    assert_eq!(code, 0, "{err}");
    let p: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    assert_eq!(
        named(&f, &p["candidates"]),
        [output.clone(), format!("{FILED}/runtime/events")]
    );
    let token = approve(&f, &p, &output);
    let (_, err, code) = ns(&f, &["--logs", "--apply", "--approve", &token], &[]);
    assert_eq!(code, 0, "{err}");
    assert!(!at(&f, &output).exists());
    for kept in [
        "contract.md",
        "items/01-done-aa11.md",
        "runtime/shift-log.md",
        "runtime/events",
        "receipts/01-done-aa11.md",
        "receipts/01-done-aa11/screen.png",
        "receipts/02-notes-bb22/notes.md",
    ] {
        assert!(at(&f, &format!("{FILED}/{kept}")).exists(), "{kept}");
    }
}

#[test]
fn a_shift_filter_limits_the_preview_and_leaves_every_other_shift() {
    let f = Fixture::new("rh-shift");
    let covered = "# Night\nItems: 1\n\n## 1. Done. <!-- id: aa11 -->\nOutcome: It is in.\nVerification: `make test` passed\n";
    for name in ["2024-01-01", "2024-02-01"] {
        shift(&f, name, false);
        f.file(&format!("archive/history/shifts/{name}.md"), covered);
        f.file(
            &format!("archive/{name}/runtime/events/session-a.jsonl"),
            "e\n",
        );
    }
    rules(&f, "{}");
    let (out, err, _) = ns(&f, &["--condensed", "--shift", "2024-01-01", "--json"], &[]);
    let p: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}{err}"));
    assert_eq!(named(&f, &p["candidates"]), ["archive/2024-01-01"]);
    let other = {
        let (out, err, _) = ns(&f, &["--condensed", "--json"], &[]);
        let all: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}{err}"));
        approve(&f, &all, "archive/2024-02-01")
    };
    let (_, err, code) = ns(
        &f,
        &[
            "--condensed",
            "--shift",
            "2024-01-01",
            "--apply",
            "--approve",
            &other,
        ],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    assert!(at(&f, "archive/2024-01-01").is_dir());
    assert!(at(&f, "archive/2024-02-01").is_dir());
    let (out, err, _) = ns(&f, &["--logs", "--shift", "2024-01-01", "--json"], &[]);
    let logs: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}{err}"));
    assert_eq!(
        named(&f, &logs["candidates"]),
        ["archive/2024-01-01/runtime/events"]
    );
    let (_, err, code) = ns(&f, &["--logs", "--shift", "a/path", "--json"], &[]);
    assert_eq!(code, 1, "{err}");
}
