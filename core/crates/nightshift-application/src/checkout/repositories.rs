//! The repositories a workspace folder holds: the ones found in it, the ones its owner chose, and
//! whether each chosen one is still there to work on.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::repositories::{is_name, name_for, recorded, Repository};

use crate::checkout::git;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::{records_folder, records_name};
use crate::system::fs::resolved;

/// A repository as its owner names it: its folder, and the name to call it by when it is not the
/// folder's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub name: Option<String>,
    pub path: String,
}

impl Chosen {
    /// `NAME=PATH`, or `PATH` alone. A folder whose own name holds `=` is written `./a=b`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        match text.split_once('=') {
            Some((name, path)) if is_name(name) => Self {
                name: Some(name.to_owned()),
                path: path.to_owned(),
            },
            _ => Self {
                name: None,
                path: text.to_owned(),
            },
        }
    }
}

/// The folders among `folder`'s immediate children that are neither hidden nor links.
fn folders(folder: &Path) -> std::io::Result<impl Iterator<Item = PathBuf>> {
    Ok(fs::read_dir(folder)?
        .filter_map(Result::ok)
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| {
            e.file_type()
                .is_ok_and(nightshift_domain::ports::files::Kind::is_dir)
        })
        .map(|e| e.path()))
}

/// Why Git does not work in the repository `folder` is in, or in the first such one among its
/// children: the repository, and Git's words.
#[must_use]
pub fn refused(folder: &Path) -> Option<(PathBuf, String)> {
    std::iter::once(folder.to_path_buf())
        .chain(folders(folder).into_iter().flatten())
        .find_map(|at| git::refused(&at).map(|why| (at, why)))
}

/// The repositories among `folder`'s immediate children that are neither hidden nor links, by
/// path, linked worktrees included.
///
/// # Errors
/// The folder cannot be read.
pub fn children(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = folders(folder)?
        .filter_map(|at| git::toplevel(&at))
        .collect();
    found.sort();
    found.dedup();
    Ok(found)
}

