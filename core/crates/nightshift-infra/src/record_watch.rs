//! The system's own file notifications for a set of folders. A records folder can sit beside
//! worktrees that hold whole code trees, which are not records, so only what changes in a named
//! folder is sent, never what changes below one that is not named.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nightshift_domain::ports::folder_watch::{FolderWatch, Watching};
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

/// Whether the system reports a whole tree through one watch. It then costs a watch for each
/// project and not for each folder: on macOS every watched path holds it and all the folders
/// above it open, which for a few hundred folders is thousands of open files. On Windows a watched
/// folder is open too, and no folder above it can move, so a shift could be neither started from
/// its plan nor filed.
const WHOLE_TREES: bool = cfg!(any(target_os = "macos", windows));

/// Watches folders and sends each path that changed in one of them.
struct Watcher {
    inner: RecommendedWatcher,
    /// The folders whose changes are sent.
    named: Arc<Mutex<BTreeSet<PathBuf>>>,
    watched: BTreeSet<PathBuf>,
}

fn held(named: &Mutex<BTreeSet<PathBuf>>) -> MutexGuard<'_, BTreeSet<PathBuf>> {
    named.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The folders to place a watch on for `folders` to be covered: all of them, or, where one watch
/// covers a tree, those that no other is above.
fn watches(folders: &BTreeSet<PathBuf>, whole_trees: bool) -> BTreeSet<PathBuf> {
    let there = folders.iter().filter(|f| f.is_dir());
    if !whole_trees {
        return there.cloned().collect();
    }
    there
        .filter(|f| {
            !f.ancestors()
                .skip(1)
                .any(|above| folders.contains(above) && above.is_dir())
        })
        .cloned()
        .collect()
}

/// Whether a change at `path` is one in a named folder, or of the folder itself.
fn is_named(named: &BTreeSet<PathBuf>, path: &Path) -> bool {
    named.contains(path) || path.parent().is_some_and(|folder| named.contains(folder))
}

/// The adapter for watching folders: the system's file notifications.
pub struct Notifications;

impl FolderWatch for Notifications {
    fn start(&self, changed: Sender<PathBuf>) -> Result<Box<dyn Watching>, String> {
        Watcher::new(changed).map(|watcher| Box::new(watcher) as Box<dyn Watching>)
    }
}

impl Watcher {
    /// A watcher that sends every changed path to `changed`.
    ///
    /// # Errors
    /// The system's notifications cannot be opened.
    fn new(changed: Sender<PathBuf>) -> Result<Self, String> {
        let named = Arc::new(Mutex::new(BTreeSet::new()));
        let wanted = Arc::clone(&named);
        let inner =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| match event {
                Ok(e) => {
                    // More changed at once than the system kept: any named folder may have.
                    let lost = e.need_rescan().then(|| held(&wanted).clone());
                    for path in e.paths.into_iter().chain(lost.into_iter().flatten()) {
                        if WHOLE_TREES && !is_named(&held(&wanted), &path) {
                            continue;
                        }
                        // The receiver goes away only when the server stops.
                        if changed.send(path).is_err() {
                            return;
                        }
                    }
                }
                Err(e) => eprintln!("ns ui: a file notification failed: {e}"),
            })
            .map_err(|e| format!("the system's file notifications cannot be opened: {e}"))?;
        Ok(Self {
            inner,
            named,
            watched: BTreeSet::new(),
        })
    }
}

impl Watching for Watcher {
    /// Watch exactly `folders`: start on the new ones, stop on the ones gone. A folder that does
    /// not exist is not watched; it is watched once a later call names it and it exists.
    fn set(&mut self, folders: &BTreeSet<PathBuf>) {
        held(&self.named).clone_from(folders);
        let wanted = watches(folders, WHOLE_TREES);
        let gone: Vec<PathBuf> = self.watched.difference(&wanted).cloned().collect();
        for folder in gone {
            // A folder that was removed has lost its watch already.
            if let Err(e) = self.inner.unwatch(&folder) {
                if folder.is_dir() {
                    eprintln!("ns ui: no longer watching {} failed: {e}", folder.display());
                }
            }
            self.watched.remove(&folder);
        }
        let mode = if WHOLE_TREES {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        let new: Vec<PathBuf> = wanted.difference(&self.watched).cloned().collect();
        for folder in new {
            match self.inner.watch(&folder, mode) {
                Ok(()) => {
                    self.watched.insert(folder);
                }
                Err(e) => eprintln!("ns ui: watching {} failed: {e}", folder.display()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_watch_covers_a_tree_and_only_changes_in_named_folders_count() {
        let root = std::env::temp_dir().join(format!("ns-watch-{}", std::process::id()));
        let of = |p: &str| root.join(p);
        for folder in ["a/runs/one", "a/worktrees/code", "b"] {
            std::fs::create_dir_all(of(folder)).expect("the folders are made");
        }
        let named: BTreeSet<PathBuf> = ["a", "a/runs", "a/runs/one", "b", "gone"]
            .map(of)
            .into_iter()
            .collect();
        assert_eq!(watches(&named, true), BTreeSet::from([of("a"), of("b")]));
        assert_eq!(watches(&named, false).len(), 4);
        assert!(is_named(&named, &of("a/runs/one/punch-list.md")));
        assert!(is_named(&named, &of("a/worktrees")));
        assert!(!is_named(&named, &of("a/worktrees/code")));
        std::fs::remove_dir_all(&root).expect("the folders are removed");
    }
}
