//! The files outside `core/` that the core compiles in: `core/shared-inputs.lock` records each
//! with its SHA-256, so a change to one is a change to the core, and the core is released with it.
//! `NIGHTSHIFT_UPDATE_SHARED_INPUTS=1 cargo test -p ns --test contract shared_inputs` rewrites it.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use regex::Regex;

fn core_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the core folder resolves")
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a source folder reads").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

/// `path` with its `.` and `..` segments resolved, without touching the disk.
fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// Every file outside the core that a crate's `src/` compiles in, relative to the repository.
fn compiled_in() -> BTreeSet<String> {
    let core = core_root();
    let repo = core.parent().expect("the core sits in the repository");
    let include =
        Regex::new(r#"include_(?:str|bytes)!\(\s*"([^"]+)"\s*,?\s*\)"#).expect("compiles");
    let mut files = Vec::new();
    for krate in fs::read_dir(core.join("crates"))
        .expect("the crates read")
        .flatten()
    {
        let src = krate.path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    let mut found = BTreeSet::new();
    for file in files {
        let text = fs::read_to_string(&file).expect("a source file reads");
        for hit in include.captures_iter(&text) {
            let target = tidy(&file.parent().expect("a file has a folder").join(&hit[1]));
            if target.starts_with(&core) {
                continue;
            }
            let rel = target
                .strip_prefix(repo)
                .unwrap_or_else(|_| panic!("{} is outside the repository", target.display()));
            found.insert(crate::support::spelled(&rel.to_string_lossy()));
        }
    }
    found
}

#[test]
fn every_file_compiled_in_from_outside_the_core_is_recorded_with_its_digest() {
    let core = core_root();
    let repo = core.parent().expect("the core sits in the repository");
    let mut lock = String::from(
        "# The files outside core/ that the core compiles in, each with its SHA-256. A change to one is a\n# change to the core. Rewrite with:\n#   NIGHTSHIFT_UPDATE_SHARED_INPUTS=1 cargo test -p ns --test contract shared_inputs\n",
    );
    for rel in compiled_in() {
        // Line endings are normalised, so a Windows checkout records the same digest.
        let text = fs::read_to_string(repo.join(&rel))
            .unwrap_or_else(|e| panic!("{rel} reads: {e}"))
            .replace("\r\n", "\n");
        let digest = nightshift_domain::punch::digest_bytes(text.as_bytes());
        lock += &[digest.as_str(), "  ", rel.as_str(), "\n"].concat();
    }
    let file = core.join("shared-inputs.lock");
    if std::env::var_os("NIGHTSHIFT_UPDATE_SHARED_INPUTS").is_some() {
        fs::write(&file, &lock).expect("the lock is written");
        return;
    }
    let recorded = fs::read_to_string(&file)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        recorded == lock,
        "core/shared-inputs.lock does not match the files the core compiles in from outside core/.\nA file changed, or an include was added or removed. Rewrite the lock and commit it with the change:\n  NIGHTSHIFT_UPDATE_SHARED_INPUTS=1 cargo test -p ns --test contract shared_inputs"
    );
}