/// The independent repositories a workspace folder offers: one for each repository among its
/// children, its main checkout before a linked worktree of it.
#[must_use]
pub fn offered(folder: &Path) -> Vec<Repository> {
    let mut found = children(folder).unwrap_or_default();
    found.sort_by_key(|top| !top.join(git::GIT_FOLDER).holds_folder());
    let mut seen = Vec::new();
    let mut out: Vec<Repository> = found
        .iter()
        .filter(|top| {
            let shared = shared_folder(top);
            let new = !seen.contains(&shared);
            seen.push(shared);
            new
        })
        .filter_map(|top| top.file_name())
        .map(|name| {
            let path = name.to_string_lossy().into_owned();
            Repository {
                name: name_for(&path),
                path,
            }
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The Git folder all checkouts of the repository at `top` share.
fn shared_folder(top: &Path) -> Option<PathBuf> {
    git::common_dir(top).and_then(|dir| resolved(dir).ok())
}

/// The folder `path` of the workspace `folder`, resolved, when it is the top of a repository
/// inside it.
fn located(folder: &Path, path: &str) -> Result<PathBuf, String> {
    let written = folder.join(path);
    let shown = written.display();
    let top = resolved(&written)
        .map_err(|_| format!("{shown} is not there: it was moved, renamed or deleted"))?;
    let Ok(inside) = top.strip_prefix(folder) else {
        return Err(format!(
            "{shown} leads out of the workspace, to {}",
            top.display()
        ));
    };
    let records = records_folder(folder);
    if records != folder && top.starts_with(&records) {
        return Err(format!("{shown} is inside {}/", records_name(folder)));
    }
    let own = git::toplevel(&top).and_then(|t| resolved(t).ok());
    if inside.as_os_str().is_empty() || own.as_ref() != Some(&top) {
        return Err(git::refused(&top).map_or_else(
            || format!("{shown} is not the top folder of a Git repository in the workspace"),
            |why| format!("Git does not work in {shown}: {why}"),
        ));
    }
    Ok(top)
}

/// What keeps `all` from being worked on side by side: a name two of them share, however it is
/// capitalized, since it names a folder, or two checkouts of one repository.
fn clashes(all: &[(String, PathBuf)]) -> Vec<String> {
    let mut out = Vec::new();
    let shared: Vec<_> = all.iter().map(|(_, top)| shared_folder(top)).collect();
    for (at, (name, top)) in all.iter().enumerate() {
        for (before, (other, beside)) in all[..at].iter().enumerate() {
            if shared[at] == shared[before] {
                out.push(format!(
                    "{} and {} are the same repository; choose one of them",
                    beside.display(),
                    top.display()
                ));
            } else if other.eq_ignore_ascii_case(name) {
                out.push(format!(
                    "{} and {} are both named {name}; give one another name, as NAME=PATH",
                    beside.display(),
                    top.display()
                ));
            }
        }
    }
    out
}

/// `chosen` as the repositories of the workspace `folder`, which is resolved.
///
/// # Errors
/// Everything that is wrong with the choice, each in words a person reads.
pub fn choose(folder: &Path, chosen: &[Chosen]) -> Result<Vec<Repository>, Vec<String>> {
    if let Some(top) = git::toplevel(folder) {
        return Err(vec![format!(
            "{} lies in the Git repository {}; record it in repository mode",
            folder.display(),
            top.display()
        )]);
    }
    if chosen.is_empty() {
        return Err(vec![none_chosen(folder)]);
    }
    let mut wrong = Vec::new();
    let mut all = Vec::new();
    let mut repositories = Vec::new();
    for one in chosen {
        match located(folder, &one.path).and_then(|top| Ok((named(one, folder, &top)?, top))) {
            Ok((repository, top)) => {
                all.push((repository.name.clone(), top));
                repositories.push(repository);
            }
            Err(why) => wrong.push(why),
        }
    }
    wrong.extend(clashes(&all));
    if wrong.is_empty() {
        Ok(repositories)
    } else {
        Err(wrong)
    }
}

/// The choice `one`, found at `top`, as it is recorded.
fn named(one: &Chosen, folder: &Path, top: &Path) -> Result<Repository, String> {
    let path = top
        .strip_prefix(folder)
        .unwrap_or(top)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    if path.contains(['\n', '\r']) {
        return Err(format!("{path:?} has a line break in its name; rename it"));
    }
    let name = one
        .name
        .clone()
        .unwrap_or_else(|| name_for(path.rsplit('/').next().unwrap_or_default()));
    if !is_name(&name) {
        return Err(format!(
            "{} needs a name of letters, digits, dots, dashes and underscores, as NAME=PATH",
            top.display()
        ));
    }
    Ok(Repository { name, path })
}

/// What a workspace without a choice is told, with the repositories there are to choose from.
#[must_use]
pub fn none_chosen(folder: &Path) -> String {
    let found = offered(folder);
    if found.is_empty() {
        return format!("{} holds no Git repository to choose", folder.display());
    }
    let paths: Vec<&str> = found.iter().map(|r| r.path.as_str()).collect();
    format!(
        "no repository is chosen; {} holds {}: name each one its shifts work on with --repository",
        folder.display(),
        paths.join(", ")
    )
}

/// The repositories the item `id` of the site's punch list works in: none by name in a project with
/// one repository.
///
/// # Errors
/// The choice on record cannot be used, or the item names a repository that is not chosen.
pub fn scope_of(site: &Site, id: &str) -> Result<Vec<Repository>, String> {
    if crate::checkout::work_target::work_mode(site)
        != Some(crate::project::work_mode::WorkMode::Workspace)
    {
        return Ok(Vec::new());
    }
    let chosen = selected(site).map_err(|why| why.join("; "))?;
    let list = crate::shift::punch_file::text(site);
    let items = nightshift_domain::plan_records::plan("", &list, None).items;
    let item = items.into_iter().find(|i| i.id.as_deref() == Some(id));
    let body = item.map_or_default(|i| i.body);
    nightshift_domain::repositories::scope(&body, &chosen)
        .map(|of| of.into_iter().cloned().collect())
        .map_err(|why| format!("item {id}: {why}"))
}

/// The repositories recorded for the workspace, each checked to be there still.
///
/// # Errors
/// Everything that is wrong with the record, each in words a person reads.
pub fn selected(site: &Site) -> Result<Vec<Repository>, Vec<String>> {
    let text = site
        .path("work-target")
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let repositories = recorded(&text).map_err(|why| vec![why])?;
    if repositories.is_empty() {
        return Err(vec!["no repository is recorded for this workspace".into()]);
    }
    let folder = resolved(site.workspace())
        .map_err(|e| vec![format!("{}: {e}", site.workspace().display())])?;
    let mut wrong = Vec::new();
    let mut all = Vec::new();
    for one in &repositories {
        match located(&folder, &one.path) {
            Ok(top) => all.push((one.name.clone(), top)),
            Err(why) => wrong.push(format!("{}: {why}", one.name)),
        }
    }
    wrong.extend(clashes(&all));
    if wrong.is_empty() {
        Ok(repositories)
    } else {
        Err(wrong)
    }
}
