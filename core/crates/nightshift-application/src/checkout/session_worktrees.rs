//! The worktrees in the project's worktrees folder that a session made with Git itself. Each is on
//! record like the ones Nightshift makes: with the shift that was seen at work in it or, while none
//! is known, beside the project's own figure. Nightshift never takes such a worktree away.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::hardhat_text::only_reads;
use nightshift_domain::layout::WORKTREES_FOLDER;
use nightshift_domain::repositories::name_for;

use crate::checkout::checkouts;
use crate::checkout::git::GIT_FOLDER;
use crate::checkout::project_disk;
use crate::checkout::project_worktrees::{self, Run};
use crate::host::hardhat;
use crate::host::hook_io::{self, HookInput};
use crate::project::paths::{resolved_as_far, shown};
use crate::project::site::Site;
use crate::project::workspace;
use crate::record::records;
use crate::record::records_move::{checkouts as in_folder, Checkout};
use crate::rules::rule_change::of_shift;
use crate::system::write;

/// The layout key of the folder with a record for each one a shift works in.
const RECORD: &str = "session-worktrees";
/// The folder of the records no shift is known for, beside the project's figure.
const UNCLAIMED: &str = "worktrees";

/// The records of those the run whose runtime folder is `runtime` was seen at work in.
#[must_use]
pub fn claimed_in(runtime: &Path) -> Vec<PathBuf> {
    checkouts::records_of(&runtime.join(RECORD))
}

/// The records of those no shift was seen in, as last looked for.
#[must_use]
pub fn unclaimed(site: &Site) -> Vec<PathBuf> {
    unclaimed_folder(site).map_or_default(|folder| checkouts::records_of(&folder))
}

/// The records of those the site's shift was seen at work in.
#[must_use]
pub fn claimed(site: &Site) -> Vec<PathBuf> {
    of_shift(site)
        .path(RECORD)
        .map_or_default(|folder| checkouts::records_of(&folder))
}

/// The runs a worktree may be of when its `record` is of one no shift is known for; `None` for any
/// other record.
#[must_use]
pub fn could_be_of(record: &Path) -> Option<Vec<Run>> {
    let folder = record.parent()?;
    if !folder.ends_with(UNCLAIMED) {
        return None;
    }
    let site = Site::open(&workspace::owner_of(record)?, None).ok()?;
    if unclaimed_folder(&site)? != folder {
        return None;
    }
    project_worktrees::runs(&site)
        .inspect_err(|e| eprintln!("ns: the shifts of {} were not read: {e}", folder.display()))
        .ok()
}

fn unclaimed_folder(site: &Site) -> Option<PathBuf> {
    site.path(project_disk::PLACE)
        .map(|folder| folder.join(UNCLAIMED))
}

fn folder(site: &Site) -> PathBuf {
    site.state().root().join(WORKTREES_FOLDER)
}

/// Every worktree in the project's worktrees folder that no record of Nightshift's own names.
fn made_by_sessions(site: &Site) -> Result<Vec<Checkout>, String> {
    let folder = folder(site);
    let mut found = in_folder(&folder, &folder)?;
    if found.is_empty() {
        return Ok(found);
    }
    let own: Vec<PathBuf> = project_worktrees::made(site)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|place| place.path)
        .collect();
    found.retain(|one| !own.contains(&resolved_as_far(&one.at)));
    Ok(found)
}

/// Those of them that no shift, live or filed, was seen at work in.
fn without_a_shift(site: &Site) -> Result<Vec<Checkout>, String> {
    let mut found = made_by_sessions(site)?;
    if found.is_empty() {
        return Ok(found);
    }
    let claimed: Vec<PathBuf> = project_worktrees::runs(site)
        .map_err(|e| e.to_string())?
        .iter()
        .flat_map(|run| claimed_in(&run.runtime))
        .filter_map(|record| records::field(&record, "path"))
        .map(|path| resolved_as_far(Path::new(&path)))
        .collect();
    found.retain(|one| !claimed.contains(&resolved_as_far(&one.at)));
    Ok(found)
}

