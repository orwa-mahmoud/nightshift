//! Every real run's overview page, and the parking-entries cache it reads, written by each side on
//! its own copy of the workspace's state, come out the same.

use std::path::Path;
use std::process::Command;

use nightshift_application::project::site::Site;
use nightshift_application::shift::shift_page::write_page;

fn copy_state(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the copy folder");
    crate::support::copy_tree(from, &to.join(".nightshift"), &|rel| {
        rel.components().any(|c| {
            ["worktrees", "archive", ".git"].contains(&c.as_os_str().to_string_lossy().as_ref())
        })
    });
}

fn read(path: &Path) -> Option<String> {
    std::fs::read(path)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

#[test]
fn shift_pages_match_the_shell() {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let temp = std::env::temp_dir().join(format!("ns-run-page-{}", std::process::id()));
    let (mut compared, mut written) = (0, 0);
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
            .filter(|r| r.path().is_dir())
            .map(|r| r.file_name().to_string_lossy().into_owned())
            .collect();
        runs.sort();
        for run in runs {
            let status = {
                let mut command = Command::new("bash");
                command
                    .arg("-c")
                    .arg(format!(". '{}'; ns_run_page_write \"$1\"", lib.display()))
                    .arg("bash")
                    .arg(theirs.join(".nightshift"))
                    .env("NIGHTSHIFT_SHIFT", &run);
                crate::recorded::shell(&mut command)
            };
            let site = Site::open(&ours, Some(run.clone())).expect("the site opens");
            assert_eq!(write_page(&site).is_ok(), status.success(), "{label} {run}");
            for rel in ["README.md", "runtime/.parking-entries"] {
                let path = |root: &Path| root.join(".nightshift/shifts").join(&run).join(rel);
                assert_eq!(
                    read(&path(&ours)),
                    read(&path(&theirs)),
                    "{label} {run} {rel}"
                );
            }
            compared += 1;
            written += usize::from(
                read(
                    &theirs
                        .join(".nightshift/shifts")
                        .join(&run)
                        .join("README.md"),
                )
                .is_some_and(|t| t.contains("- State: ")),
            );
        }
    }
    assert!(
        compared > 0 && written > 0,
        "runs compared {compared}, pages written {written}"
    );
    crate::support::clean(&temp);
}

/// Every relative link of the page `at` that names no file.
fn broken_links(at: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(at).expect("the page reads");
    nightshift_domain::archive::relative_links(&text)
        .into_iter()
        .filter(|link| {
            let file = link.split('#').next().unwrap_or(link);
            !at.parent().expect("a folder").join(file).exists()
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn an_open_decisions_links_open_from_the_shifts_page_live_and_filed() {
    let f = crate::support::Fixture::new("page-decision-links");
    f.file("state-version", "5\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("shifts/night/receipts/01-one-aa11.md", "# 1. One.\n");
    f.file("inbox/snag-log.md", "# Snag Log\n\n---\n");
    f.file(
        "shifts/night/inbox/decisions/2026-12-19-which-pump-d1p1.md",
        "---\nkind: decision\nshift: night\nitem: aa11\nstatus: open\ncreated: 2026-12-19 02:00\n---\n# Which pump, as [the list](../../contract.md) and [the log](../../../../inbox/snag-log.md) ask?\n\n- Default: the small one, see [its receipt](../../receipts/01-one-aa11.md).\n",
    );
    f.file(
        "shifts/night/runtime/.ended",
        "shiftId=0123456789abcdef\nendedAt=1766100000\n",
    );
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    write_page(&site).expect("the page is written");
    let page = f.project.join(".nightshift/shifts/night/README.md");
    let text = read(&page).expect("the page");
    assert!(
        text.contains("Which pump") && text.contains("snag-log.md"),
        "{text}"
    );
    assert_eq!(broken_links(&page), Vec::<String>::new(), "{text}");

    let mut file = Command::new(env!("CARGO_BIN_EXE_ns"));
    file.args(["archive-receipts", "--shift", "night", "--carry-forward"])
        .current_dir(&f.project)
        .env("HOME", f.project.join(".home"));
    let (out, err, code) = crate::support::execute(file, Some(b""));
    assert_eq!(code, 0, "{out}{err}");
    let filed = f.project.join(".nightshift/archive/night/README.md");
    let text = read(&filed).expect("the filed page");
    assert_eq!(broken_links(&filed), Vec::<String>::new(), "{text}");
}
