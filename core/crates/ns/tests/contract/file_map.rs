//! The file map a tick draws, in a repository and in an artifact workspace, comes out as the
//! shell's: the item's map in its receipt, the shift's map page and the recorded commits.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_infra::file_map;
use nightshift_infra::site::Site;

use crate::support::Fixture;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_AUTHOR_DATE", "2026-12-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-12-01T00:00:00Z")
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

fn shell(f: &Fixture, call: &str, args: &[&str]) {
    let lib = repo().join("plugins/nightshift/lib/lib.sh");
    let status = Command::new("bash")
        .arg("-c")
        .arg(format!(". '{}'; {call}", lib.display()))
        .arg("bash")
        .arg(f.project.join(".nightshift"))
        .arg(&f.project)
        .args(args)
        .env("NIGHTSHIFT_RUN", "night")
        .status()
        .expect("bash runs");
    assert!(status.success(), "{call}");
}

fn site(f: &Fixture, mode: &str) {
    f.file("state-version", "3\n");
    f.file(
        "rules.json",
        "{\"receipts\": {\"evidence\": {\"fileMap\": \"on\"}}}\n",
    );
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    f.file("runs/night/receipts/01-one-aa11.md", "# 1. One\n\nWrote [the page](site/index.html) and `site/app.js` and `notes.md`, see `gone/x.txt`.\n");
    let code = f.project.join("code");
    std::fs::create_dir_all(code.join("src")).expect("the code folder");
    if mode == "repository" {
        git(&code, &["init", "-q"]);
        std::fs::write(code.join("src/a.rs"), "one\ntwo\n").expect("a file");
        std::fs::write(code.join("old.txt"), "same\n").expect("a file");
        std::fs::write(code.join("gone.txt"), "bye\n").expect("a file");
        git(&code, &["add", "."]);
        git(&code, &["commit", "-qm", "start"]);
    } else {
        std::fs::create_dir_all(code.join("site")).expect("the output folder");
        std::fs::write(code.join("site/index.html"), "<p>").expect("an output");
        std::fs::write(code.join("site/app.js"), "x").expect("an output");
    }
    let status = Command::new("bash")
        .arg(repo().join("plugins/nightshift/runtime/work-target.sh"))
        .args(["--project"])
        .arg(&f.project)
        .arg("--path")
        .arg(&code)
        .args(if mode == "artifact" {
            &["--mode", "artifact"][..]
        } else {
            &[][..]
        })
        .env("NIGHTSHIFT_RUN", "night")
        .output()
        .expect("work-target runs");
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
}

fn change(f: &Fixture) {
    let code = f.project.join("code");
    std::fs::write(code.join("src/a.rs"), "one\nTWO\nthree\n").expect("a change");
    std::fs::write(code.join("src/b.bin"), [0_u8, 159, 146, 150]).expect("a binary");
    git(&code, &["mv", "old.txt", "renamed.txt"]);
    git(&code, &["rm", "-q", "gone.txt"]);
    git(&code, &["add", "."]);
    git(&code, &["commit", "-qm", "work"]);
}

fn files(f: &Fixture) -> Vec<(String, String)> {
    let root = f.project.join(".nightshift/runs/night");
    [
        "receipts/01-one-aa11.md",
        "receipts/shift-map.md",
        "run/file-map",
    ]
    .iter()
    .map(|rel| {
        (
            (*rel).to_owned(),
            std::fs::read_to_string(root.join(rel)).unwrap_or_default(),
        )
    })
    .collect()
}

#[test]
fn file_maps_match_the_shell() {
    std::env::set_var("NIGHTSHIFT_RUN", "night");
    for mode in ["repository", "artifact"] {
        let (theirs, ours) = (
            Fixture::new(&format!("map-shell-{mode}")),
            Fixture::new(&format!("map-native-{mode}")),
        );
        site(&theirs, mode);
        site(&ours, mode);
        let native = Site::open(&ours.project, Some("night".to_owned())).expect("the site opens");
        shell(&theirs, "ns_filemap_start \"$2\"", &[]);
        file_map::start(&native).expect("the start is recorded");
        if mode == "repository" {
            change(&theirs);
            change(&ours);
        }
        shell(
            &theirs,
            "ns_filemap_tick \"$1\" \"$2\" \"$3\"",
            &["1. One."],
        );
        file_map::tick(&native, "1. One.").expect("the map is drawn");
        let p = |f: &Fixture| f.project.display().to_string();
        let ours_files: Vec<(String, String)> = files(&ours)
            .into_iter()
            .map(|(k, v)| (k, v.replace(&p(&ours), "<p>")))
            .collect();
        let theirs_files: Vec<(String, String)> = files(&theirs)
            .into_iter()
            .map(|(k, v)| (k, v.replace(&p(&theirs), "<p>")))
            .collect();
        assert!(
            theirs_files[1].1.starts_with("# Shift file map"),
            "the shell drew the page: {theirs_files:?}"
        );
        assert_eq!(ours_files, theirs_files, "{mode}");
    }
}
