//! `ns untrack`: whether commits that hold named files were pushed, read from the remote as it is
//! now, and a copy of the history in a file outside the repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::support::{clean, execute, git_identity, plugin_root};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        git_identity();
        let at = std::env::temp_dir().join(format!("ns-untrack-{}-{name}", std::process::id()));
        clean(&at);
        fs::create_dir_all(&at).expect("the scratch folder is made");
        Self(at)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        clean(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn commit(dir: &Path, message: &str) {
    git(
        dir,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-q",
            "-m",
            message,
        ],
    );
}

fn repo(scratch: &Scratch) -> (PathBuf, PathBuf, PathBuf) {
    let remote = scratch.0.join("remote.git");
    let local = scratch.0.join("local");
    let home = scratch.0.join("home");
    fs::create_dir_all(&remote).expect("the remote folder");
    fs::create_dir_all(&local).expect("the local folder");
    fs::create_dir_all(&home).expect("the home folder");
    git(&remote, &["init", "-q", "--bare"]);
    git(&local, &["init", "-q"]);
    git(
        &local,
        &["remote", "add", "origin", remote.to_str().expect("utf-8")],
    );
    (local, remote, home)
}

fn ns(project: &Path, home: &Path, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .current_dir(project)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("LOCALAPPDATA", home.join("data"))
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env_remove("NIGHTSHIFT_SHIFT")
        .args(args)
        .arg("--project")
        .arg(project)
        .arg("--repository")
        .arg(project)
        .arg("--json");
    execute(command, None)
}

fn held(project: &Path, home: &Path) -> Value {
    held_paths(project, home, &["secret.txt"])
}

fn held_paths(project: &Path, home: &Path, paths: &[&str]) -> Value {
    let mut args = vec!["untrack", "--held"];
    args.extend(paths);
    let (out, err, code) = ns(project, home, &args);
    assert_eq!(code, 0, "ns untrack --held: {out}{err}");
    serde_json::from_str(out.trim()).unwrap_or_else(|e| panic!("no JSON: {e}: {out}"))
}

#[test]
fn a_commit_never_pushed_is_not_taken_for_pushed() {
    let scratch = Scratch::new("never");
    let (local, _remote, home) = repo(&scratch);
    fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
    git(&local, &["add", "secret.txt"]);
    commit(&local, "Add a receipt");
    let answer = held(&local, &home);
    assert_eq!(answer["pushed"], false);
    assert_eq!(answer["offer"], "rewrite");
    assert_eq!(answer["commits"].as_array().map(Vec::len), Some(1));
    assert_eq!(answer["commits"][0]["pushed"], false);
    assert!(
        git(&local, &["ls-files", "--", "secret.txt"]).contains("secret.txt"),
        "held leaves the file tracked"
    );
}

#[test]
fn a_commit_on_the_remote_is_pushed_after_fetch() {
    let scratch = Scratch::new("pushed");
    let (local, _remote, home) = repo(&scratch);
    fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
    git(&local, &["add", "secret.txt"]);
    commit(&local, "Add a receipt");
    git(&local, &["push", "-q", "-u", "origin", "HEAD"]);
    let answer = held(&local, &home);
    assert_eq!(answer["pushed"], true);
    assert_eq!(answer["offer"], "from-now-on");
    assert_eq!(answer["commits"][0]["pushed"], true);
}

#[test]
fn held_stops_when_the_remote_cannot_be_reached() {
    let scratch = Scratch::new("unreachable");
    let (local, _remote, home) = repo(&scratch);
    fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
    git(&local, &["add", "secret.txt"]);
    commit(&local, "Add a receipt");
    git(
        &local,
        &["remote", "set-url", "origin", "/no/such/nightshift-remote"],
    );
    let (_out, err, code) = ns(&local, &home, &["untrack", "--held", "secret.txt"]);
    assert_ne!(code, 0, "{err}");
}

#[test]
fn a_history_copy_sits_outside_the_repository_and_the_file_stays() {
    let scratch = Scratch::new("copy");
    let (local, _remote, home) = repo(&scratch);
    fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
    git(&local, &["add", "secret.txt"]);
    commit(&local, "Add a receipt");
    fs::write(local.join("other.txt"), "keep me\n").expect("other work");
    let (out, err, code) = ns(&local, &home, &["untrack", "--copy"]);
    assert_eq!(code, 0, "ns untrack --copy: {out}{err}");
    let answer: Value = serde_json::from_str(out.trim()).expect("JSON");
    let path = PathBuf::from(answer["path"].as_str().expect("path"));
    assert!(path.is_file(), "{}", path.display());
    assert!(
        !path.starts_with(&local),
        "the copy {} is inside the repository",
        path.display()
    );
    assert_eq!(answer["holdsFiles"], true);
    assert!(local.join("secret.txt").is_file());
    assert_eq!(
        fs::read_to_string(local.join("other.txt")).expect("other"),
        "keep me\n"
    );
    git(&local, &["bundle", "verify", path.to_str().expect("utf-8")]);
}

