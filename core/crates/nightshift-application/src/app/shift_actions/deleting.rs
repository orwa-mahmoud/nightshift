//! What deleting a paused or finished shift would take, and the delete itself, done by
//! `ns delete-shift`.

use std::path::Path;

use serde_json::{json, Value};

use super::{args, object, Invalid};
use crate::app::shifts::Shift;
use crate::app::verbs;
use crate::app::verbs::VerbError;
use crate::filing::delete_shift::{self, Asked, Preview};
use crate::project::site::Site;

/// What deleting `shift` would take.
///
/// # Errors
/// The shift cannot be deleted, with why.
pub fn preview(project: &Path, shift: &Shift) -> Result<Preview, String> {
    let site = Site::open(project, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.display()))?;
    delete_shift::preview(&site, &shift.live_name)
}

/// The preview as the contract shapes it.
#[must_use]
pub fn preview_json(preview: &Preview) -> Value {
    json!({
        "name": preview.name,
        "title": preview.title,
        "atWork": preview.at_work,
        "worktrees": preview.worktrees.iter().map(|w| json!({
            "path": w.path,
            "branch": w.branch,
            "uncommitted": w.uncommitted,
        })).collect::<Vec<_>>(),
        "branches": preview.branches.iter().map(|b| json!({
            "name": b.name,
            "merged": b.merged,
            "into": b.into,
            "commitsLost": b.commits_lost,
        })).collect::<Vec<_>>(),
        "stays": preview.stays.iter().map(|s| json!({
            "kind": s.kind,
            "path": s.path,
            "said": s.said,
        })).collect::<Vec<_>>(),
    })
}

/// What the owner ticked, as a request names it.
///
/// # Errors
/// A field that cannot take its value.
pub fn parse_delete(body: &Value) -> Result<Asked, Invalid> {
    let fields = object(
        body,
        &[
            "name",
            "worktrees",
            "uncommitted",
            "branches",
            "shownUncommitted",
        ],
    )?;
    let name = fields
        .get("name")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .ok_or_else(|| Invalid("name".into()))?
        .to_owned();
    let uncommitted = texts(fields.get("uncommitted"), "uncommitted")?;
    let shown = shown_files(fields.get("shownUncommitted"))?;
    if !uncommitted.is_empty() && shown.is_empty() {
        return Err(Invalid("shownUncommitted".into()));
    }
    Ok(Asked {
        name,
        worktrees: texts(fields.get("worktrees"), "worktrees")?,
        uncommitted,
        branches: texts(fields.get("branches"), "branches")?,
        shown,
    })
}

fn texts(list: Option<&Value>, field: &str) -> Result<Vec<String>, Invalid> {
    let Some(list) = list else {
        return Ok(Vec::new());
    };
    list.as_array()
        .ok_or_else(|| Invalid(field.into()))?
        .iter()
        .map(|word| {
            word.as_str()
                .map(str::to_owned)
                .ok_or_else(|| Invalid(field.into()))
        })
        .collect()
}

fn shown_files(list: Option<&Value>) -> Result<Vec<(String, Vec<String>)>, Invalid> {
    let Some(list) = list else {
        return Ok(Vec::new());
    };
    list.as_array()
        .ok_or_else(|| Invalid("shownUncommitted".into()))?
        .iter()
        .map(|one| {
            let fields = one
                .as_object()
                .ok_or_else(|| Invalid("shownUncommitted".into()))?;
            let path = fields
                .get("path")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
                .ok_or_else(|| Invalid("shownUncommitted".into()))?
                .to_owned();
            let files = texts(fields.get("files"), "shownUncommitted")?;
            Ok((path, files))
        })
        .collect()
}

/// Delete `shift` as `asked` says.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn delete(project: &Path, shift: &Shift, asked: &Asked) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let mut a = args(&[
        "delete-shift",
        "--project",
        &path,
        "--shift",
        &shift.live_name,
        "--name",
        &asked.name,
    ]);
    for worktree in &asked.worktrees {
        a.extend(["--worktree".to_owned(), worktree.clone()]);
    }
    for path in &asked.uncommitted {
        a.extend(["--uncommitted".to_owned(), path.clone()]);
    }
    for (path, files) in &asked.shown {
        a.extend(["--shown-uncommitted".to_owned(), path.clone()]);
        for file in files {
            a.extend(["--shown-file".to_owned(), file.clone()]);
        }
    }
    for branch in &asked.branches {
        a.extend(["--branch".to_owned(), branch.clone()]);
    }
    verbs::run_accepted_on(&shift.live_name, project, &a, |c| c == 0).map(drop)
}
