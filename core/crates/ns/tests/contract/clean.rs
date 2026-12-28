//! `ns clean` takes a temporary file's leftover only once its release holds, and nothing else: a
//! preview changes nothing, an apply removes exactly the candidates and records the pass, a
//! second sweep finds nothing more, and records, usage, links and a working or resumable run's
//! scratch stay.

use std::path::Path;
use std::process::Command;

use crate::support::{symlink, tree, Fixture};

fn clean(f: &Fixture, rest: &[&str]) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    // Other tests name a run for the whole test process; this one covers every run of its site.
    command
        .arg("clean")
        .arg("--project")
        .arg(&f.project)
        .args(rest)
        .env_remove("NIGHTSHIFT_SHIFT");
    let (out, err, code) = crate::support::execute(command, None);
    (format!("{out}{err}"), code)
}

const DONE: &str = "# Punch List — night\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n";
const OPEN: &str = "# Punch List — day\n\n## Items\n\n- [ ] **1. Open.** <!-- id: bb22 -->\n";

/// A finished run, a working run, a stopped run, each with scratch, and the finished one's records.
fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", DONE);
    f.file("shifts/night/runtime/.shift-pulse", "pulse\n");
    f.file("shifts/night/runtime/.list-seen", "seen\n");
    f.file("shifts/night/runtime/shift-log.md", "# Shift log\n");
    f.file("shifts/night/runtime/usage/session-1.tsv", "turn\t1\n");
    f.file("shifts/night/receipts/1-done-aa11.md", "# 1. Done.\n");
    // The site lock, left by a holder long gone, while another run still works.
    f.file("runtime/.lock.d/pid", "999999\n");
    f.file("shifts/day/punch-list.md", OPEN);
    f.file("shifts/day/runtime/.shift-armed", "");
    f.file("shifts/day/runtime/.shift-pulse", "pulse\n");
    f.file("shifts/dusk/punch-list.md", OPEN);
    f.file("shifts/dusk/STOP", "");
    f.file("shifts/dusk/runtime/.shift-pulse", "pulse\n");
}

fn at(f: &Fixture, rel: &str) -> std::path::PathBuf {
    f.project.join(".nightshift").join(rel)
}

