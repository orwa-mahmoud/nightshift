//! `ns pages` answers and writes as `runtime/pages.sh` does: the history table and its links from
//! filed indexes, each run's receipts index, run page and parking lot, and the project's
//! decisions index; and the same refusals for a bad call.

use crate::support::{compare, compare_writes, Fixture};

const HISTORY: &str = "# History\n\nEvery filed shift.\n\n## 2026-12-01 — First shift\n\nduration: 2h 10m on 2026-12-01\nusage: 1.2M tokens\noutcome: 3 of 3 done\nending: finished\n\n## 2026-12-03 — Second | shift\n\noutcome: 1 of 2 done\n\n## Condensed history\n\nOlder shifts.\n";

fn site(f: &Fixture) {
    f.file("state-version", "4\n");
    f.file("archive/history-index.md", HISTORY);
    f.file(
        "archive/2026-12-01/receipts/README.md",
        "# Receipts — 2026-12-01\n\n| Item |\n",
    );
    f.file(
        "archive/2026-12-03/receipts/README.md",
        "# Receipts — 2026-12-03\n\n[All shifts](../../history-index.md)\n",
    );
    f.file("shifts/a/punch-list.md", "# Punch List — Alpha\n\nDate: 2026-12-10\n\n## Items\n\n- [x] **1. First thing.** <!-- id: aa11 -->\n- [ ] **2. Second thing.** <!-- id: bb22 -->\n");
    f.file("shifts/a/receipts/01-first-thing-aa11.md", "# 1. First thing\n\nDone it.\n\n<!-- usage -->\n**Tokens:** unavailable\n<!-- /usage -->\n");
    f.file("shifts/a/runtime/item-sessions/01-first-thing-aa11.md.tsv", "s-1 1797000000 1797000600 600 120 30 ticked cw=- cr=- rea=- paused=0 host=claude/claude-opus-5-5 effort=high\n");
    f.file(
        "shifts/a/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\nA note someone left.\n",
    );
    f.file("shifts/a/inbox/decisions/which-db-qq11.md", "---\nstatus: open\nitem: bb22\ncreated: 2026-12-10 09:00:00 +0400\n---\n# Which database?\n\nPostgres or SQLite.\n");
    f.file("shifts/b/punch-list.md", "# Punch List — Beta\n\nDate: 2026-12-11\n\n## Items\n\n- [ ] **1. Only.** <!-- id: cc33 -->\n");
    f.file("inbox/decisions/carried-zz99.md", "---\nstatus: approved\nby: owner\ncreated: 2026-12-02 10:00:00 +0400\nanswered: 2026-12-04 11:00:00 +0400\n---\n# A carried choice\n");
}

#[test]
fn pages_are_rebuilt_as_the_shell_rebuilds_them() {
    compare_writes("pages", "pages", site, |p| {
        vec!["--project".into(), p.display().to_string()]
    });
}

#[test]
fn bad_calls_are_refused_as_the_shell_refuses_them() {
    let f = Fixture::new("pages-refused");
    site(&f);
    let project = f.project.display().to_string();
    for args in [vec!["--project"], vec!["--bogus"], vec!["--help"]] {
        compare("pages", &f, None, &args);
    }
    f.file(
        "rules.json",
        "{\"archive\": {\"root\": \"shifts/a/receipts\"}}\n",
    );
    compare("pages", &f, None, &["--project", &project]);
}

#[test]
fn the_shell_fixture_really_rebuilds_pages() {
    let f = Fixture::new("pages-check");
    site(&f);
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/runtime/pages.sh");
    let status = {
        let mut command = std::process::Command::new("bash");
        command.arg(script).arg("--project").arg(&f.project);
        crate::recorded::shell(&mut command)
    };
    assert!(status.success());
    let read = |rel: &str| {
        std::fs::read_to_string(f.project.join(".nightshift").join(rel)).unwrap_or_default()
    };
    assert!(read("archive/history-index.md").contains("<!-- nightshift:history -->"));
    assert!(read("archive/2026-12-01/receipts/README.md")
        .contains("[All shifts](../../history-index.md)"));
    assert!(read("shifts/a/receipts/README.md").starts_with("# Receipts — 2026-12-10"));
    assert!(
        read("shifts/a/README.md").contains("Which database?"),
        "{}\n--- cache:\n{}",
        read("shifts/a/README.md"),
        read("shifts/a/runtime/.parking-entries")
    );
    assert!(read("shifts/a/inbox/parking-lot.md").contains("| Decision |"));
    assert!(read("decisions.md").contains("A carried choice"));
}
