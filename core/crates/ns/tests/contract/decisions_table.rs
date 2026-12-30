//! The decisions and notice tables come out as decisions-table.awk writes them, on real
//! workspaces: the project page over runs, archive and inbox, and each run's page.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_application::record::decisions_table::{paths, rows, Page, Table};
use nightshift_application::rules::labels::Labels;

fn shell(root: &Path, under: &[&str], page: &str, mode: &str) -> (String, String) {
    let program = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/decisions-table.awk");
    let found = {
        let mut command = Command::new("bash");
        command
        .arg("-c")
        .arg("cd \"$1\" && shift && find \"$@\" -type f \\( -path '*receipts/*-????.md' -o -path '*inbox/decisions/*.md' -o -name parking-lot.md \\) 2>/dev/null | LC_ALL=C sort")
        .arg("bash")
        .arg(root)
        .args(under)
        ;
        crate::recorded::shell(&mut command)
    };
    let list = String::from_utf8_lossy(&found.stdout).into_owned();
    let mut command = Command::new("awk");
    command
        .args([
            "-v",
            &format!("page={page}"),
            "-v",
            &format!("mode={mode}"),
            "-f",
        ])
        .arg(program)
        .current_dir(root)
        .env("LC_ALL", "C");
    let out = crate::recorded::shell(&mut command);
    (list, out.stdout_text())
}

#[test]
fn decision_tables_match_the_shell() {
    for workspace in crate::support::sample_workspaces() {
        let ns = workspace.join(".nightshift");
        if !ns.is_dir() {
            continue;
        }
        let mut cases: Vec<(PathBuf, Vec<&str>, Page, &str)> = vec![(
            ns.clone(),
            vec!["shifts", "archive", "inbox"],
            Page::Project,
            "project",
        )];
        if let Ok(runs) = std::fs::read_dir(ns.join("shifts")) {
            for run in runs.filter_map(Result::ok).filter(|r| r.path().is_dir()) {
                cases.push((
                    run.path(),
                    vec!["receipts", "inbox/decisions"],
                    Page::Run,
                    "run",
                ));
            }
        }
        for (root, under, page, page_name) in &cases {
            for (table, mode) in [(Table::Decisions, "decision"), (Table::Notices, "notice")] {
                let (list, expected) = shell(root, under, page_name, mode);
                let found = paths(root, under);
                assert_eq!(
                    found.join("\n") + if found.is_empty() { "" } else { "\n" },
                    list,
                    "the paths under {}",
                    root.display()
                );
                let actual: String = rows(root, &found, *page, table, &Labels::default())
                    .lines
                    .iter()
                    .fold(String::new(), |out, r| out + r + "\n");
                assert_eq!(actual, expected, "the {mode} table of {}", root.display());
            }
        }
    }
}

#[test]
fn a_status_typed_by_hand_shows_as_what_it_means() {
    let f = crate::support::Fixture::new("table-typed-status");
    f.file(
        "inbox/decisions/colour.md",
        "\u{feff}---\nstatus:open\nitem:3\n---\n# Which colour\n\nRed or blue?\n",
    );
    let root = f.project.join(".nightshift");
    let table = |table| {
        let found = paths(&root, &["inbox"]);
        rows(&root, &found, Page::Project, table, &Labels::default())
    };
    let shown = table(Table::Decisions);
    assert_eq!(shown.open, ["inbox/decisions/colour.md"]);
    assert!(shown.lines[0].contains("| open | 3 |"), "{:?}", shown.lines);
}

/// A question the owner has to answer is never hidden by one damaged character in its file.
#[test]
fn a_decision_with_a_damaged_byte_is_still_listed() {
    let f = crate::support::Fixture::new("table-damaged-decision");
    f.file("inbox/decisions/cafe.md", "");
    let root = f.project.join(".nightshift");
    std::fs::write(
        root.join("inbox/decisions/cafe.md"),
        b"---\nstatus: open\nitem: 3\n---\n# Which menu\n\nThe caf\xe9 one?\n",
    )
    .expect("the damaged decision");
    let shown = rows(
        &root,
        &paths(&root, &["inbox"]),
        Page::Project,
        Table::Decisions,
        &Labels::default(),
    );
    assert_eq!(shown.open, ["inbox/decisions/cafe.md"]);
    assert!(shown.lines[0].contains("Which menu"), "{:?}", shown.lines);
}
