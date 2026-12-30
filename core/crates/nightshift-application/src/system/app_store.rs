//! The app's own store, opened when it is first needed.

use std::ops::Deref;
use std::path::{Path, PathBuf};

pub use nightshift_domain::ports::app_store::{
    CharacterChoice, KeptEvent, Line, Queued, Records, FILE, SETTINGS,
};

use super::ports;

/// An open store of a person's app folder.
pub struct AppStore(Box<dyn nightshift_domain::ports::app_store::AppStore>);

impl AppStore {
    /// Open the store in `folder`, making it when it is not there.
    ///
    /// # Errors
    /// It cannot be made or opened, with its path.
    pub fn open(folder: &Path) -> Result<Self, String> {
        ports().app_stores.open(folder).map(Self)
    }
}

impl Deref for AppStore {
    type Target = dyn nightshift_domain::ports::app_store::AppStore;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

/// The app's store, opened at its first use and then held, for a part of the app that keeps its
/// own connection to it.
pub struct Lazy {
    folder: PathBuf,
    store: std::sync::Mutex<Option<AppStore>>,
}

impl Lazy {
    /// The store in `folder`, not opened yet.
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            store: std::sync::Mutex::new(None),
        }
    }

    /// Do `work` with the store, opening it the first time.
    ///
    /// # Errors
    /// The store cannot be opened, or `work`'s own error.
    pub fn with<T>(&self, work: impl FnOnce(&AppStore) -> Result<T, String>) -> Result<T, String> {
        let mut store = self
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if store.is_none() {
            *store = Some(AppStore::open(&self.folder)?);
        }
        let open = store
            .as_ref()
            .ok_or_else(|| "the app's store did not open".to_owned())?;
        work(open)
    }
}
