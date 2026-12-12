//! Bullets are stored as decision files exactly as the shell stores them: new decisions, a
//! repeat that is already parked, an answer that settles an open one, a notice, and a bullet that
//! stays in the parking lot. File ids and timestamps are compared as placeholders.

use std::path::Path;
use std::process::Command;

use crate::support::Fixture;
use nightshift_infra::decisions::{store, StoreError};
use nightshift_infra::site::Site;

const LIST: &str =
    "# Punch List — night\n\n## Items\n\n- [ ] **2. Second item.** <!-- id: bb22 -->\n";

fn shell_store(site: &Fixture, bullet: &str) -> i32 {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let ns = site.project.join(".nightshift");
    {
        let mut command = Command::new("bash");
        command
        .arg("-c")
        .arg(format!(". '{}'; ns_lock \"$1\"; _ns_decision_store \"$1\" \"$2\"; rc=$?; ns_unlock \"$1\"; exit $rc", lib.display()))
        .arg("bash")
        .arg(&ns)
        .arg(bullet)
        .env("NIGHTSHIFT_RUN", "night")
        ;
        crate::recorded::shell(&mut command, None)
    }
        .code()
        .unwrap_or(-1)
}

/// Every decision file, its name's id and the times it records replaced by placeholders.
fn decisions(site: &Fixture) -> Vec<(String, String)> {
    let dir = site.project.join(".nightshift/runs/night/inbox/decisions");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .map(|e| {
            e.filter_map(Result::ok)
                .map(|e| e.path())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .into_iter()
        .map(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = match name.rsplit_once('-') {
                Some((head, _)) => format!("{head}-<id>.md"),
                None => "<id>.md".to_owned(),
            };
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let text: Vec<String> = text
                .split('\n')
                .map(|l| {
                    for key in ["created: ", "answered: "] {
                        if l.starts_with(key) {
                            return format!("{key}<time>");
                        }
                    }
                    l.to_owned()
                })
                .collect();
            (name, text.join("\n"))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn bullets_are_stored_as_the_shell_stores_them() {
    let bullets = [
        "- Which database? · default Postgres · why it matters\n  - Default: Postgres",
        "- Which database? · default Postgres · why it matters",
        "- Which database? · default Postgres · different text",
        "- Ship it? · Default: yes",
        "- Ship it? · go · answered by Ana: yes",
        "- [notice] 2026-12-12 revived the shift after a crash",
        "-  · no title",
    ];
    let shell_site = Fixture::new("store-shell");
    let native_site = Fixture::new("store-native");
    for site in [&shell_site, &native_site] {
        site.file("state-version", "3\n");
        site.file("runs/night/punch-list.md", LIST);
    }
    let native =
        Site::open(&native_site.project, Some("night".to_owned())).expect("the site opens");
    std::env::set_var("NIGHTSHIFT_RUN", "night");
    for bullet in bullets {
        let code = shell_store(&shell_site, bullet);
        let ours = match store(&native, bullet) {
            Ok(()) => 0,
            Err(StoreError::Kept) => 3,
            Err(StoreError::Failed(_)) => 1,
        };
        assert_eq!(ours, code, "the outcome of {bullet:?}");
        assert_eq!(
            decisions(&native_site),
            decisions(&shell_site),
            "the files after {bullet:?}"
        );
    }
}
