//! The system's own file notifications for a set of folders, each watched on its own and not
//! below it: a records folder can sit beside worktrees that hold whole code trees, which are not
//! records and would cost a watch per folder.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

/// Watches folders and sends each path that changed in one of them.
pub struct Watcher {
    inner: RecommendedWatcher,
    watched: BTreeSet<PathBuf>,
}

impl Watcher {
    /// A watcher that sends every changed path to `changed`.
    ///
    /// # Errors
    /// The system's notifications cannot be opened.
    pub fn new(changed: Sender<PathBuf>) -> Result<Self, String> {
        let inner =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| match event {
                Ok(e) => {
                    for path in e.paths {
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
            watched: BTreeSet::new(),
        })
    }

    /// Watch exactly `folders`: start on the new ones, stop on the ones gone. A folder that does
    /// not exist is not watched; it is watched once a later call names it and it exists.
    pub fn set(&mut self, folders: &BTreeSet<PathBuf>) {
        let gone: Vec<PathBuf> = self.watched.difference(folders).cloned().collect();
        for folder in gone {
            // A folder that was removed has lost its watch already.
            if let Err(e) = self.inner.unwatch(&folder) {
                if folder.is_dir() {
                    eprintln!("ns ui: no longer watching {} failed: {e}", folder.display());
                }
            }
            self.watched.remove(&folder);
        }
        let new: Vec<PathBuf> = folders
            .iter()
            .filter(|f| !self.watched.contains(*f) && f.is_dir())
            .cloned()
            .collect();
        for folder in &new {
            match self.inner.watch(folder, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    self.watched.insert(folder.clone());
                }
                Err(e) => eprintln!("ns ui: watching {} failed: {e}", folder.display()),
            }
        }
    }
}
