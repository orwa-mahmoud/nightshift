//! Runs a verb through the shell runtime and through this binary on the same workspace, and
//! requires the same stdout, stderr and exit status.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A throwaway project whose state lives under `.nightshift/`.
pub struct Fixture {
    pub project: PathBuf,
}

impl Fixture {
    pub fn new(name: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let project =
            std::env::temp_dir().join(format!("ns-contract-{}-{n}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&project);
        fs::create_dir_all(project.join(".nightshift")).expect("the fixture folder is created");
        let project = fs::canonicalize(&project).expect("the fixture folder resolves");
        Self { project }
    }

    /// Write `text` at `rel` under `.nightshift/`; a `.nightshift-link` goes at the project root.
    pub fn file(&self, rel: &str, text: &str) {
        let path = if rel == ".nightshift-link" {
            self.project.join(rel)
        } else {
            self.project.join(".nightshift").join(rel)
        };
        fs::create_dir_all(path.parent().expect("a file has a folder"))
            .expect("the folder is created");
        fs::write(path, text).expect("the file is written");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.project);
    }
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn run(mut command: Command, fixture: &Fixture, named: Option<&str>) -> (String, String, i32) {
    command
        .current_dir(&fixture.project)
        .env_remove("NIGHTSHIFT_RUN")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    if let Some(run) = named {
        command.env("NIGHTSHIFT_RUN", run);
    }
    let out = command.output().expect("the command runs");
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (
        text(&out.stdout),
        text(&out.stderr),
        out.status.code().unwrap_or(-1),
    )
}

/// Run `verb` with `args` both ways and require the same answer.
pub fn compare(verb: &str, fixture: &Fixture, named: Option<&str>, args: &[&str]) {
    let script = repo().join(format!("plugins/nightshift/runtime/{verb}.sh"));
    let mut shell = Command::new("bash");
    shell.arg(&script).args(args);
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    native.arg(verb).args(args);
    let expected = run(shell, fixture, named);
    let actual = run(native, fixture, named);
    assert_eq!(
        actual,
        expected,
        "ns {verb} {args:?} with NIGHTSHIFT_RUN={named:?} in {}",
        fixture.project.display()
    );
}
