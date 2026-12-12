//! One workspace's state, resolved through the layout: the place every reader and writer asks
//! where a key lives.

use std::path::{Path, PathBuf};

use nightshift_domain::layout::{
    layout_version, runs, selected_run, Layout, LayoutTable, TableError,
};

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

    /// Whether this layout keeps each shift in its own run folder.
    #[must_use]
    pub fn keeps_runs(&self) -> bool {
        self.table
            .path_at(layout_version(&self.state), "punch-list")
            .is_some_and(|p| p.starts_with("runs/*/"))
    }

    /// The run per-run keys resolve in, when one is named or is the only one.
    #[must_use]
    pub fn selected_run(&self) -> Option<String> {
        selected_run(&self.state, self.named_run.as_deref())
    }

    /// The same workspace, resolving per-run keys in `run`.
    #[must_use]
    pub fn for_run(&self, run: &str) -> Self {
        Self {
            workspace: self.workspace.clone(),
            state: self.state.clone(),
            table: self.table.clone(),
            named_run: Some(run.to_owned()),
        }
    }

    /// Whether a shift is armed and has not ended: in the run named or the only run, or, with
    /// several runs and none named, in any of them.
    #[must_use]
    pub fn is_live(&self) -> bool {
        if self.keeps_runs() && self.selected_run().is_none() {
            return runs(&self.state)
                .iter()
                .any(|run| self.for_run(run).is_live());
        }
        let armed = self.path("armed").is_some_and(|a| a.is_file());
        let ended = self
            .path("ended")
            .is_some_and(|e| crate::state_dir::is_plain_file(&e));
        armed && !ended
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
