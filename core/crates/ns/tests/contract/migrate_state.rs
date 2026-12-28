//! `ns migrate-state` plans and applies the move into the current layout as the shell does: a
//! legacy workspace with links, plain-text paths, settings to rename, drop and retire, an old
//! schema URL, an ignore line, unknown and stray files and a plan record; a destination already
//! holding the same or other content; the refusals for an armed shift, a live watchman and a held
//! lock; several runs; a current workspace; and the usage errors.

use crate::support::{compare_writes_as, project_args, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
const OLD_SCHEMA: &str = "https://raw.githubusercontent.com/orwa-mahmoud/nightshift/main/plugins/nightshift/skills/nightshift/references/nightshift-rules.schema.json";

fn same(t: &str) -> String {
    t.to_owned()
}

/// A workspace written before layouts had version markers.
fn legacy(f: &Fixture) {
    f.file(
        "punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** See [receipt](receipts/01-one.md) and parking-lot.md.\n  - Notes in snag-log.md, and `receipts/01-one.md`.\n```\n[fenced](receipts/01-one.md)\n```\n[ref]: receipts/01-one.md \"title\"\n",
    );
    f.file(
        "parking-lot.md",
        "# Parking lot\n\n- A decision, see [the list](punch-list.md).\n",
    );
    f.file("snag-log.md", "# Snags\n\n- one, see shift-log.md.\n");
    f.file(
        "receipts/01-one.md",
        "# 1. One\n\nBack to [the list](../punch-list.md) and [web](https://example.com/x.md).\n",
    );
    f.file("receipts/README.md", "# Receipts\n\n- [1](01-one.md)\n");
    f.file("shift-log.md", "- 2026 · shift started\n");
    f.file("usage-abc/readings.jsonl", "{}\n");
    f.file("work-orders.md", "# Work orders\n");
    f.file(".gitignore", "run/\n");
    f.file("notes.txt", "mine\n");
    f.file("receipt-item.md", "template copy\n");
    let rules = TEMPLATE
        .replacen("\"receipts\": {", "\"report\": {", 1)
        .replacen(
            "\"$schema\": \"",
            &format!("\"$schema\": \"{OLD_SCHEMA}\", \"x-was\": \""),
            1,
        );
    f.file("rules.json", &rules);
    f.file(
        "shift-policy.json",
        "{\"report\": {\"enabled\": true, \"legacyItemReceipts\": true}, \"receipts\": {\"legacyItemReceipts\": true, \"enabled\": true}}\n",
    );
}

/// `migrate-state` with `rest`, checked against the shell's answer recorded as `name`.
fn migrate(name: &str, build: impl Fn(&Fixture), rest: &'static [&'static str]) {
    compare_writes_as("migrate-state", name, build, project_args(rest), &same);
}

