//! Every real run's overview page, and the parking-entries cache it reads, written by each side on
//! its own copy of the workspace's state, come out the same.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_infra::run_page::write_page;
use nightshift_infra::site::Site;

fn copy_state(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the copy folder");
    let status = Command::new("rsync")
        .args([
            "-a",
            "--exclude",
            "worktrees",
            "--exclude",
            "archive",
            "--exclude",
            ".git",
        ])
        .arg(format!("{}/", from.display()))
        .arg(to.join(".nightshift"))
        .status()
        .expect("rsync runs");
    assert!(status.success(), "copy {}", from.display());
}

fn read(path: &Path) -> Option<String> {
    std::fs::read(path)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

#[test]
fn run_pages_match_the_shell() {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let temp = std::env::temp_dir().join(format!("ns-run-page-{}", std::process::id()));
    let (mut compared, mut written) = (0, 0);
    for (n, ws) in [
        "Developer/oss/nightshift",
        "Developer/sample",
        "Developer/oss/adapttable",
    ]
    .iter()
    .enumerate()
    {
        let state = home.join(ws).join(".nightshift");
        let Ok(runs) = std::fs::read_dir(state.join("runs")) else {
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
            let status = Command::new("bash")
                .arg("-c")
                .arg(format!(". '{}'; ns_run_page_write \"$1\"", lib.display()))
                .arg("bash")
                .arg(theirs.join(".nightshift"))
                .env("NIGHTSHIFT_RUN", &run)
                .status()
                .expect("bash runs");
            let site = Site::open(&ours, Some(run.clone())).expect("the site opens");
            assert_eq!(write_page(&site).is_ok(), status.success(), "{ws} {run}");
            for rel in ["README.md", "run/.parking-entries"] {
                let path = |root: &Path| root.join(".nightshift/runs").join(&run).join(rel);
                assert_eq!(read(&path(&ours)), read(&path(&theirs)), "{ws} {run} {rel}");
            }
            compared += 1;
            written += usize::from(
                read(&theirs.join(".nightshift/runs").join(&run).join("README.md"))
                    .is_some_and(|t| t.contains("- State: ")),
            );
        }
    }
    assert!(
        compared > 0 && written > 0,
        "runs compared {compared}, pages written {written}"
    );
    let _ = std::fs::remove_dir_all(&temp);
}
