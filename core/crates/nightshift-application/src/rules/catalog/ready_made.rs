//! The ready-made entries every agent's copy of Nightshift shares: one folder of the person's own
//! Nightshift folder for each version kept, so agents that run different versions read the same
//! entries, those of the newest.

use std::path::{Path, PathBuf};

use nightshift_domain::catalog::{self as cat, Catalog};
use nightshift_domain::screens::Version;

use super::REGISTRY;
use crate::installed::plugin;
use crate::installed::updates::newer;
use crate::project::paths::user_folder;
use crate::rules::skills::copy_tree;
use crate::system::fs::{self, OnDisk as _};

/// The folder that holds a folder for each version.
const FOLDER: &str = "ready-made";
/// The folder of a version that holds the templates.
const TEMPLATES: &str = "templates";
/// How many versions stay: the newest, and the one a program may still have a file of open.
const KEPT: usize = 2;

/// The versions `folder` holds, the newest first.
fn versions(folder: &Path) -> Vec<String> {
    let mut held: Vec<(Version, String)> = fs::read_dir(folder).map_or_default(|entries| {
        entries
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter_map(|name| Some((Version::parse(&name)?, name)))
            .collect()
    });
    held.sort_by(|a, b| b.0.cmp(&a.0));
    held.into_iter().map(|(_, name)| name).collect()
}

/// The shared folder whose entries are newer than those of the copy at `root`.
fn newer_than(root: &Path) -> Option<PathBuf> {
    let folder = user_folder()?.join(FOLDER);
    let first = versions(&folder).into_iter().next()?;
    newer(&first, &plugin::version(root, None)).then(|| folder.join(first))
}

fn template_in(version: &Path, c: &Catalog) -> Option<PathBuf> {
    Some(
        version
            .join(TEMPLATES)
            .join(Path::new(&c.template).file_name()?),
    )
}

/// The folder of the ready-made entries of `c` for the copy at `root`: the newest shared ones, or
/// the copy's own when no newer version shared any.
pub(super) fn entries(root: &Path, c: &Catalog) -> PathBuf {
    newer_than(root)
        .map(|version| version.join(&c.name))
        .filter(|dir| dir.holds_folder())
        .unwrap_or_else(|| root.join(&c.shipped))
}

/// The ready-made template of `c` for the copy at `root`, chosen as [`entries`] chooses.
pub(super) fn template(root: &Path, c: &Catalog) -> PathBuf {
    newer_than(root)
        .and_then(|version| template_in(&version, c))
        .filter(|file| file.holds_file())
        .unwrap_or_else(|| root.join(&c.template))
}

/// Puts the ready-made entries of the copy at `root` in the shared folder, unless that version or a
/// newer one is there. The person's own entries are in other folders and are not touched. Whether
/// it wrote any.
///
/// # Errors
/// A file cannot be read or written, with its path.
pub fn share(root: &Path) -> Result<bool, String> {
    let version = plugin::version(root, None);
    let Some(folder) = user_folder().map(|own| own.join(FOLDER)) else {
        return Ok(false);
    };
    let held = versions(&folder);
    if Version::parse(&version).is_none()
        || held.iter().any(|v| *v == version || newer(v, &version))
    {
        return Ok(false);
    }
    // Written under a name no version has, so a reader never finds half of one.
    let draft = folder.join(format!(".{version}-{}", crate::system::env::process_id()));
    let to = folder.join(&version);
    if let Err(why) = filled(root, &draft) {
        return Err(match fs::remove_dir_all(&draft) {
            Err(e) if draft.is_there() => {
                format!("{why}; {} was not removed: {e}", draft.display())
            }
            _ => why,
        });
    }
    if let Err(e) = fs::rename(&draft, &to) {
        fs::remove_dir_all(&draft)
            .map_err(|e| format!("{} was not removed: {e}", draft.display()))?;
        // Another program put the same version there first.
        return if to.holds_folder() {
            Ok(false)
        } else {
            Err(format!("{} was not written: {e}", to.display()))
        };
    }
    for old in versions(&folder).iter().skip(KEPT) {
        let old = folder.join(old);
        fs::remove_dir_all(&old).map_err(|e| format!("{} was not removed: {e}", old.display()))?;
    }
    Ok(true)
}

/// Copies every catalog of the copy at `root`, and its templates, into the new folder `to`.
fn filled(root: &Path, to: &Path) -> Result<(), String> {
    let made = |dir: &Path| {
        fs::create_dir_all(dir).map_err(|e| format!("{} was not made: {e}", dir.display()))
    };
    made(&to.join(TEMPLATES))?;
    for c in cat::registry(REGISTRY) {
        let from = root.join(&c.shipped);
        if from.holds_folder() {
            let dir = to.join(&c.name);
            made(&dir)?;
            copy_tree(&from, &dir)?;
        }
        let from = root.join(&c.template);
        if let Some(file) = template_in(to, &c).filter(|_| from.holds_file()) {
            fs::copy(&from, &file).map_err(|e| {
                format!(
                    "copying {} to {} failed: {e}",
                    from.display(),
                    file.display()
                )
            })?;
        }
    }
    Ok(())
}

/// As [`share`], for a program whose own work does not depend on it: a failure goes to the error
/// stream, and the copy's own entries are read.
pub fn share_or_say(root: Option<&Path>) {
    if let Some(Err(why)) = root.map(share) {
        eprintln!("nightshift: the ready-made catalog entries were not shared with this computer's other agents: {why}");
    }
}
