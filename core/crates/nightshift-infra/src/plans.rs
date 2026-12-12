//! Named plans under the site's plans folder.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::naming::slug;
use nightshift_domain::plan;

use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::write;

/// What starting a plan did: wrote it, or kept the one already there.
#[derive(Debug, PartialEq, Eq)]
pub enum Started {
    Wrote(PathBuf),
    Kept(PathBuf),
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Start the plan `name` from the shipped punch-list template, with the workspace's paths written
/// in; a plan already under that name is kept as it is. The message says why a plan could not
/// be started, as `plan-new` says it.
///
/// # Errors
/// The site keeps no plan files, the name has nothing to name a file by, the plans folder or the
/// plan is not plain, or a write failed.
pub fn start_named(site: &Site, name: &str) -> Result<Started, String> {
    let dir = site.path("plans").ok_or("plan-new: this workspace keeps plans in its drafting table; ns migrate-state moves it to the layout with plan files")?;
    let template = crate::plugin::root()
        .map(|r| r.join("skills/nightshift/references/templates/punch-list.md"))
        .filter(|t| t.is_file());
    let template = template.ok_or("plan-new: no shipped punch-list template")?;
    let key = slug(name);
    if key.is_empty() {
        return Err(format!(
            "plan-new: {name} has no letters or digits to name a file by"
        ));
    }
    let folder = site.name("plans");
    let file = dir.join(format!("{key}.md"));
    if is_link(&dir) || (dir.exists() && !dir.is_dir()) {
        return Err(format!("plan-new: {folder} is not a folder"));
    }
    if file.exists() || is_link(&file) {
        if !is_plain_file(&file) {
            return Err(format!("plan-new: {folder}/{key}.md is not a plain file"));
        }
        return Ok(Started::Kept(file));
    }
    fs::create_dir_all(&dir).map_err(|_| format!("plan-new: could not create {folder}"))?;
    let workspace = site.workspace().display().to_string();
    let text = fs::read_to_string(&template)
        .map_err(|_| format!("plan-new: could not write {folder}/{key}.md"))?;
    let run = if site.keeps_runs() {
        None
    } else {
        Some(site.state().root().display().to_string())
    };
    let filled = plan::owner_template(&text, &workspace, run.as_deref());
    write::replace(&file, &plan::new_from_template(name, &filled))
        .map_err(|_| format!("plan-new: could not write {folder}/{key}.md"))?;
    Ok(Started::Wrote(file))
}