/// Whether the project has one that no shift was seen in, so that any shift may be the one it is of.
///
/// # Errors
/// The worktrees folder or the records cannot be read.
pub fn is_any_unclaimed(site: &Site) -> Result<bool, String> {
    without_a_shift(site).map(|found| !found.is_empty())
}

/// Keeps a record of each that no shift was seen in, and drops the records of the others.
///
/// # Errors
/// The worktrees cannot be looked for, or a record cannot be written.
pub fn keep_unclaimed(site: &Site) -> Result<(), String> {
    let Some(kept) = unclaimed_folder(site) else {
        return Ok(());
    };
    let found = without_a_shift(site)?;
    let records: Vec<PathBuf> = found.iter().map(|one| kept.join(name(site, one))).collect();
    for old in checkouts::records_of(&kept) {
        if !records.contains(&old) {
            write::drop_path(&old).map_err(|e| format!("{}: {e}", old.display()))?;
        }
    }
    found
        .iter()
        .zip(&records)
        .try_for_each(|(one, record)| keep(one, record))
}

/// The name of the record of `one`: its path in the worktrees folder.
fn name(site: &Site, one: &Checkout) -> String {
    let inside = one.at.strip_prefix(folder(site)).unwrap_or(&one.at);
    name_for(&shown(inside))
}

/// Writes the record of `one`, unless it is there.
fn keep(one: &Checkout, record: &Path) -> Result<(), String> {
    if record.is_named() {
        return Ok(());
    }
    let checkout = one
        .common
        .parent()
        .filter(|_| one.common.ends_with(GIT_FOLDER))
        .unwrap_or(&one.common);
    let written = record
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| records::set(record, "checkout", &checkout.display().to_string()))
        .and_then(|()| records::set(record, "path", &one.at.display().to_string()));
    written.map_err(|e| format!("{}: {e}", record.display()))
}

/// Keeps with the site's shift each of these worktrees that the tool call `input` worked in: it ran
/// from there, wrote a file there, or ran a command that names it and does more than read.
///
/// # Errors
/// The worktrees cannot be looked for, or a record cannot be written.
pub fn note(site: &Site, host: &str, input: &HookInput) -> Result<(), String> {
    let folder = folder(site);
    let call = Call::of(site, host, input);
    if !folder.holds_folder() || !call.is_in(&folder) {
        return Ok(());
    }
    let shift = of_shift(site);
    let Some(kept) = shift.path(RECORD) else {
        return Ok(());
    };
    made_by_sessions(site)?
        .iter()
        .filter(|one| call.is_in(&one.at))
        .try_for_each(|one| keep(one, &kept.join(name(site, one))))
}

/// Where a tool call worked.
struct Call {
    /// The folder it ran from and the file it wrote.
    places: Vec<PathBuf>,
    /// The command, when it does more than read.
    command: String,
    workspace: PathBuf,
}

impl Call {
    fn of(site: &Site, host: &str, input: &HookInput) -> Self {
        let is_shell = hook_io::listed(host, "SHELL_TOOLS", &input.tool);
        let mut places = vec![PathBuf::from(&input.cwd)];
        if !input.file_path.is_empty() && !hardhat::only_reads_files(&input.tool) {
            places.push(Path::new(&input.cwd).join(&input.file_path));
        }
        Self {
            places: places.iter().map(|at| resolved_as_far(at)).collect(),
            command: if is_shell && !only_reads(&input.command) {
                input.command.replace('\\', "/")
            } else {
                String::new()
            },
            workspace: site.workspace().to_path_buf(),
        }
    }

    fn is_in(&self, folder: &Path) -> bool {
        let real = resolved_as_far(folder);
        let inside = folder.strip_prefix(&self.workspace).ok();
        self.places.iter().any(|at| at.starts_with(&real))
            || [Some(folder), Some(real.as_path()), inside]
                .into_iter()
                .flatten()
                .any(|spelled| self.names(&shown(spelled)))
    }

    /// Whether the command names `path`, and not only one whose name begins the same.
    fn names(&self, path: &str) -> bool {
        !path.is_empty()
            && self.command.match_indices(path).any(|(at, _)| {
                self.command[at + path.len()..]
                    .chars()
                    .next()
                    .is_none_or(|next| !next.is_alphanumeric() && !matches!(next, '-' | '_' | '.'))
            })
    }
}
