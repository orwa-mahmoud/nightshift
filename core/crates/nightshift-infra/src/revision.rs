//! The exact files a checkout holds, as one Git tree, without changing its index or its files.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use nightshift_domain::reading::Revision;

use crate::git::exchange;

fn ask(dir: &Path, args: &[&str]) -> Result<String, String> {
    exchange(dir, args, b"", |code| code == 0)
        .map(|(_, out)| String::from_utf8_lossy(&out).trim().to_owned())
}

/// Whether the checkout `dir` holds changes that are not committed, new files included.
///
/// # Errors
/// Git cannot answer.
pub fn dirty(dir: &Path) -> Result<bool, String> {
    ask(
        dir,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--untracked-files=normal",
        ],
    )
    .map(|text| !text.is_empty())
}

/// The last commit and the files of the checkout `dir`: what is staged, what is not and the new
/// files Git does not ignore.
///
/// # Errors
/// The checkout has no commit yet, or Git cannot answer.
pub fn of(dir: &Path) -> Result<Revision, String> {
    let commit = ask(dir, &["rev-parse", "--verify", "HEAD"])
        .map_err(|_| format!("{} has no commit yet", dir.display()))?;
    let tree = if dirty(dir)? {
        work_tree(dir)?
    } else {
        ask(dir, &["rev-parse", "HEAD^{tree}"])?
    };
    Ok(Revision { commit, tree })
}

/// The tree of every file in the checkout, written through an index of its own.
fn work_tree(dir: &Path) -> Result<String, String> {
    static NAMED: AtomicU32 = AtomicU32::new(0);
    let own = dir.join(ask(dir, &["rev-parse", "--git-path", "index"])?);
    let copy = std::env::temp_dir().join(format!(
        "nightshift-index.{}-{}",
        std::process::id(),
        NAMED.fetch_add(1, Ordering::Relaxed)
    ));
    let written = copied(&own, &copy).and_then(|()| {
        through(dir, &copy, &["add", "-A", "--", ":/"])?;
        through(dir, &copy, &["write-tree"])
    });
    if let Err(e) = crate::write::drop_path(&copy) {
        eprintln!("ns: {} was not removed: {e}", copy.display());
    }
    written
}

fn copied(own: &Path, copy: &Path) -> Result<(), String> {
    match fs::copy(own, copy) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{} could not be copied: {e}", own.display())),
    }
}

/// What Git prints when it works through the index at `index`.
fn through(dir: &Path, index: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_INDEX_FILE", index)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git could not start in {}: {e}", dir.display()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(format!(
            "git {} failed in {}: {}",
            args.join(" "),
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}
