//! One workspace's state, resolved through the layout: the place every reader and writer asks
//! where a key lives.

use std::path::{Path, PathBuf};

use nightshift_domain::layout::{
    layout_version, runs, selected_run, Layout, LayoutTable, TableError,
};

use crate::state_dir::StateDir;

/// A workspace and its `.nightshift/` folder.
#[derive(Clone)]
pub struct Site {
    workspace: PathBuf,
    state: StateDir,
    table: LayoutTable,
    named_run: Option<String>,
    /// The personal keys the person's room moves out of the shared tree.
    moved: Vec<(String, PathBuf)>,
}

impl Site {
    /// The site of `workspace`, resolving per-run keys in `named_run` (as `NIGHTSHIFT_RUN`).
    ///
    /// # Errors
    /// A row of the shipped layout table that cannot be read.
    pub fn open(workspace: &Path, named_run: Option<String>) -> Result<Self, TableError> {
        let table = crate::layout_table()?;
        Ok(Self {
            workspace: workspace.to_path_buf(),
            state: StateDir::new(workspace.join(nightshift_domain::layout::STATE_FOLDER)),
            moved: crate::room::moved(workspace, &table),
            table,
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

    /// The absolute path of `key`, when this layout has it: where the person's room moves it, else
    /// where the layout keeps it.
    #[must_use]
    pub fn path(&self, key: &str) -> Option<PathBuf> {
        if let Some((_, moved)) = self.moved.iter().find(|(k, _)| k == key) {
            return Some(moved.clone());
        }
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

    /// The shift the selected run helps, when it is a helper run; `None` for a shift's own run.
    #[must_use]
    pub fn parent_run(&self) -> Option<String> {
        let run = self.selected_run().filter(|r| !r.is_empty())?;
        self.layout().helper_field(&run, "parent")
    }

    /// The site a command acts on: in a workspace that keeps runs, the run `named`, else the one
    /// `NIGHTSHIFT_RUN` names, else the only run.
    ///
    /// # Errors
    /// The state folder cannot be read, the name is not a run, or there are several runs or none
    /// and no name; the message says which and lists the runs.
    pub fn choose(ws: &Path, named: Option<String>) -> Result<Site, String> {
        let site = Self::open(ws, None).map_err(|e| e.to_string())?;
        if !site.keeps_runs() {
            return Ok(site);
        }
        let name = named.filter(|n| !n.is_empty()).or_else(|| {
            std::env::var("NIGHTSHIFT_RUN")
                .ok()
                .filter(|n| !n.is_empty())
        });
        let runs = runs(site.state());
        let list = runs.join(" ");
        match name {
            Some(n) => {
                let ok = nightshift_domain::layout::run_name_ok(&n)
                    && nightshift_domain::layout::run_dir(site.state(), &n)
                        .is_some_and(|r| site.state().root().join(r).is_dir());
                if ok {
                    Ok(site.for_run(&n))
                } else {
                    Err(format!(
                        "no run named {n}; runs: {}",
                        if list.is_empty() { "none" } else { &list }
                    ))
                }
            }
            None if runs.len() == 1 => Ok(site.for_run(&runs[0])),
            None if runs.is_empty() => Err("no runs yet; start a plan with ns start-run".into()),
            None => Err(format!(
                "several runs and none named; name one with --run: {list}"
            )),
        }
    }

    /// The same workspace, resolving per-run keys in `run`.
    #[must_use]
    pub fn for_run(&self, run: &str) -> Self {
        Self {
            workspace: self.workspace.clone(),
            state: self.state.clone(),
            table: self.table.clone(),
            named_run: Some(run.to_owned()),
            moved: self.moved.clone(),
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

    /// The site a hook works on for conversation `session`: a run already named stays named;
    /// otherwise the run whose session record names this conversation, while that run is armed
    /// and has not ended, else the one armed run no conversation has bound yet (the binding probe
    /// right after Start). With none of those the resolver's own rule stands: the only run, or no
    /// run, which leaves a hook on a workspace of several runs off every shift.
    #[must_use]
    pub fn for_session(&self, session: &str) -> Self {
        if self.named_run.as_deref().is_some_and(|n| !n.is_empty()) || !self.keeps_runs() {
            return self.clone();
        }
        let mut unbound: Vec<String> = Vec::new();
        for run in runs(&self.state) {
            let site = self.for_run(&run);
            let (Some(record), Some(armed)) = (site.path("session"), site.path("armed")) else {
                continue;
            };
            if !session.is_empty() && crate::state_dir::is_plain_file(&record) {
                let first = std::fs::read_to_string(&record).unwrap_or_default();
                let first = first.lines().next().unwrap_or("");
                if first.strip_suffix('\r').unwrap_or(first) == session && site.is_live() {
                    return site;
                }
            }
            let record_there = std::fs::symlink_metadata(&record).is_ok();
            if armed.is_file() && !record_there {
                unbound.push(run);
            }
        }
        if let [only] = unbound.as_slice() {
            return self.for_run(only);
        }
        self.clone()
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
