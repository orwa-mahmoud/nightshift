//! Being told when something in a folder changes.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

/// The system's notices of changed files.
pub trait FolderWatch: Send + Sync {
    /// Start watching, with no folder yet; each path that changes goes to `changed`.
    ///
    /// # Errors
    /// The system's notices cannot be opened.
    fn start(&self, changed: Sender<PathBuf>) -> Result<Box<dyn Watching>, String>;
}

/// A watch that runs until it is dropped.
pub trait Watching: Send {
    /// Watch exactly these folders, each without the folders inside it.
    fn set(&mut self, folders: &BTreeSet<PathBuf>);
}