#[test]
fn migrate_state_plans_and_applies_as_the_shell_does() {
    for rest in [&[][..], &["--apply"][..]] {
        migrate("ms-legacy", legacy, rest);
    }
    let same_there = |f: &Fixture| {
        legacy(f);
        f.file("inbox/snag-log.md", "# Snags\n\n- one, see shift-log.md.\n");
    };
    migrate("ms-same", same_there, &["--apply"]);
    let conflict = |f: &Fixture| {
        legacy(f);
        f.file("inbox/snag-log.md", "# Snags\n\n- another\n");
        f.file(
            "shift-policy.json",
            "{\"report\": {\"enabled\": true}, \"receipts\": {\"enabled\": false}}\n",
        );
    };
    migrate("ms-conflict", conflict, &["--apply"]);
    let empty_dir = |f: &Fixture| {
        legacy(f);
        std::fs::create_dir_all(f.project.join(".nightshift/run/evidence")).expect("a folder");
        std::fs::create_dir_all(f.project.join(".nightshift/evidence")).expect("a folder");
    };
    migrate("ms-empty", empty_dir, &[]);
    let staged = |f: &Fixture| {
        f.file("state-version", "2\n");
        f.file("run/shift-log.md", "- 2026 · shift started\n");
        f.file(
            "staging/records/p.md",
            "# p\n\n- started · 2026-12-12 · run night\n",
        );
        f.file("inbox/parking-lot.md", "# Parking lot\n");
    };
    migrate("ms-v2", staged, &[]);
    migrate("ms-v2-apply", staged, &["--apply"]);
    let record = |f: &Fixture| {
        let list = "# Punch List — p\n";
        let at = nightshift_application::planning::plan_record::revision(list);
        f.file("state-version", "2\n");
        f.file(
            "staging/records/p.md",
            &format!("# p\n\n- started · 2026-12-12 · revision {at} · run night\n"),
        );
        f.file("runs/night/punch-list.md", list);
        f.file(
            "runs/night/README.md",
            "# night\n\n- [plan record](../../staging/records/p.md)\n",
        );
    };
    for rest in [&[][..], &["--apply"][..]] {
        migrate("ms-record", record, rest);
    }
    let current = |f: &Fixture| {
        f.file("state-version", "3\n");
        f.file("runs/night/punch-list.md", "# Punch List — night\n");
    };
    migrate("ms-current", current, &[]);
    let several = |f: &Fixture| {
        f.file("state-version", "2\n");
        f.file("runs/a/punch-list.md", "# a\n");
        f.file("runs/b/punch-list.md", "# b\n");
        f.file("run/shift-log.md", "- x\n");
    };
    migrate("ms-several", several, &[]);
}

#[test]
fn migrate_state_refuses_as_the_shell_refuses() {
    let armed = |f: &Fixture| {
        legacy(f);
        f.file(".shift-armed", "");
        f.file(".lock.d/owner", "1\n");
        f.file(".watchman", &format!("{}\n", std::process::id()));
    };
    migrate("ms-armed", armed, &["--apply"]);
    compare_writes_as(
        "migrate-state",
        "ms-absent",
        |f| std::fs::remove_dir_all(f.project.join(".nightshift")).expect("removed"),
        project_args(&[]),
        &same,
    );
    compare_writes_as(
        "migrate-state",
        "ms-future",
        |f| f.file("state-version", "9\n"),
        project_args(&[]),
        &same,
    );
    compare_writes_as(
        "migrate-state",
        "ms-malformed",
        |f| f.file("state-version", "two\n"),
        project_args(&[]),
        &same,
    );
    compare_writes_as(
        "migrate-state",
        "ms-bad-link",
        |f| f.file(".nightshift-link", "relative\n"),
        project_args(&[]),
        &same,
    );
    for (name, rest) in [("ms-bogus", &["--bogus"][..]), ("ms-help", &["--help"][..])] {
        compare_writes_as("migrate-state", name, legacy, project_args(rest), &same);
    }
    compare_writes_as(
        "migrate-state",
        "ms-no-value",
        legacy,
        |_| vec!["--project".into()],
        &same,
    );
}

#[test]
fn a_stopped_shift_moves_with_its_deadline_and_one_at_work_does_not() {
    let f = Fixture::new("ms-stopped");
    f.file("state-version", "3\n");
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.**\n",
    );
    f.file("runs/night/run/.shift-armed", "");
    f.file("runs/night/run/deadline", "4102444800\n");
    let site = nightshift_application::project::site::Site::open(&f.project, None)
        .expect("the site opens");
    let refused = || {
        nightshift_application::record::migrate::plan(&site)
            .expect("a plan")
            .records
            .iter()
            .any(|r| matches!(r, nightshift_domain::migrate::Record::Refuse(_)))
    };
    assert!(refused(), "the shift is started");
    let order = site.path("stop").expect("a stop-work order has a place");
    std::fs::write(order, "stopped by owner\n").expect("written");
    assert!(!refused(), "a stopped shift goes on from its new place");
}
