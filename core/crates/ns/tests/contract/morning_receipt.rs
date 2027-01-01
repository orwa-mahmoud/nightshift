//! `ns morning-receipt` writes the page the shell writes, for every view and the owner's own
//! section list: how the shift ended, time and tokens, items, where review starts, interruptions,
//! decisions, snags, the baseline and what changed, unsupported findings and the next step. How
//! the shift ended names the tools added to a worker's list in this shift.

use std::path::Path;
use std::process::Command;

use crate::support::{compare_writes, native, profile_of_missing_entries, project_args, Fixture};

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
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file("shifts/night/runtime/shift-policy.json", POLICY);
    f.file(
        "shifts/night/runtime/usage/marks.tsv",
        &format!(
            "{T0}\tarm\t\t\t\n{}\t1. One.\t\ttick\t\n{}\t2. Two.\t\tswitch\t\n",
            T0 + 600,
            T0 + 1200
        ),
    );
    f.file(
        "shifts/night/runtime/.ended",
        &format!(
            "shiftId=9f2c40ab77e51d63\nendedAt={}\nhost=claude\n",
            T0 + 1800
        ),
    );
    f.file(
        "shifts/night/runtime/shift-log.md",
        "# Shift Log\n2026-12-11 23:00 · shift started\n2026-12-11 23:10 · revived the session\n\
2026-12-12 00:00 · shift started\n2026-12-12 00:05 · revived the session\n\
2026-12-12 00:06 · revived the session\n2026-12-13 00:06 · revived the session\n\
2026-12-12 00:07 · punch list changed: added 3. Three.\n\
2026-12-12 00:20:11 (UTC+04:00) · usage limit until 01:00\n2026-12-12 00:25 · handover: left at item 2\n",
    );
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking Lot\n\n---\n\n- Keep the export · waiting\n  - Default: CSV\n  - Rollback: drop it\n",
    );
    f.file(
        "shifts/night/inbox/snag-log.md",
        "# Snag Log\n\n---\n\n- flake · seen · ignored, harmless · 2026-12-12\n- open one · evidence · 2026-12-12\n- old · ev · 2026-01-01\n",
    );
    f.file(
        "product/opportunity-map.md",
        "# Map\n\n### Faster start\nStatus: building\nCurrent phase: verify\nNext: ship the cache\n",
    );
    f.file("shifts/night/runtime/evidence/findings.jsonl", LEDGER);
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        "# 1. One\n\nDone.\n",
    );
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
        compare_writes("morning-receipt", name, site, project_args(flags));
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
        project_args(&[]),
    );
    compare_writes(
        "morning-receipt",
        "mr-stopped",
        |f| {
            site(f);
            f.file(
                "shifts/night/runtime/STOP",
                "deadline — the clock ran out\n",
            );
        },
        project_args(&["--view", "owner"]),
    );
    compare_writes("morning-receipt", "mr-out", site, |p| {
        vec![
            "--project".into(),
            p.display().to_string(),
            "--out".into(),
            p.join(".nightshift/shifts/night/receipts/morning-x.md")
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
                "shifts/night/runtime/evidence/findings.jsonl",
                &format!("{LEDGER}not json\n"),
            );
        },
        project_args(&["--view", "owner"]),
    );
    compare_writes(
        "morning-receipt",
        "mr-bare",
        |f| f.file("state-version", "5\n"),
        project_args(&["--view", "owner"]),
    );
}

#[test]
fn the_shift_section_names_the_tools_added_to_a_workers_list_in_this_shift() {
    let f = Fixture::new("mr-tools-added");
    site(&f);
    f.file(
        "shifts/night/runtime/shift-log.md",
        "# Shift Log\n2026-12-11 23:00 · shift started\n\
2026-12-11 23:05 · tools added for a worker on the claude host: Bash, which it cannot run without; rules.json still leaves it out\n\
2026-12-12 00:00 · shift started\n\
2026-12-12 00:05 · tools added for a worker on the claude host: Skill, which it cannot run without; rules.json still leaves it out\n\
2026-12-12 00:06 · tools added for a worker on the claude host: Skill, PowerShell, which it cannot run without; rules.json still leaves them out\n",
    );
    let (out, err, code) =
        crate::competition::ns_with(&f, &["morning-receipt", "--view", "owner"], &[]);
    assert_eq!(code, 0, "{out}{err}");
    let ended = out
        .split("## How it ended\n")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .unwrap_or_default();
    let added: Vec<&str> = ended
        .lines()
        .filter(|l| l.starts_with("- Tools added: "))
        .collect();
    assert_eq!(
        added,
        [
            "- Tools added: Skill for the claude host",
            "- Tools added: Skill, PowerShell for the claude host"
        ],
        "{out}"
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
        compare_writes("morning-receipt", name, site, project_args(flags));
    }
    compare_writes(
        "morning-receipt",
        "mr-absent",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("the state goes"),
        project_args(&[]),
    );
    compare_writes(
        "morning-receipt",
        "mr-missing",
        |_| {},
        |p| vec!["--project".into(), p.join("gone").display().to_string()],
    );
}

