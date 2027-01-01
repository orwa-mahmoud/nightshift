//! Being told when something in a folder of records changes.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use nightshift_domain::ports::folder_watch::Watching;

use super::ports;

/// Watches folders and sends each path that changed in one of them.
pub struct Watcher(Box<dyn Watching>);

impl Watcher {
    /// A watcher that sends every changed path to `changed`.
    ///
    /// # Errors
    /// The system's notifications cannot be opened.
    pub fn new(changed: Sender<PathBuf>) -> Result<Self, String> {
        ports().folder_watch.start(changed).map(Self)
    }

    /// Watch exactly `folders`: start on the new ones, stop on the ones gone. The folders `left_out`
    /// hold none of them, and far more changes in them than a screen shows.
    pub fn set(&mut self, folders: &BTreeSet<PathBuf>, left_out: &BTreeSet<PathBuf>) {
        self.0.set(folders, left_out);
    }
}
