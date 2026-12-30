//! The build output of one worktree: the folders a tool fills and makes again, and what in them stays
//! because somebody may want it. What is counted as build output is exactly what a clear removes.

use crate::system::fs;
use std::collections::BTreeSet;
use std::io;
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use nightshift_domain::freed::Freed;

use crate::checkout::ignored::{Ignored, Known};
use crate::checkout::worktree_contents::tools_folders;
use crate::system::disk_use;

/// How long the folders of one worktree may take to look through: a large one holds millions of files.
const TIME: Duration = Duration::from_mins(10);

/// The build output of one worktree, by paths in it that `/` parts.
#[derive(Debug, Default)]
pub struct Build {
    root: PathBuf,
    /// The folders a tool fills.
    folders: BTreeSet<String>,
    /// The files and folders inside those that stay.
    kept: BTreeSet<String>,
}

/// What clearing the build output of a worktree did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cleared {
    /// The room it gave back.
    pub freed: Freed,
    /// How many files, folders and links it removed.
    pub removed: usize,
    /// What stayed in the folders, by its path in the worktree.
    pub kept: Vec<String>,
    /// What could not be removed, with why.
    pub failed: Vec<String>,
}

/// Whether `path` is one of `all`, or lies in one.
fn is_in(all: &BTreeSet<String>, path: &str) -> bool {
    path.match_indices('/')
        .map(|(at, _)| &path[..at])
        .chain([path])
        .any(|part| all.contains(part))
}

impl Build {
    /// The build output of the worktree at `root`, a worktree of `checkout`.
    ///
    /// # Errors
    /// Git cannot answer, or a folder cannot be looked through.
    pub fn of(root: &Path, checkout: &Path, known: &Known) -> Result<Self, String> {
        let folders: BTreeSet<String> = tools_folders(root, known)?.into_iter().collect();
        let within = Ignored::new(root, checkout, known, TIME).with_results();
        let mut kept: BTreeSet<String> = known
            .copies
            .iter()
            .filter(|file| is_in(&folders, file))
            .cloned()
            .collect();
        for folder in &folders {
            let found = within.kept_in(folder)?;
            kept.extend(found.iter().map(|p| p.trim_end_matches('/').to_owned()));
        }
        Ok(Self {
            root: root.to_path_buf(),
            folders,
            kept,
        })
    }

    /// Whether something that stays lies below the folder `path`.
    fn keeps_below(&self, path: &str) -> bool {
        let from = format!("{path}/");
        self.kept
            .range::<str, _>((Bound::Included(from.as_str()), Bound::Unbounded))
            .next()
            .is_some_and(|next| next.starts_with(&from))
    }

    /// Whether `path` in the worktree is build output that a clear removes.
    #[must_use]
    pub fn holds(&self, path: &str) -> bool {
        is_in(&self.folders, path) && !is_in(&self.kept, path) && !self.keeps_below(path)
    }

    /// Remove it. A file written since `seen` was not looked at, so it stays, and a link goes as a link.
    #[must_use]
    pub fn clear(&self, seen: SystemTime) -> Cleared {
        let mut done = Cleared::default();
        for folder in &self.folders {
            self.clear_at(folder, seen, &mut done);
        }
        done
    }

    /// Whether nothing is left of `path`.
    fn clear_at(&self, path: &str, seen: SystemTime, done: &mut Cleared) -> bool {
        let at = self.root.join(path);
        if self.kept.contains(path) {
            done.kept.push(path.to_owned());
            return false;
        }
        match self.take(&at, path, seen, done) {
            Ok(gone) => gone,
            Err(e) if e.kind() == io::ErrorKind::NotFound => true,
            Err(e) => {
                done.failed.push(format!("{path}: {e}"));
                false
            }
        }
    }

