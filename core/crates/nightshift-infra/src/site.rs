//! One workspace's state, resolved through the layout: the place every reader and writer asks
//! where a key lives.

use std::path::{Path, PathBuf};

use nightshift_domain::layout::{Layout, LayoutTable, TableError};

use crate::state_dir::StateDir;

/// A workspace and its `.nightshift/` folder.
pub struct Site {
    workspace: PathBuf,
    state: StateDir,
    table: LayoutTable,
    named_run: Option<String>,
}

impl Site {
    /// The site of `workspace`, resolving per-run keys in `named_run` (as `NIGHTSHIFT_RUN`).
    ///
    /// # Errors
    /// A row of the shipped layout table that cannot be read.
    pub fn open(workspace: &Path, named_run: Option<String>) -> Result<Self, TableError> {
        Ok(Self {
            workspace: workspace.to_path_buf(),
            state: StateDir::new(workspace.join(".nightshift")),
            table: crate::layout_table()?,
            named_run,
        })
    }

    #[must_use]
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    #[must_use]
    pub fn state(&self) -> &StateDir {
        &self.state
    }

    #[must_use]
    pub fn table(&self) -> &LayoutTable {
        &self.table
    }

    #[must_use]
    pub fn layout(&self) -> Layout<'_> {
        Layout {
            table: &self.table,
            view: &self.state,
            named_run: self.named_run.as_deref(),
        }
    }

    /// The absolute path of `key`, when this layout has it.
    #[must_use]
    pub fn path(&self, key: &str) -> Option<PathBuf> {
        self.layout()
            .relative(key, "")
            .map(|rel| self.state.root().join(rel))
    }

    /// The path of `key` as a message names it, `.nightshift/<path>`.
    #[must_use]
    pub fn name(&self, key: &str) -> String {
        format!(
            ".nightshift/{}",
            self.layout()
                .relative(key, "")
                .unwrap_or_else(|| key.to_owned())
        )
    }
}
