//! What a verb that reads one shift was asked, for the verbs that take `--project`, `--shift`,
//! `--json` and nothing else, and the site they read.

use std::path::{Path, PathBuf};

use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

/// The project, the shift and the shape of the answer a command names.
pub(super) struct Asked {
    pub(super) project: PathBuf,
    /// The shift `--shift` names, else the one the environment does.
    pub(super) shift: Option<String>,
    /// Whether the answer is to be JSON.
    pub(super) json: bool,
}

/// Reads the arguments of a verb. `json` says whether it can answer in JSON. `None` when they ask
/// for the usage.
///
/// # Errors
/// An option without its value, or one the verb does not take.
pub(super) fn asked(args: &[String], json: bool) -> Result<Option<Asked>, String> {
    let mut asked = Asked {
        project: super::default_project(),
        shift: super::named_shift(),
        json: false,
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--project" => asked.project = value()?.into(),
            "--shift" => asked.shift = Some(value()?.clone()),
            "--json" if json => asked.json = true,
            "-h" | "--help" => return Ok(None),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(Some(asked))
}

/// The site of the shift `named` in the workspace `project` belongs to.
///
/// # Errors
/// The folder or its records cannot be read, or there is no such shift.
pub(super) fn site_of(project: &Path, named: Option<String>) -> Result<Site, String> {
    let host = nightshift_infra::paths::resolved(project)
        .map_err(|_| format!("cannot cd to {}", project.display()))?;
    let workspace = workspace_root(&host).map_err(|e| e.to_string())?;
    let site = Site::open(&workspace, named)
        .map_err(|e| format!("the layout table cannot be read: {e}"))?;
    super::check_shift(&site)?;
    Ok(site)
}
