//! The decisions and notice tables come out as decisions-table.awk writes them, on real
//! workspaces: the project page over runs, archive and inbox, and each run's page.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_infra::decisions_table::{paths, rows, Page, Table};

fn shell(root: &Path, under: &[&str], page: &str, mode: &str) -> (String, String) {
    let program = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/decisions-table.awk");
    let found = Command::new("bash")
        .arg("-c")
        .arg("cd \"$1\" && shift && find \"$@\" -type f \\( -path '*receipts/*-????.md' -o -path '*inbox/decisions/*.md' -o -name parking-lot.md \\) 2>/dev/null | LC_ALL=C sort")
        .arg("bash")
        .arg(root)
        .args(under)
        .output()
        .expect("find runs");
    let list = String::from_utf8_lossy(&found.stdout).into_owned();
    let mut child = Command::new("awk")
        .args([
            "-v",
            &format!("page={page}"),
            "-v",
            &format!("mode={mode}"),
            "-f",
        ])
        .arg(program)
        .current_dir(root)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("awk runs");
    {
        use std::io::Write as _;
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(list.as_bytes())
            .expect("the list is written");
    }
    let out = child.wait_with_output().expect("awk finishes");
    (list, String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn decision_tables_match_the_shell() {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    for workspace in [
        "Developer/oss/nightshift",
        "Developer/sample",
        "Developer/oss/adapttable",
    ] {
        let ns = home.join(workspace).join(".nightshift");
        if !ns.is_dir() {
            continue;
        }
        let mut cases: Vec<(PathBuf, Vec<&str>, Page, &str)> = vec![(
            ns.clone(),
            vec!["runs", "archive", "inbox"],
            Page::Project,
            "project",
        )];
        if let Ok(runs) = std::fs::read_dir(ns.join("runs")) {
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
                let actual: String = rows(root, &found, *page, table)
                    .iter()
                    .fold(String::new(), |out, r| out + r + "\n");
                assert_eq!(actual, expected, "the {mode} table of {}", root.display());
            }
        }
    }
}