#[test]
fn clean_takes_only_settled_scratch_and_a_second_sweep_finds_nothing() {
    let f = Fixture::new("clean");
    site(&f);
    let link_target = f.project.join("elsewhere.txt");
    crate::support::write_record(&link_target, "not Nightshift's").unwrap();
    symlink(&link_target, &at(&f, "shifts/night/runtime/.stall"));
    let before = tree(&f.project.join(".nightshift"), &f.project);

    let (out, code) = clean(&f, &["--preview"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        tree(&f.project.join(".nightshift"), &f.project),
        before,
        "a preview changes nothing"
    );
    let line = |prefix: &str, rel: &str| {
        let path = crate::support::spelled(&at(&f, rel).to_string_lossy());
        out.lines()
            .any(|l| l.starts_with(prefix) && l.contains(&path))
    };
    assert!(
        line("candidate", "shifts/night/runtime/.shift-pulse"),
        "{out}"
    );
    assert!(
        line("candidate", "shifts/night/runtime/.list-seen"),
        "{out}"
    );
    assert!(
        line("skipped", "runtime/.lock.d"),
        "a shared lock stays while a run works: {out}"
    );
    assert!(
        line("skipped", "shifts/day/runtime/.shift-pulse"),
        "the working run's scratch stays: {out}"
    );
    assert!(
        line("skipped", "shifts/dusk/runtime/.shift-pulse"),
        "a stopped run is not finished: {out}"
    );
    assert!(
        line("skipped", "shifts/night/runtime/.stall"),
        "a link is never followed: {out}"
    );
    assert!(
        !out.contains("usage/session-1.tsv") && !out.contains("1-done-aa11.md"),
        "records are never candidates"
    );

    let (out, code) = clean(&f, &["--apply"]);
    assert_eq!(code, 0, "{out}");
    for gone in [
        "shifts/night/runtime/.shift-pulse",
        "shifts/night/runtime/.list-seen",
    ] {
        assert!(!at(&f, gone).exists(), "{gone} stayed: {out}");
    }
    for kept in [
        "shifts/day/runtime/.shift-pulse",
        "shifts/dusk/runtime/.shift-pulse",
        "shifts/night/runtime/usage/session-1.tsv",
        "shifts/night/receipts/1-done-aa11.md",
    ] {
        assert!(at(&f, kept).exists(), "{kept} was taken: {out}");
    }
    assert!(
        link_target.exists()
            && std::fs::symlink_metadata(at(&f, "shifts/night/runtime/.stall")).is_ok()
    );
    let log = crate::support::read_record(at(&f, "shifts/night/runtime/shift-log.md")).unwrap();
    assert!(log.contains("cleaner: removed 2 leftover(s)"), "{log}");

    // Again: nothing more to reclaim, and nothing else changes.
    let settled = tree(&f.project.join(".nightshift"), &f.project);
    let (out, code) = clean(&f, &["--apply"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("reclaimed 0 bytes from 0 leftover(s)"),
        "{out}"
    );
    assert_eq!(tree(&f.project.join(".nightshift"), &f.project), settled);
}

#[test]
fn clean_follows_the_owners_exclusions_and_keeps_a_held_lock() {
    let f = Fixture::new("clean-settings");
    site(&f);
    f.file(
        "rules.json",
        "{\n  \"cleanup\": { \"exclude\": [\"list-seen\"] }\n}\n",
    );
    // The site lock's holder is the test itself, which runs; no run works.
    f.file("runtime/.lock.d/pid", &format!("{}\n", std::process::id()));
    std::fs::remove_file(at(&f, "shifts/day/runtime/.shift-armed")).unwrap();
    let (out, code) = clean(&f, &["--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let skipped = |rel: &str| {
        out.lines()
            .any(|l| l.starts_with("skipped") && l.contains(rel))
    };
    assert!(
        skipped("runtime/.list-seen") && out.contains("your settings exclude it"),
        "{out}"
    );
    assert!(
        skipped("/runtime/.lock.d") && out.contains("still runs"),
        "{out}"
    );
    assert!(!out.contains("shifts/day/"), "--shift names one run: {out}");
    assert_eq!(
        clean(&f, &["--shift", "nope"]),
        (
            "clean: there is no shift named nope; shifts: day, dusk, night\n".to_owned(),
            1
        )
    );
    assert!(Path::new(&at(&f, "runtime/.lock.d")).exists());
}

#[test]
fn clean_never_applies_history_retention() {
    let f = Fixture::new("clean-retention");
    site(&f);
    // History older than the owner's retention rule, which only retain-history may expire.
    f.file(
        "rules.json",
        "{\n  \"retention\": { \"archiveDays\": 1 }\n}\n",
    );
    f.file("archive/2020-01-01/punch-list.md", DONE);
    f.file("archive/2020-01-01/shift-log.md", "# Shift log\n");
    let (out, code) = clean(&f, &["--apply"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        crate::support::has_record(at(&f, "archive/2020-01-01/punch-list.md")),
        "{out}"
    );
    assert!(
        !out.contains("archive/2020-01-01"),
        "filed history is never a candidate: {out}"
    );
}

#[test]
fn a_finished_shifts_worktree_is_named_and_left() {
    let f = Fixture::new("clean-worktree");
    site(&f);
    crate::workspace::repository(&f.project.join("app"));
    let path = nightshift_application::project::paths::shown(&f.project.join("app"));
    f.file(
        "shifts/night/runtime/shift-worktree",
        &format!("path={path}\nbranch=main\ncheckout={path}\nshift=x\n"),
    );
    let (out, code) = clean(&f, &["--preview"]);
    assert_eq!(code, 0, "{out}");
    let named = out.lines().any(|l| l.contains(&path) && l.contains("main"));
    assert!(named, "{out}");
}