    fn take(
        &self,
        at: &Path,
        path: &str,
        seen: SystemTime,
        done: &mut Cleared,
    ) -> io::Result<bool> {
        let found = fs::symlink_metadata(at)?;
        // Asked as each one goes, so what copies share comes back with the last of them.
        let freed = disk_use::held(at)?.alone();
        if found.is_dir() {
            let mut empty = true;
            for entry in fs::read_dir(at)? {
                let name = entry?.file_name();
                let Some(name) = name.to_str() else {
                    done.failed.push(format!("{path}: a name that is no text"));
                    empty = false;
                    continue;
                };
                empty &= self.clear_at(&format!("{path}/{name}"), seen, done);
            }
            if !empty {
                return Ok(false);
            }
            fs::remove_dir(at)?;
        } else if found.is_symlink() {
            // Windows removes a link to a folder as a folder.
            fs::remove_file(at).or_else(|e| fs::remove_dir(at).map_err(|_| e))?;
        } else {
            if found.modified()? > seen {
                done.kept.push(path.to_owned());
                return Ok(false);
            }
            fs::remove_file(at)?;
        }
        done.freed += freed;
        done.removed += 1;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checkout::git::exchange;
    use crate::system::fs::OnDisk as _;
    use crate::system::write;

    struct Bench(PathBuf);

    impl Drop for Bench {
        fn drop(&mut self) {
            if let Err(e) = fs::remove_dir_all(&self.0) {
                eprintln!("{} was not removed: {e}", self.0.display());
            }
        }
    }

    impl Bench {
        /// A repository whose `target` a build filled.
        fn new(name: &str, files: &[&str]) -> Self {
            let root = std::env::temp_dir().join(format!("ns-build-{name}-{}", std::process::id()));
            write::drop_path(&root).expect("the folder is clear");
            let it = Self(root);
            it.put("Cargo.toml");
            fs::write(it.0.join(".gitignore"), "target/\nprivate/\n").expect("written");
            for file in files {
                it.put(file);
            }
            exchange(&it.0, &["init", "-q"], b"", |code| code == 0).expect("git answers");
            it
        }

        fn put(&self, path: &str) {
            let file = self.0.join(path);
            fs::create_dir_all(file.parent().expect("a folder")).expect("made");
            fs::write(file, path.repeat(5000)).expect("written");
        }

        fn build(&self) -> Build {
            Build::of(&self.0, Path::new("/nowhere"), &Known::default()).expect("looked through")
        }

        fn has(&self, path: &str) -> bool {
            self.0.join(path).is_named()
        }
    }

    const STAYS: [&str; 7] = [
        "Cargo.toml",
        "private/build.log",
        "target/evidence/login.png",
        "target/reports/nightly.xml",
        "target/debug/run-results.json",
        "target/notes.md",
        "target/debug/plan.sqlite",
    ];
    const GOES: [&str; 4] = [
        "target/debug/app",
        "target/debug/deps/app.rlib",
        "target/debug/results.js",
        "target/doc/app/fetch/struct.Report.html",
    ];

    #[test]
    fn a_clear_removes_what_a_build_makes_again_and_leaves_evidence_reports_and_results() {
        let all: Vec<&str> = STAYS.iter().chain(&GOES).copied().collect();
        let bench = Bench::new("clear", &all);
        let build = bench.build();
        let before = disk_use::of(&[bench.0.join("target")]).expect("measured");
        for path in all {
            assert_eq!(build.holds(path), GOES.contains(&path), "{path}");
        }

        let done = build.clear(SystemTime::now() + Duration::from_secs(5));

        assert!(done.failed.is_empty(), "{:?}", done.failed);
        for path in STAYS {
            assert!(bench.has(path), "{path} went");
        }
        for path in GOES {
            assert!(!bench.has(path), "{path} is still there");
        }
        assert!(!bench.has("target/doc"), "an empty folder is left");
        let after = disk_use::of(&[bench.0.join("target")]).expect("measured");
        assert_eq!(done.freed.most, before - after);
        assert_eq!(done.kept.len(), 5, "{:?}", done.kept);
    }

    #[test]
    fn a_file_written_after_the_look_stays() {
        let bench = Bench::new("late", &["target/debug/app"]);
        let build = bench.build();

        let done = build.clear(SystemTime::now() - Duration::from_secs(60));

        assert!(bench.has("target/debug/app"));
        assert_eq!((done.freed, done.kept.len()), (Freed::default(), 1));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_goes_and_what_it_leads_to_stays() {
        let bench = Bench::new("link", &["target/debug/app", "private/own.o"]);
        std::os::unix::fs::symlink(bench.0.join("private"), bench.0.join("target/debug/away"))
            .expect("linked");

        let done = bench
            .build()
            .clear(SystemTime::now() + Duration::from_secs(5));

        assert!(done.failed.is_empty(), "{:?}", done.failed);
        assert!(!bench.has("target"), "{:?}", done.kept);
        assert!(bench.has("private/own.o"));
    }
}
