//! A council's way to a plan's text: read it, and write an edit through `ns plan-write`.

use std::path::Path;

use crate::planning::plans as folders;
use crate::project::person::{self, Nameless};

use super::super::{plans, records, verbs};

/// A plan's text and the revision it is at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanText {
    pub text: String,
    pub revision: String,
}

/// How a write went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    /// Written, at this revision.
    Saved(String),
    /// The plan had moved on from the revision the write was made on; this is it now.
    Stale(PlanText),
}

/// Where a council reads and writes its plan, and records the owner's decisions. A plan is named
/// by its folder, its title or its identity.
pub trait PlanFiles: Send + Sync {
    /// The identity the plan `key` keeps through every name it gets and into its shift, given one
    /// now when it has none. `None` when no plan and no shift is called that.
    ///
    /// # Errors
    /// The project's records cannot be read, or the identity cannot be written.
    fn identity(&self, project: &Path, key: &str) -> Result<Option<String>, String>;
    /// The folder's name of the waiting plan with that identity, when it still waits.
    ///
    /// # Errors
    /// The project's records cannot be read.
    fn key_of(&self, project: &Path, identity: &str) -> Result<Option<String>, String>;
    /// What the plan is called now, by its folder's name or its identity: while it waits, and once
    /// it is a shift, live or filed. `None` when no plan and no shift is that one.
    ///
    /// # Errors
    /// The project's records cannot be read.
    fn title(&self, project: &Path, plan: &str) -> Result<Option<String>, String>;
    /// # Errors
    /// No such plan, or it cannot be read.
    fn read(&self, project: &Path, key: &str) -> Result<PlanText, String>;
    /// Replace the plan's text, only while it is still at `base`.
    ///
    /// # Errors
    /// The write cannot be made for any reason but a newer revision.
    fn write(&self, project: &Path, key: &str, base: &str, text: &str) -> Result<Written, String>;
    /// Record the decision `by` made on the plan's record.
    ///
    /// # Errors
    /// The record cannot be written.
    fn decide(&self, project: &Path, key: &str, by: &str, note: &str) -> Result<(), String>;
}

/// The plan files as `ns` keeps them: read from the plans folder, written through `plan-write`,
/// and decisions recorded through `plan-record`.
pub struct NsPlans;

fn site(project: &Path) -> Result<crate::project::site::Site, String> {
    plans::site(project).map_err(|e| format!("{e:?}"))
}

/// The plan's folder, by the name every copy of `ns` finds it by.
fn folder(project: &Path, key: &str) -> Result<String, String> {
    folders::find(&site(project)?, key)
        .map(|w| w.key)
        .ok_or_else(|| format!("no plan {key} waits"))
}

impl PlanFiles for NsPlans {
    fn identity(&self, project: &Path, key: &str) -> Result<Option<String>, String> {
        let site = site(project)?;
        if let Some(w) = folders::find(&site, key) {
            let given = w.ensure_identity(&site);
            return given
                .map(|i| Some(i.id))
                .map_err(|e| format!("writing the identity of the plan {} failed: {e}", w.key));
        }
        Ok(nightshift_domain::layout::shifts(site.state())
            .iter()
            .filter_map(|shift| Some((shift, folders::of_shift(&site, shift)?)))
            .find(|(shift, plan)| plan.left(key) || plan.folders.is_empty() && *shift == key)
            .map(|(_, plan)| plan.id))
    }

    fn key_of(&self, project: &Path, identity: &str) -> Result<Option<String>, String> {
        Ok(folders::of_identity(&site(project)?, identity).map(|w| w.key))
    }

    fn title(&self, project: &Path, plan: &str) -> Result<Option<String>, String> {
        let site = site(project)?;
        if let Some(waiting) = folders::find(&site, plan) {
            return Ok(Some(waiting.title(&site)));
        }
        records::title_of_started(project, plan).map_err(|e| format!("{e:?}"))
    }

    fn read(&self, project: &Path, key: &str) -> Result<PlanText, String> {
        let rel = plans::plan_path(project, key).map_err(|e| format!("{e:?}"))?;
        let text = crate::shift::punch_file::read(&project.join(&rel))
            .map_err(|e| format!("reading the plan {rel} failed: {e}"))?;
        Ok(PlanText {
            revision: crate::planning::plan_record::revision(&text),
            text,
        })
    }

    fn write(&self, project: &Path, key: &str, base: &str, text: &str) -> Result<Written, String> {
        let plan = folder(project, key)?;
        let from = crate::system::env::temp_dir().join(format!(
            "ns-council-{}-{}.md",
            crate::system::env::process_id(),
            crate::record::ids::random_id()
        ));
        crate::system::fs::write(&from, text)
            .map_err(|e| format!("writing {} failed: {e}", from.display()))?;
        let args = [
            "plan-write".to_owned(),
            "--project".to_owned(),
            project.display().to_string(),
            "--plan".to_owned(),
            plan,
            "--revision".to_owned(),
            base.to_owned(),
            "--from".to_owned(),
            from.display().to_string(),
        ];
        let ran = verbs::run_accepted(project, &args, &[], |c| c == 0 || c == 1);
        if let Err(e) = crate::system::fs::remove_file(&from) {
            eprintln!("ns ui: the council's draft {} stayed: {e}", from.display());
        }
        let out = ran.map_err(|e| format!("{e:?}"))?;
        if let Some(rev) = out
            .lines()
            .find_map(|l| l.strip_prefix("ok written revision "))
        {
            return Ok(Written::Saved(rev.trim().to_owned()));
        }
        if out.lines().any(|l| l.starts_with("current ")) {
            return self.read(project, key).map(Written::Stale);
        }
        Err(format!("ns plan-write refused: {}", out.trim()))
    }

    fn decide(&self, project: &Path, key: &str, by: &str, note: &str) -> Result<(), String> {
        let by = match person::acting(&site(project)?, "") {
            Ok(who) => who.person,
            Err(Nameless::Nobody) => by.to_owned(),
            Err(nameless) => {
                return Err(format!("{}; {}", nameless.what(), nameless.repair()));
            }
        };
        let args = [
            "plan-record".to_owned(),
            "--project".to_owned(),
            project.display().to_string(),
            "--plan".to_owned(),
            folder(project, key)?,
            "--action".to_owned(),
            "decided".to_owned(),
            "--by".to_owned(),
            by,
            "--note".to_owned(),
            note.to_owned(),
        ];
        verbs::run_accepted(project, &args, &[], |c| c == 0)
            .map(drop)
            .map_err(|e| format!("{e:?}"))
    }
}