#[test]
fn a_tag_past_the_old_list_cap_still_marks_the_commit_pushed() {
    let scratch = Scratch::new("tags");
    let (local, _remote, home) = repo(&scratch);
    fs::write(local.join("readme.txt"), "ok\n").expect("the first file");
    git(&local, &["add", "readme.txt"]);
    commit(&local, "Start");
    git(&local, &["push", "-q", "-u", "origin", "HEAD"]);
    for n in 0..2000 {
        git(&local, &["tag", &format!("t{n:04}")]);
    }
    git(&local, &["push", "-q", "--tags"]);
    fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
    git(&local, &["add", "secret.txt"]);
    commit(&local, "Add a receipt");
    git(&local, &["tag", "zzzz-holds-secret"]);
    git(&local, &["push", "-q", "origin", "zzzz-holds-secret"]);
    let listed = Command::new("git")
        .args(["ls-remote", "--tags", "origin"])
        .current_dir(&local)
        .output()
        .expect("git runs");
    assert!(
        listed.stdout.len() > 64 * 1024,
        "the tag list is {} bytes",
        listed.stdout.len()
    );
    let answer = held(&local, &home);
    assert_eq!(answer["pushed"], true);
    assert_eq!(answer["offer"], "from-now-on");
    assert_eq!(answer["commits"][0]["pushed"], true);
}

#[test]
fn a_share_name_under_the_records_folder_is_found() {
    let scratch = Scratch::new("records");
    let (local, _remote, home) = repo(&scratch);
    let receipt = local.join(".nightshift/shifts/night/receipts/one.md");
    fs::create_dir_all(receipt.parent().expect("folder")).expect("the records folder");
    fs::write(&receipt, "made-up-key\n").expect("the file");
    git(&local, &["add", ".nightshift/shifts/night/receipts/one.md"]);
    commit(&local, "Add a receipt");
    let answer = held_paths(&local, &home, &["shifts/night/receipts/one.md"]);
    assert_eq!(
        answer["files"][0],
        ".nightshift/shifts/night/receipts/one.md"
    );
    assert_eq!(answer["offer"], "rewrite");
    assert_eq!(answer["commits"].as_array().map(Vec::len), Some(1));
}

#[test]
fn a_name_that_matches_two_files_is_refused() {
    let scratch = Scratch::new("clash");
    let (local, _remote, home) = repo(&scratch);
    fs::create_dir_all(local.join(".nightshift")).expect("the records folder");
    fs::write(local.join("notes.env"), "top\n").expect("the top file");
    fs::write(local.join(".nightshift/notes.env"), "records\n").expect("the records file");
    git(&local, &["add", "notes.env", ".nightshift/notes.env"]);
    commit(&local, "Add both");
    let (_out, err, code) = ns(&local, &home, &["untrack", "--held", "notes.env"]);
    assert_ne!(code, 0, "{err}");
    assert!(err.contains("notes.env"), "{err}");
    assert!(err.contains(".nightshift/notes.env"), "{err}");
    let answer = held_paths(&local, &home, &[".nightshift/notes.env"]);
    assert_eq!(answer["files"][0], ".nightshift/notes.env");
}

#[test]
fn a_file_only_in_the_index_is_offered_out_of_the_index() {
    let scratch = Scratch::new("staged");
    let (local, _remote, home) = repo(&scratch);
    fs::write(local.join("readme.txt"), "ok\n").expect("the first file");
    git(&local, &["add", "readme.txt"]);
    commit(&local, "Start");
    fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
    git(&local, &["add", "secret.txt"]);
    let answer = held(&local, &home);
    assert_eq!(answer["offer"], "index");
    assert_eq!(answer["commits"].as_array().map(Vec::len), Some(0));
    assert_eq!(answer["pushed"], false);
    assert!(
        git(&local, &["ls-files", "--", "secret.txt"]).contains("secret.txt"),
        "held leaves the file staged"
    );
}
