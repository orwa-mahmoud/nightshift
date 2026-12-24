//! The receipts index of every run on the developer's laptop, rewritten by each side on its own
//! copy of the workspace's state: the page, the timeline, the database diagrams and each receipt's
//! navigation line come out the same.

use std::path::Path;
use std::process::Command;

use nightshift_infra::receipts_index::write_index;
use nightshift_infra::site::Site;

fn copy_state(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the copy folder");
    crate::support::copy_tree(from, &to.join(".nightshift"), &|rel| {
        rel.components().any(|c| {
            ["worktrees", "archive", ".git", "staging"]
                .contains(&c.as_os_str().to_string_lossy().as_ref())
        })
    });
}

fn receipts(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "md" || e == "svg") {
                let rel = path
                    .strip_prefix(dir)
                    .expect("inside")
                    .display()
                    .to_string();
                out.push((
                    rel,
                    String::from_utf8_lossy(&std::fs::read(&path).unwrap_or_default()).into_owned(),
                ));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn receipt_indexes_match_the_shell() {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let temp = std::env::temp_dir().join(format!("ns-receipts-index-{}", std::process::id()));
    for (n, ws) in crate::support::sample_workspaces().iter().enumerate() {
        let label = ws.display();
        let state = ws.join(".nightshift");
        let Ok(runs) = std::fs::read_dir(state.join("shifts")) else {
            continue;
        };
        let (theirs, ours) = (
            temp.join(format!("{n}-shell")),
            temp.join(format!("{n}-native")),
        );
        copy_state(&state, &theirs);
        copy_state(&state, &ours);
        let mut runs: Vec<String> = runs
            .filter_map(Result::ok)
            .filter(|r| r.path().join("punch-list.md").is_file())
            .map(|r| r.file_name().to_string_lossy().into_owned())
            .collect();
        runs.sort();
        for run in runs {
            let status = {
                let mut command = Command::new("bash");
                command
                    .arg("-c")
                    .arg(format!(
                        ". '{}'; ns_receipts_write_index \"$1\"",
                        lib.display()
                    ))
                    .arg("bash")
                    .arg(&theirs)
                    .env("NIGHTSHIFT_SHIFT", &run);
                crate::recorded::shell(&mut command)
            };
            let site = Site::open(&ours, Some(run.clone())).expect("the site opens");
            let native = write_index(&site, false);
            assert_eq!(
                native.is_ok(),
                status.success(),
                "{label} {run}: {native:?}"
            );
            let dir = |root: &Path| root.join(".nightshift/shifts").join(&run).join("receipts");
            let (a, b) = (receipts(&dir(&ours)), receipts(&dir(&theirs)));
            assert!(
                b.iter().any(|(p, _)| p == "README.md"),
                "the shell wrote {label} {run}'s index"
            );
            for ((pa, ta), (pb, tb)) in a.iter().zip(&b) {
                assert_eq!(pa, pb, "{label} {run}");
                assert_eq!(ta, tb, "{label} {run}: {pa}");
            }
            assert_eq!(a.len(), b.len(), "{label} {run}");
            let page = |root: &Path| {
                std::fs::read_to_string(
                    root.join(".nightshift/shifts").join(&run).join("README.md"),
                )
                .ok()
            };
            assert_eq!(page(&ours), page(&theirs), "{label} {run} run page");
        }
    }
    crate::support::clean(&temp);
}

const FACTS_ONE: &str = "| Database | Table | Change | Column | Type | Detail | References |\n| --- | --- | --- | --- | --- | --- | --- |\n\
| app | users | new | | | | |\n| app | users | added | id | uuid | primary key | |\n| app | users | added | email | text | unique, a very long detail that will not fit in the box | |\n\
| app | orders | changed | | | | |\n| app | orders | added | user_id | uuid | | users.id |\n| app | orders | removed | legacy_flag | bool | | |\n| app | orders | renamed from total | amount | numeric | | |\n\
| app | audit | | | | | |\n| app | audit | kept | at | timestamptz | | |\n| app | sessions | renamed from logins | | | | |\n| app | logins | | user_id | uuid | | users.id |\n\
| reports | daily | new | | | | |\n| reports | daily | added | day | date | | |\n";

const FACTS_TWO: &str = "| Database | Table | Change | Column | Type | Detail | References |\n|:---|---|---|---|---|---|---|\n\
| app | users | changed | email | citext | case-insensitive | |\n| app | orders | removed | | | | |\n| app | scratch | new | | | | |\n| app | scratch | removed | | | | |\n| | notes | new | | | | |\n| | notes | added | body | text | | orders |\n";

#[test]
fn database_diagrams_match_the_shell() {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib");
    let temp = std::env::temp_dir().join(format!("ns-database-{}", std::process::id()));
    std::fs::create_dir_all(&temp).expect("the temp folder");
    let awk_rows = |item: &str, text: &str| {
        let file = temp.join(format!("{item}.md"));
        std::fs::write(&file, text).expect("the facts");
        let out = {
            let mut command = Command::new("awk");
            command
                .env("LC_ALL", "C")
                .args(["-v", &format!("item={item}"), "-f"])
                .arg(lib.join("state-receipts-database-rows.awk"))
                .arg(&file);
            crate::recorded::shell(&mut command)
        };
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let awk_svg = |rows: &str, net: &str| {
        let file = temp.join("rows.tsv");
        std::fs::write(&file, rows).expect("the rows");
        let out = {
            let mut command = Command::new("awk");
            command
                .env("LC_ALL", "C")
                .args(["-v", &format!("net={net}"), "-f"])
                .arg(lib.join("state-receipts-database.awk"))
                .arg(&file);
            crate::recorded::shell(&mut command)
        };
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let mut all = Vec::new();
    let mut all_text = String::new();
    for (item, facts) in [("1", FACTS_ONE), ("2", FACTS_TWO)] {
        let rows = nightshift_domain::database::rows(item, facts);
        let text: String = rows.iter().map(|r| r.join("\t") + "\n").collect();
        assert_eq!(text, awk_rows(item, facts), "rows of item {item}");
        assert_eq!(
            nightshift_domain::database::diagram(&rows, false).unwrap_or_default(),
            awk_svg(&text, "0"),
            "item {item}"
        );
        all.extend(rows);
        all_text.push_str(&text);
    }
    assert_eq!(
        nightshift_domain::database::diagram(&all, true).unwrap_or_default(),
        awk_svg(&all_text, "1"),
        "the shift"
    );
    crate::support::clean(&temp);
}

#[test]
fn a_damaged_receipt_stays_as_it_is_and_the_others_are_indexed() {
    let f = crate::support::Fixture::new("receipts-damaged");
    f.file("state-version", "4\n");
    f.file("shifts/night/punch-list.md", "# Punch List — Night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n- [x] **2. Two.** <!-- id: bb22 -->\n");
    f.file(
        "shifts/night/receipts/02-two-bb22.md",
        "# 2. Two\n\nDone.\n",
    );
    f.file("shifts/night/receipts/01-one-aa11.md", "");
    let dir = f.project.join(".nightshift/shifts/night/receipts");
    let damaged = b"# 1. One\n\nIt said caf\xe9.\n";
    std::fs::write(dir.join("01-one-aa11.md"), damaged).expect("the damaged receipt");
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    write_index(&site, false).expect("the index is written");
    let index = std::fs::read_to_string(dir.join("README.md")).expect("the index");
    assert!(index.contains("01-one-aa11.md"), "{index}");
    let two = std::fs::read_to_string(dir.join("02-two-bb22.md")).expect("the second receipt");
    assert!(two.contains("nightshift:nav"), "{two}");
    let one = std::fs::read(dir.join("01-one-aa11.md")).expect("the first receipt");
    assert_eq!(one, damaged);
}
