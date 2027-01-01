//! A file nobody can read is named, never taken for an empty one.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("ns-unreadable-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("cleared");
        }
        std::fs::create_dir_all(root.join(".nightshift")).expect("a folder");
        std::fs::write(root.join(".nightshift/state-version"), "3\n").expect("a layout");
        Self(root)
    }

    fn file(&self, path: &str, text: &str) -> PathBuf {
        let file = self.0.join(path);
        std::fs::create_dir_all(file.parent().expect("a parent")).expect("a folder");
        std::fs::write(&file, text).expect("written");
        file
    }

    fn ns(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ns"))
            .args(args)
            .current_dir(&self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env(
                "NIGHTSHIFT_PLUGIN_ROOT",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
            )
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("NIGHTSHIFT_SHIFT")
            .output()
            .expect("it runs")
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("{}: {e}", self.0.display());
        }
    }
}

/// Takes the right to read `file` away; `false` for a user who can read it all the same.
fn locked(file: &Path) -> bool {
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o000)).expect("locked");
    std::fs::read(file).is_err()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn a_draft_that_cannot_be_read_fails_its_check_by_name() {
    let place = Place::new("draft");
    let folder = place.0.join("folder.md");
    std::fs::create_dir_all(&folder).expect("a folder");
    let missing = place.0.join("none.md");
    for draft in [&folder, &missing] {
        let draft = draft.display().to_string();
        let out = place.ns(&[
            "catalog-index",
            "--catalog",
            "edge-cases",
            "--check-draft",
            &draft,
        ]);
        assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
        assert!(text(&out.stderr).contains(&format!("cannot read the draft at {draft}")));
    }
}

#[test]
fn an_entry_that_cannot_be_read_is_named_and_the_shipped_one_stays() {
    let place = Place::new("entry");
    let index = ["catalog-index", "--catalog", "edge-cases", "--project", "."];
    let shipped = text(&place.ns(&index).stdout);
    assert!(
        shipped.lines().any(|l| l.starts_with("time\t")),
        "{shipped}"
    );
    let mine = place.file(".nightshift/catalogs/edge-cases/time.md", "# Mine\n");
    if !locked(&mine) {
        return;
    }
    let out = place.ns(&index);
    assert_eq!(text(&out.stdout), shipped);
    assert!(
        text(&out.stderr).contains("time.md: cannot be read"),
        "{}",
        text(&out.stderr)
    );
}
