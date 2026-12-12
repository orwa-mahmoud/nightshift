//! `ns morning-receipt` writes the page the shell writes, for every view and the owner's own
//! section list: how the shift ended, time and tokens, items, where review starts, interruptions,
//! decisions, snags, the baseline and what changed, unsupported findings and the next step.

use std::path::Path;
use std::process::Command;

use crate::support::{compare_writes, Fixture};

const T0: i64 = 1_797_000_000;

fn git(dir: &Path, args: &[&str], at: i64) {
    let date = format!("{at} +0000");
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .expect("git runs")
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn commit(dir: &Path, file: &str, text: &str, at: i64, subject: &str) {
    std::fs::write(dir.join(file), text).expect("a file");
    git(dir, &["add", file], at);
    git(dir, &["commit", "-q", "-m", subject], at);
}

const LIST: &str = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Gates\n\nRun `cargo test -p ns` and `cargo fmt --check`.\n\n## Items\n\n\
- [x] **1. One.** <!-- id: aa11 -->\n  - Evidence: `a.png` `b.png` check: report\n\
- [ ] **2. Two.** <!-- id: bb22 -->\n\
- [-] **3. Three.** <!-- id: cc33 -->\n";

const POLICY: &str = r#"{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-12-12T00:00:00Z","source":"composition","deadlineEpoch":null,"verificationLevel":"final","toolingPolicy":"existing-tools","allowances":[{"category":"containers","scope":"category","provenance":"one-shift"},{"category":"daemons","scope":"category","provenance":"rules"}]}"#;

const LEDGER: &str = concat!(
    r#"{"id":"b1","domain":"baseline","sourceClass":"eslint","source":"eslint .","status":"open","scope":"src/","rawDigest":"raw-b1-0123456789abcdef","details":{"environmentDigest":"env-0123456789abcdef","seen":[{"id":"c1","digest":"dc1"},{"id":"r1","digest":"dr1"}]}}"#,
    "\n",
    r#"{"id":"c1","domain":"lint","sourceClass":"eslint","source":"eslint .","status":"fixed","fix":"removed the import","verificationLocator":"src/a.js:3","digest":"dc1-0123456789abcdef"}"#,
    "\n",
    r#"{"id":"r1","domain":"lint","sourceClass":"eslint","source":"eslint .","status":"open","locator":"src/b.js:1","digest":"dr2","ladder":"verified-after-change"}"#,
    "\n",
    r#"{"id":"u1","domain":"a11y","sourceClass":"axe","source":"axe","status":"unsupported","locator":"page /"}"#,
    "\n"
);

fn site(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("runs/night/punch-list.md", LIST);
    f.file("runs/night/run/shift-policy.json", POLICY);
    f.file(
        "runs/night/run/usage/marks.tsv",
        &format!(
            "{T0}\tarm\t\t\t\n{}\t1. One.\t\ttick\t\n{}\t2. Two.\t\tswitch\t\n",
            T0 + 600,
            T0 + 1200
        ),
    );
    f.file(
        "runs/night/run/.ended",
        &format!(
            "shiftId=9f2c40ab77e51d63\nendedAt={}\nhost=claude\n",
            T0 + 1800
        ),
    );
    f.file(
        "runs/night/run/shift-log.md",
        "# Shift Log\n2026-12-11 23:00 · shift started\n2026-12-11 23:10 · revived the session\n\
2026-12-12 00:00 · shift started\n2026-12-12 00:05 · revived the session\n\
2026-12-12 00:06 · revived the session\n2026-12-13 00:06 · revived the session\n\
2026-12-12 00:07 · punch list changed: added 3. Three.\n\
2026-12-12 00:20:11 (UTC+04:00) · usage limit until 01:00\n2026-12-12 00:25 · handover: left at item 2\n",
    );
    f.file(
        "runs/night/inbox/parking-lot.md",
        "# Parking Lot\n\n---\n\n- Keep the export · waiting\n  - Default: CSV\n  - Rollback: drop it\n",
    );
    f.file(
        "runs/night/inbox/snag-log.md",
        "# Snag Log\n\n---\n\n- flake · seen · ignored, harmless · 2026-12-12\n- open one · evidence · 2026-12-12\n- old · ev · 2026-01-01\n",
    );
    f.file(
        "product/opportunity-map.md",
        "# Map\n\n### Faster start\nStatus: building\nCurrent phase: verify\nNext: ship the cache\n",
    );
    f.file("runs/night/run/evidence/findings.jsonl", LEDGER);
    f.file("runs/night/receipts/01-one-aa11.md", "# 1. One\n\nDone.\n");
    git(&f.project, &["init", "-q"], T0);
    commit(&f.project, "a.txt", "one\n", T0 - 100, "before the shift");
    commit(
        &f.project,
        "a.txt",
        "one\ntwo\n",
        T0 + 300,
        "first item work",
    );
    commit(&f.project, "b.txt", "b\n", T0 + 900, "second item work");
    commit(&f.project, "c.txt", "c\nc\n", T0 + 5000, "after every mark");
}

fn args(rest: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |p| {
        let mut v = vec!["--project".to_owned(), p.display().to_string()];
        v.extend(rest.iter().map(|s| (*s).to_owned()));
        v
    }
}

#[test]
fn every_view_matches_the_shell() {
    for (name, flags) in [
        ("mr-owner", &["--view", "owner"][..]),
        ("mr-reviewer", &["--view", "reviewer"][..]),
        ("mr-release", &["--view", "release"][..]),
        ("mr-artifact", &["--view", "artifact"][..]),
        ("mr-default", &[][..]),
    ] {
        let flags: &'static [&'static str] = flags;
        compare_writes("morning-receipt", name, site, args(flags));
    }
}

