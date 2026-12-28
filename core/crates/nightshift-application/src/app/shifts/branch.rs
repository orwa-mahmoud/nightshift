//! The branch a shift works on, and what changed there.

use std::path::{Path, PathBuf};

use crate::checkout::checkouts;
use crate::checkout::git::PLAIN_DIFF;
use crate::checkout::work_target::Worktree;
use crate::shift::shift_branch;
use crate::shift::shift_branch::NamedBy;
use nightshift_domain::shift_records as records;

use super::{one, Role, Shift};
use crate::app::records::{in_folder, layout, text, RecordError};

/// The branch a shift works on, who named it, and what the person said about its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub named_by: NamedBy,
    pub instruction: Option<String>,
}

/// The branch `shift` works on; `None` for an agent and for a shift with no branch on record. A
/// workspace's repositories share one name.
///
/// # Errors
/// The shift's records cannot be read.
pub fn branch(shift: &Shift) -> Result<Option<Branch>, RecordError> {
    if shift.role != Role::Shift {
        return Ok(None);
    }
    let table = layout()?;
    let at = |key: &str| in_folder(&table, &shift.dir, key);
    let only = at("shift-worktree")?;
    let record = checkouts::records_in(only.parent().unwrap_or(&shift.dir))
        .into_iter()
        .next();
    let worktree = record.as_deref().and_then(on_record);
    let record = record.map(|file| text(&file)).transpose()?.flatten();
    let file = at("shift-branch")?;
    let Some(found) = records::shift_branch(record.as_deref(), text(&file)?.as_deref()) else {
        return Ok(None);
    };
    let name = worktree.map_or(found.branch, |w| w.branch);
    let (named_by, instruction) = shift_branch::named_by(&at("branch-choice")?, &file);
    Ok(Some(Branch {
        name,
        named_by,
        instruction,
    }))
}

/// The worktree the file `record` names, its branch under the name it has now.
fn on_record(record: &Path) -> Option<Worktree> {
    Worktree::read(record)
        .ok()
        .flatten()
        .filter(|w| !w.branch.is_empty())
}

/// What a shift changed on its branch since it started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub branch: String,
    pub base: String,
    pub stat: String,
    pub patch: String,
}

/// Why a shift shows no diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoDiff {
    /// The shift's records name no branch.
    NoBranch,
    /// Git could not read `branch` in `folder`; `why` is Git's own report.
    Unreadable {
        branch: String,
        folder: PathBuf,
        why: String,
    },
}

/// The shift's diff, or why there is none. A workspace's is that of each repository in turn, every
/// path under its repository's name.
///
/// # Errors
/// No such shift, or its records cannot be read.
pub fn diff(project: &Path, shift_id: &str) -> Result<Result<Diff, NoDiff>, RecordError> {
    let (shift, _) = one(project, shift_id)?;
    let table = layout()?;
    let only = in_folder(&table, &shift.dir, "shift-worktree")?;
    let runtime = only.parent().unwrap_or(&shift.dir);
    let several: Vec<PathBuf> = checkouts::records_in(runtime)
        .into_iter()
        .filter(|record| *record != only)
        .collect();
    if several.is_empty() {
        let worktree = text(&only)?;
        let branch = text(&in_folder(&table, &shift.dir, "shift-branch")?)?;
        return Ok(
            match records::shift_branch(worktree.as_deref(), branch.as_deref()) {
                Some(at) => diff_of(project, &named_now(at, &only), ""),
                None => Err(NoDiff::NoBranch),
            },
        );
    }
    let mut all: Option<Diff> = None;
    for record in several {
        let name = record
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let Some(at) = records::shift_branch(text(&record)?.as_deref(), None) else {
            continue;
        };
        let one = match diff_of(project, &named_now(at, &record), &name) {
            Ok(one) => one,
            Err(why) => return Ok(Err(why)),
        };
        let base = format!("{name} {}", one.base.chars().take(7).collect::<String>());
        let stat = format!("{name}\n{}", one.stat);
        match &mut all {
            None => all = Some(Diff { base, stat, ..one }),
            Some(sum) => {
                sum.base.push_str(", ");
                sum.base.push_str(&base);
                sum.stat.push('\n');
                sum.stat.push_str(&stat);
                sum.patch.push_str(&one.patch);
            }
        }
    }
    Ok(all.ok_or(NoDiff::NoBranch))
}

/// `at` with the name its branch has now, as the worktree the file `record` names is on it.
fn named_now(mut at: records::ShiftBranch, record: &Path) -> records::ShiftBranch {
    if let Some(w) = on_record(record) {
        at.branch = w.branch;
    }
    at
}

/// The diff of the branch `at`, with the paths in its patch under `repository` when it is named.
fn diff_of(project: &Path, at: &records::ShiftBranch, repository: &str) -> Result<Diff, NoDiff> {
    let cwd = at
        .checkout
        .as_deref()
        .map_or_else(|| project.to_path_buf(), PathBuf::from);
    // The whole of each answer: the person reads the full patch and an agent pages through it.
    let git = |args: &[&str]| -> Result<String, String> {
        crate::checkout::git::exchange(&cwd, args, &[], |code| code == 0)
            .map(|(_, out)| String::from_utf8_lossy(&out).into_owned())
    };
    let read = || -> Result<Diff, String> {
        let base = match at.base.clone() {
            Some(b) => b,
            None => git(&["merge-base", "HEAD", &at.branch])?.trim().to_owned(),
        };
        let range = format!("{base}...{}", at.branch);
        let patch = if repository.is_empty() {
            git(&[PLAIN_DIFF.as_slice(), &[range.as_str()]].concat())?
        } else {
            let (from, to) = (
                format!("--src-prefix=a/{repository}/"),
                format!("--dst-prefix=b/{repository}/"),
            );
            git(&[PLAIN_DIFF.as_slice(), &[from.as_str(), &to, &range]].concat())?
        };
        Ok(Diff {
            branch: at.branch.clone(),
            base: base.clone(),
            stat: git(&["diff", "--stat", &range])?,
            patch,
        })
    };
    read().map_err(|why| NoDiff::Unreadable {
        branch: at.branch.clone(),
        folder: cwd.clone(),
        why,
    })
}
