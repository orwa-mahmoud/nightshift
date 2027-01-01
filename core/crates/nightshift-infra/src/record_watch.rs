//! The system's own file notifications for a set of folders. A records folder can sit beside
//! worktrees that hold whole code trees, which are not records, so only what changes in a named
//! folder is sent, and the system is asked for nothing that changes in a folder left out.
//!
//! Each system is watched its own way:
//! - **macOS** holds every watched path open, with all the folders above it, which for a few hundred
//!   folders is thousands of open files. One watch covers a project's whole tree, and the system
//!   leaves the folders out itself.
//! - **Windows** lets no folder above a watched one move, so a watch inside a shift's folder would
//!   keep the shift from being started from its plan or filed. The folders right below the records
//!   folder, which stay where they are, are watched as trees.
//! - **Linux** watches each named folder by itself.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[cfg(target_os = "macos")]
mod fsevents;

/// The folders whose changes are sent, and where to.
#[derive(Clone)]
struct Named {
    folders: Arc<Mutex<BTreeSet<PathBuf>>>,
    changed: Sender<PathBuf>,
}

impl Named {
    fn new(changed: Sender<PathBuf>) -> Self {
        Self {
            folders: Arc::default(),
            changed,
        }
    }

    fn held(&self) -> MutexGuard<'_, BTreeSet<PathBuf>> {
        self.folders.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends the change at `path` when it is in a named folder, or of the folder itself. With
    /// `lost`, more changed at once than the system kept, and any named folder may have.
    fn tell(&self, path: PathBuf, lost: bool) {
        let named = self.held();
        let is_named =
            named.contains(&path) || path.parent().is_some_and(|folder| named.contains(folder));
        let all = lost.then(|| named.clone());
        drop(named);
        for path in is_named
            .then_some(path)
            .into_iter()
            .chain(all.into_iter().flatten())
        {
            // The receiver goes away only when the server stops.
            if self.changed.send(path).is_err() {
                return;
            }
        }
    }
}

/// Those of `folders` that are there and that no other is above.
#[cfg(any(target_os = "macos", windows, test))]
fn tops(folders: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    folders
        .iter()
        .filter(|f| {
            f.is_dir()
                && !f
                    .ancestors()
                    .skip(1)
                    .any(|above| folders.contains(above) && above.is_dir())
        })
        .cloned()
        .collect()
}

/// The adapter for watching folders: the system's file notifications.
pub struct Notifications;

#[cfg(target_os = "macos")]
mod trees {
    use std::collections::btree_map::Entry;
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::PathBuf;
    use std::sync::mpsc::Sender;

    use nightshift_domain::ports::folder_watch::{FolderWatch, Watching};

    use super::fsevents::Tree;
    use super::{tops, Named};

    /// Watches each tree that holds named folders.
    pub struct Watcher {
        named: Named,
        /// Each watched tree by its top folder, with what is left out of it.
        trees: BTreeMap<PathBuf, (Vec<PathBuf>, Tree)>,
    }

    impl FolderWatch for super::Notifications {
        fn start(&self, changed: Sender<PathBuf>) -> Result<Box<dyn Watching>, String> {
            Ok(Box::new(Watcher {
                named: Named::new(changed),
                trees: BTreeMap::new(),
            }))
        }
    }

    impl Watching for Watcher {
        fn set(&mut self, folders: &BTreeSet<PathBuf>, left_out: &BTreeSet<PathBuf>) {
            self.named.held().clone_from(folders);
            let wanted = tops(folders);
            self.trees.retain(|top, _| wanted.contains(top));
            for top in wanted {
                let out: Vec<PathBuf> = left_out
                    .iter()
                    .filter(|folder| folder.starts_with(&top))
                    .cloned()
                    .collect();
                let place = self.trees.entry(top);
                if matches!(&place, Entry::Occupied(there) if there.get().0 == out) {
                    continue;
                }
                let named = self.named.clone();
                match Tree::watch(place.key(), &out, move |told| {
                    named.tell(told.path, told.lost);
                }) {
                    // One that was watched otherwise until now goes once the new one is there.
                    Ok(tree) => drop(place.insert_entry((out, tree))),
                    Err(e) => eprintln!("ns ui: watching {} failed: {e}", place.key().display()),
                }
            }
        }
    }
}

/// How a folder is watched: by itself, or with everything below it.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Depth {
    Alone,
    Tree,
}

/// The watches that cover `folders` with trees that none of `left_out` is in. A folder with one
/// below it is watched alone, and the named folders in it each for themselves.
#[cfg(any(windows, test))]
fn covering(
    folders: &BTreeSet<PathBuf>,
    left_out: &BTreeSet<PathBuf>,
) -> BTreeSet<(PathBuf, Depth)> {
    let mut watches = BTreeSet::new();
    let mut left: Vec<PathBuf> = tops(folders).into_iter().collect();
    while let Some(folder) = left.pop() {
        if left_out.iter().any(|out| out.starts_with(&folder)) {
            let inside = folders
                .iter()
                .filter(|f| **f != folder && f.starts_with(&folder))
                .cloned()
                .collect();
            left.extend(tops(&inside));
            watches.insert((folder, Depth::Alone));
        } else {
            watches.insert((folder, Depth::Tree));
        }
    }
    watches
}

#[cfg(not(target_os = "macos"))]
mod watches {
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::sync::mpsc::Sender;

    use nightshift_domain::ports::folder_watch::{FolderWatch, Watching};
    use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

    use super::Named;

    /// Watches folders, each alone or with what is below it.
    pub struct Watcher {
        inner: RecommendedWatcher,
        named: Named,
        watched: BTreeSet<(PathBuf, bool)>,
    }

