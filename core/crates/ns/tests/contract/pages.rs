//! `ns pages` answers and writes as `runtime/pages.sh` does: the history table and its links from
//! filed indexes, each run's receipts index, run page and parking lot, and the project's
//! decisions index; and the same refusals for a bad call.

use crate::support::{compare, compare_writes, Fixture};

const HISTORY: &str = "# History\n\nEvery filed shift.\n\n## 2026-12-01 — First shift\n\nduration: 2h 10m on 2026-12-01\nusage: 1.2M tokens\noutcome: 3 of 3 done\nending: finished\n\n## 2026-12-03 — Second | shift\n\noutcome: 1 of 2 done\n\n## Condensed history\n\nOlder shifts.\n";

fn site(f: &Fixture) {
    f.file("state-version", "5\n");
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

#[test]
fn a_plan_edited_by_hand_gets_its_files_names_and_links_in_order() {
    let f = Fixture::new("pages-by-hand");
    f.file("state-version", "5\n");
    f.file(
        "plans/night/punch-list.md",
        "# Punch List — Night\n\n## Items\n\n- [ ] **1. Dig.** <!-- id: aa11 -->\n- [ ] **2. Fill.** <!-- id: bb22 -->\n- [ ] **3. Rake.** <!-- id: cc33 -->\n",
    );
    let plan = f.project.join(".nightshift/plans/night");
    let items = plan.join("items");
    // One item goes, one gets another title, and a new one stands before the last.
    std::fs::remove_file(items.join("01-dig-aa11.md")).expect("the item goes");
    let fill = std::fs::read_to_string(items.join("02-fill-bb22.md")).expect("the item");
    std::fs::write(
        items.join("02-fill-bb22.md"),
        fill.replace("# 2. Fill.", "# 2. Fill the hole."),
    )
    .expect("its title");
    std::fs::write(
        items.join("02-plant.md"),
        "# Plant a tree.\n\n- [ ] Done\n\n- Verify: it stands.\n",
    )
    .expect("a new item");
    std::fs::write(
        plan.join("discussion.md"),
        "See [the hole](items/02-fill-bb22.md).\n",
    )
    .expect("a page that links to an item");
    let done = std::process::Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(["pages", "--project"])
        .arg(&f.project)
        .output()
        .expect("ns runs");
    assert!(done.status.success(), "{done:?}");
    let mut names: Vec<String> = std::fs::read_dir(&items)
        .expect("the items")
        .map(|e| {
            e.expect("an item")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "01-fill-the-hole-bb22.md",
            "02-plant-a-tree.md",
            "03-rake-cc33.md"
        ]
    );
    let text = |rel: &str| std::fs::read_to_string(plan.join(rel)).expect("the page");
    let home = text("README.md");
    let places: Vec<Option<usize>> = names.iter().map(|n| home.find(n.as_str())).collect();
    assert!(
        places.iter().all(Option::is_some) && places.is_sorted(),
        "{home}"
    );
    assert!(!home.contains("dig"), "{home}");
    let new = text("items/02-plant-a-tree.md");
    assert!(new.contains("(01-fill-the-hole-bb22.md)"), "{new}");
    assert!(new.contains("(03-rake-cc33.md)"), "{new}");
    assert!(new.ends_with("- Verify: it stands.\n"), "{new}");
    assert_eq!(
        text("discussion.md"),
        "See [the hole](items/01-fill-the-hole-bb22.md).\n"
    );
}

/// An item pasted into a file as its line in one list takes the shape of an item's file, and a file
/// that holds no box is named, with every other item left as it was.
#[test]
fn a_pasted_item_takes_the_shape_of_a_file_and_one_without_a_box_is_named() {
    let f = Fixture::new("pages-pasted");
    f.file("state-version", "5\n");
    f.file(
        "plans/night/punch-list.md",
        "# Punch List — Night\n\n## Items\n\n- [ ] **1. Dig.** <!-- id: aa11 -->\n",
    );
    let items = f.project.join(".nightshift/plans/night/items");
    std::fs::write(
        items.join("02-plant.md"),
        "- [ ] **2. Plant a tree.** <!-- id: bb22 -->\n  - Verify: it stands.\n",
    )
    .expect("a pasted item");
    let pages = || {
        std::process::Command::new(env!("CARGO_BIN_EXE_ns"))
            .args(["pages", "--project"])
            .arg(&f.project)
            .output()
            .expect("ns runs")
    };
    let done = pages();
    assert!(done.status.success(), "{done:?}");
    let shaped = std::fs::read_to_string(items.join("02-plant-a-tree-bb22.md")).expect("the item");
    assert!(shaped.starts_with("# 2. Plant a tree.\n"), "{shaped}");
    assert!(
        shaped.contains("\n- [ ] Done <!-- id: bb22 -->\n"),
        "{shaped}"
    );
    assert!(shaped.contains("\n- Verify: it stands.\n"), "{shaped}");

    std::fs::write(items.join("03-note.md"), "Water it daily.\n").expect("a file with no box");
    let refused = pages();
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(said.contains("03-note.md"), "{said}");
    assert_eq!(
        std::fs::read_to_string(items.join("02-plant-a-tree-bb22.md")).expect("the item"),
        shaped
    );
    assert_eq!(
        std::fs::read_to_string(items.join("03-note.md")).expect("the note"),
        "Water it daily.\n"
    );
}

/// A filed shift whose item was closed as already done is shown that way on its home page.
#[test]
fn a_filed_home_page_shows_an_item_closed_as_already_done() {
    filed_closed_shown("pages-filed-closed", false);
}

/// The same, on a shift filed while the list was one file.
#[test]
fn a_filed_one_file_home_page_shows_an_item_closed_as_already_done() {
    filed_closed_shown("pages-filed-closed-one", true);
}

fn filed_closed_shown(name: &str, one_file: bool) {
    let f = Fixture::new(name);
    let version = if one_file { "4\n" } else { "5\n" };
    f.file("state-version", version);
    f.file(
        "archive/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n  - Closed as already done on 2026-12-12\n",
    );
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    let row = if one_file {
        "| 1. One. | open |  |"
    } else {
        "| [1. One.](items/01-one-aa11.md) | open |  |"
    };
    f.file(
        "archive/night/README.md",
        &format!(
            "# night\n\n- Items: 0 done, 1 total\n\n## Items\n\n| Item | State | Receipt |\n| --- | --- | --- |\n{row}\n"
        ),
    );
    let done = std::process::Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(["pages", "--project"])
        .arg(&f.project)
        .output()
        .expect("ns runs");
    assert!(done.status.success(), "{done:?}");
    let page = std::fs::read_to_string(f.project.join(".nightshift/archive/night/README.md"))
        .expect("the page");
    let row = page
        .lines()
        .find(|line| line.contains("aa11") || line.contains("1. One"))
        .unwrap_or_else(|| panic!("the item is on the page:\n{page}"));
    assert!(row.contains("already done"), "{page}");
    assert!(!row.contains("| open |"), "{page}");
}

/// The receipts index of a filed shift follows the shift's list: only the state of an item changes.
#[test]
fn a_filed_receipts_index_shows_an_item_closed_as_already_done() {
    let f = Fixture::new("pages-filed-index");
    f.file("state-version", "5\n");
    f.file(
        "archive/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n- [ ] **2. Parse A | B.** <!-- id: bb22 -->\n  - Closed as already done on 2026-12-12\n",
    );
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    f.file("archive/night/receipts/01-one-aa11.md", "# 1. One.\n");
    f.file(
        "archive/night/receipts/02-parse-a-b-bb22.md",
        "# 2. Parse A | B.\n",
    );
    let index = "# Receipts — 2026-12-12\n\n[All shifts](../../history-index.md)\n\n| Item | State | Agent | **Usage** | **Time** | Receipt |\n| --- | --- | --- | --- | --- | --- |\n| 1. One. | ticked | — | **—** | **5m 0s working** | [./01-one-aa11.md](./01-one-aa11.md) |\n| 2. Parse A \\| B. | open | — | **—** | **—** | [./02-parse-a-b-bb22.md](./02-parse-a-b-bb22.md) |\n| **Totals** |  |  | **—** | **5m 0s working** |  |\n\nTook 5m 0s.\n";
    f.file("archive/night/receipts/README.md", index);
    let done = std::process::Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(["pages", "--project"])
        .arg(&f.project)
        .output()
        .expect("ns runs");
    assert!(done.status.success(), "{done:?}");
    let page = std::fs::read_to_string(
        f.project
            .join(".nightshift/archive/night/receipts/README.md"),
    )
    .expect("the index");
    assert_eq!(page, index.replace("| open |", "| already done |"));
}

/// A layout-4 home page keeps a `|` in an item's title when the state is patched.
#[test]
fn a_filed_one_file_home_page_keeps_a_pipe_in_an_item_title() {
    let f = Fixture::new("pages-filed-closed-pipe");
    f.file("state-version", "4\n");
    f.file(
        "archive/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. Parse A | B.** <!-- id: aa11 -->\n  - Closed as already done on 2026-12-12\n",
    );
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    f.file(
        "archive/night/README.md",
        "# night\n\n- Items: 0 done, 1 total\n\n## Items\n\n| Item | State | Receipt |\n| --- | --- | --- |\n| 1. Parse A \\| B. | open |  |\n",
    );
    let done = std::process::Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(["pages", "--project"])
        .arg(&f.project)
        .output()
        .expect("ns runs");
    assert!(done.status.success(), "{done:?}");
    let page = std::fs::read_to_string(f.project.join(".nightshift/archive/night/README.md"))
        .expect("the page");
    let row = page
        .lines()
        .find(|line| line.contains("Parse A"))
        .unwrap_or_else(|| panic!("the item is on the page:\n{page}"));
    assert!(row.contains("Parse A \\| B"), "{page}");
    assert!(row.contains("already done"), "{page}");
    assert!(!row.contains("| open |"), "{page}");
}