#[test]
fn the_page_says_when_the_profile_names_a_report_no_catalog_holds() {
    let f = Fixture::new("mr-profile-gone");
    site(&f);
    profile_of_missing_entries(&f);
    let project = f.project.display().to_string();
    let page = |view: &str| {
        native(
            &f,
            "morning-receipt",
            &["--project", &project, "--view", view],
        )
        .0
    };
    let artifact = page("artifact");
    assert!(
        artifact.contains("- Morning report: the profile names gone-report, "),
        "{artifact}"
    );
    assert!(artifact.contains("\n## How it ended\n"), "{artifact}");
    // A view with sections of its own takes none from the profile, so there is nothing to say.
    assert!(!page("reviewer").contains("gone-report"));
}

/// The lines of the page's list of what is not fixed.
fn not_fixed_on_the_page(f: &Fixture) -> Vec<String> {
    let (out, err, code) =
        crate::competition::ns_with(f, &["morning-receipt", "--view", "owner"], &[]);
    assert_eq!(code, 0, "{out}{err}");
    out.split("## Found but not fixed\n")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn snag(f: &Fixture, name: &str, header: &str, body: &str) {
    f.file(
        &format!("shifts/night/inbox/snags/{name}.md"),
        &format!("---\nkind: snag\n{header}---\n{body}"),
    );
}

#[test]
fn the_list_of_what_is_not_fixed_reads_each_snags_own_record() {
    let f = Fixture::new("mr-snag-files");
    site(&f);
    f.file("shifts/night/inbox/snag-log.md", "# Snag log\n\n---\n");
    let settled = "created: 2026-12-12 01:00\nclosed: 2026-12-12\n";
    snag(
        &f,
        "fixed-aa01",
        &format!("status: fixed\n{settled}"),
        "# A fixed one\n\nSeen twice\n\n**What was done:** fixed in abc1234\n",
    );
    snag(
        &f,
        "bare-aa02",
        &format!("status: fixed\n{settled}"),
        "# A fixed one with no evidence\n\n**What was done:** fixed in abc1234\n",
    );
    snag(
        &f,
        "long-aa03",
        "status: open\ncreated: 2026-12-12 02:00\n",
        "# An open one\n\nSeen · fixed once, and back\n\n**Cause:** not known\n\n- a list\n",
    );
    snag(
        &f,
        "early-aa04",
        "status: open\ncreated: 2026-12-01 02:00\n",
        "# An open one from before the shift went on\n",
    );
    snag(
        &f,
        "kept-aa05",
        &format!("status: accepted-tradeoff\n{settled}"),
        "# A kept one\n\nSlow\n\n**What was done:** accepted-tradeoff: it costs more to change\n",
    );
    assert_eq!(
        not_fixed_on_the_page(&f),
        [
            "- An open one from before the shift went on — open",
            "- A kept one — accepted-tradeoff: it costs more to change",
            "- An open one — open",
        ]
    );
}

#[test]
fn the_plan_room_lists_an_open_snag_whatever_its_evidence_says() {
    let f = Fixture::new("mr-plan-room-snags");
    site(&f);
    f.file("shifts/night/inbox/snag-log.md", "# Snag log\n\n---\n");
    snag(
        &f,
        "open-aa01",
        "status: open\ncreated: 2026-12-12 02:00\n",
        "# The header is lost\n\nThe reply · ignored by the page\n\nMore\n",
    );
    let (out, err, code) = crate::competition::ns_with(&f, &["plan-enter"], &[]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("review snag The header is lost · The reply · ignored by the page\n"),
        "{out}"
    );
}