#[test]
fn the_owners_settings_and_the_out_file_match_the_shell() {
    compare_writes(
        "morning-receipt",
        "mr-sections",
        |f| {
            site(f);
            f.file(
                "rules.json",
                r#"{"handoff": {"view": "reviewer", "sections": ["next", "items", "snags"]}}"#,
            );
        },
        args(&[]),
    );
    compare_writes(
        "morning-receipt",
        "mr-stopped",
        |f| {
            site(f);
            f.file("runs/night/run/STOP", "deadline — the clock ran out\n");
        },
        args(&["--view", "owner"]),
    );
    compare_writes("morning-receipt", "mr-out", site, |p| {
        vec![
            "--project".into(),
            p.display().to_string(),
            "--out".into(),
            p.join(".nightshift/runs/night/receipts/morning-x.md")
                .display()
                .to_string(),
        ]
    });
    compare_writes(
        "morning-receipt",
        "mr-bad-ledger",
        |f| {
            site(f);
            f.file(
                "runs/night/run/evidence/findings.jsonl",
                &format!("{LEDGER}not json\n"),
            );
        },
        args(&["--view", "owner"]),
    );
    compare_writes(
        "morning-receipt",
        "mr-bare",
        |f| f.file("state-version", "3\n"),
        args(&["--view", "owner"]),
    );
}

#[test]
fn refusals_match_the_shell() {
    for (name, flags) in [
        ("mr-bad-view", &["--view", "odd"][..]),
        ("mr-bogus", &["--bogus"][..]),
        ("mr-no-value", &["--view"][..]),
        ("mr-help", &["--help"][..]),
    ] {
        let flags: &'static [&'static str] = flags;
        compare_writes("morning-receipt", name, site, args(flags));
    }
    compare_writes(
        "morning-receipt",
        "mr-absent",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("the state goes"),
        args(&[]),
    );
    compare_writes(
        "morning-receipt",
        "mr-missing",
        |_| {},
        |p| vec!["--project".into(), p.join("gone").display().to_string()],
    );
}