    /// The folders to watch, and whether each is watched with everything below it.
    #[cfg(windows)]
    fn wanted(
        folders: &BTreeSet<PathBuf>,
        left_out: &BTreeSet<PathBuf>,
    ) -> BTreeSet<(PathBuf, bool)> {
        super::covering(folders, left_out)
            .into_iter()
            .map(|(folder, depth)| (folder, depth == super::Depth::Tree))
            .collect()
    }

    #[cfg(not(windows))]
    fn wanted(folders: &BTreeSet<PathBuf>, _: &BTreeSet<PathBuf>) -> BTreeSet<(PathBuf, bool)> {
        folders
            .iter()
            .filter(|f| f.is_dir())
            .map(|f| (f.clone(), false))
            .collect()
    }

    impl FolderWatch for super::Notifications {
        fn start(&self, changed: Sender<PathBuf>) -> Result<Box<dyn Watching>, String> {
            Watcher::new(Named::new(changed)).map(|watcher| Box::new(watcher) as Box<dyn Watching>)
        }
    }

    impl Watcher {
        /// # Errors
        /// The system's notifications cannot be opened.
        fn new(named: Named) -> Result<Self, String> {
            let told = named.clone();
            let inner =
                notify::recommended_watcher(
                    move |event: notify::Result<notify::Event>| match event {
                        Ok(e) => {
                            let lost = e.need_rescan();
                            if lost && e.paths.is_empty() {
                                told.tell(PathBuf::new(), lost);
                            }
                            for path in e.paths {
                                told.tell(path, lost);
                            }
                        }
                        Err(e) => eprintln!("ns ui: a file notification failed: {e}"),
                    },
                )
                .map_err(|e| format!("the system's file notifications cannot be opened: {e}"))?;
            Ok(Self {
                inner,
                named,
                watched: BTreeSet::new(),
            })
        }
    }

    impl Watching for Watcher {
        fn set(&mut self, folders: &BTreeSet<PathBuf>, left_out: &BTreeSet<PathBuf>) {
            self.named.held().clone_from(folders);
            let wanted = wanted(folders, left_out);
            let gone: Vec<_> = self.watched.difference(&wanted).cloned().collect();
            for watch in gone {
                let folder = &watch.0;
                // A folder that was removed has lost its watch already.
                if let Err(e) = self.inner.unwatch(folder) {
                    if folder.is_dir() {
                        eprintln!("ns ui: no longer watching {} failed: {e}", folder.display());
                    }
                }
                self.watched.remove(&watch);
            }
            let new: Vec<_> = wanted.difference(&self.watched).cloned().collect();
            for (folder, whole) in new {
                let mode = if whole {
                    RecursiveMode::Recursive
                } else {
                    RecursiveMode::NonRecursive
                };
                match self.inner.watch(&folder, mode) {
                    Ok(()) => {
                        self.watched.insert((folder, whole));
                    }
                    Err(e) => eprintln!("ns ui: watching {} failed: {e}", folder.display()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use nightshift_domain::ports::folder_watch::FolderWatch as _;

    use super::*;

    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ns-watch-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).expect("the folder is made");
        std::fs::canonicalize(&root).expect("its own name")
    }

    /// On Windows a watch inside a shift's folder would keep the shift from moving.
    #[test]
    fn trees_cover_the_named_folders_and_none_left_out() {
        let root = folder("cover");
        let of = |p: &str| root.join(p);
        for made in ["a/shifts/one", "a/inbox", "a/worktrees/code", "b/inbox"] {
            std::fs::create_dir_all(of(made)).expect("the folders are made");
        }
        let all = |list: &[&str]| list.iter().map(|p| of(p)).collect::<BTreeSet<_>>();
        let named = all(&[
            "a",
            "a/shifts",
            "a/shifts/one",
            "a/inbox",
            "b",
            "b/inbox",
            "gone",
        ]);
        assert_eq!(tops(&named), all(&["a", "b"]));
        assert_eq!(
            covering(&named, &all(&["a/worktrees"])),
            BTreeSet::from([
                (of("a"), Depth::Alone),
                (of("a/shifts"), Depth::Tree),
                (of("a/inbox"), Depth::Tree),
                (of("b"), Depth::Tree),
            ])
        );
        std::fs::remove_dir_all(&root).expect("the folders are removed");
    }

    /// The system itself is asked: what it sends is what an open screen hears of.
    #[test]
    fn a_record_is_told_and_a_build_beside_the_records_is_not() {
        let root = folder("told");
        let of = |p: &str| root.join(p);
        for made in ["inbox", "shifts/one"] {
            std::fs::create_dir_all(of(made)).expect("the folders are made");
        }
        let (tx, rx) = mpsc::channel();
        let mut watching = Notifications
            .start(tx)
            .expect("the system tells of changes");
        let named = ["", "inbox", "shifts", "shifts/one"].map(of).into();
        watching.set(&named, &BTreeSet::from([of("worktrees")]));
        // The worktrees folder comes after the watch, as in a project's first shift.
        std::fs::create_dir_all(of("worktrees/code/target")).expect("a build's folder is made");
        for n in 0..50 {
            std::fs::write(of(&format!("worktrees/code/target/{n}")), "built").expect("it builds");
        }
        let record = of("shifts/one/contract.md");
        std::fs::write(&record, "# Night").expect("the record is written");
        let until = Instant::now() + Duration::from_secs(20);
        let mut told = Vec::new();
        while !told.contains(&record) {
            let left = until.saturating_duration_since(Instant::now());
            told.push(rx.recv_timeout(left).expect("the record is told"));
        }
        assert!(
            !told.iter().any(|p| p.starts_with(of("worktrees/code"))),
            "{told:?}"
        );
        drop(watching);
        std::fs::remove_dir_all(&root).expect("the folders are removed");
    }
}
