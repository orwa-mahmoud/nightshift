//! The instructions a pull brings in, held back until a person accepts them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::fits::INSTRUCTION;
use nightshift_domain::layout::shift_of;
use nightshift_domain::sharing;
use nightshift_domain::sharing::Category;
use nightshift_infra::drafts;
use nightshift_infra::sharing::{self as git_sharing, Repo};
use nightshift_infra::shifts::Brought;
use serde_json::Value;

use super::state::{pulled, state, Project};

/// Whether a shift of this clone could ever follow the tracked file `rel`: not a plan's identity,
/// and nothing of a shift another clone started, which goes on only there.
fn is_followed(p: &Project, brought: &Brought, rel: &str) -> bool {
    let is = |key: &str| {
        p.pattern(key)
            .is_some_and(|(pat, _)| sharing::covers(&pat, rel))
    };
    !is("plan-identity")
        && !is("shift-identity")
        && !shift_of(rel).is_some_and(|name| brought.has(&p.site, name))
}

/// Every tracked file of a category that instructs a shift of this clone, with its category and
/// revision now. The drafting table is one once somebody typed in it; else it only lists the drafts.
pub(super) fn instructions(
    p: &Project,
    tracked: &BTreeSet<String>,
) -> Result<Vec<(String, Category, String)>, String> {
    let brought = Brought::to(&p.site)?;
    let table = p.site.path("drafting-table");
    let mut out = Vec::new();
    for rel in tracked.iter().filter(|rel| is_followed(p, &brought, rel)) {
        let Some(category) = Category::ALL
            .into_iter()
            .filter(|c| c.instructs())
            .find(|c| {
                c.keys()
                    .iter()
                    .filter_map(|k| p.pattern(k))
                    .any(|(pat, _)| sharing::covers(&pat, rel))
            })
        else {
            continue;
        };
        let path = p.site.state().root().join(rel);
        if !path.is_file() {
            continue;
        }
        let bytes =
            fs::read(&path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
        if table.as_ref() == Some(&path) && !drafts::has_typed(&String::from_utf8_lossy(&bytes)) {
            continue;
        }
        out.push((rel.clone(), category, sharing::revision(&bytes)));
    }
    Ok(out)
}

/// The pulled instructions the start of a shift must not bind before the person accepts them:
/// each path and why.
///
/// # Errors
/// Git or the room cannot be read.
pub fn unaccepted(project: &Path) -> Result<Vec<String>, String> {
    if !Repo::of(project).online {
        return Ok(Vec::new());
    }
    let p = Project::open(project)?;
    let tracked = git_sharing::tracked(&p.repo)?;
    Ok(pulled(&p, &tracked)?
        .iter()
        .map(|v| v["path"].as_str().unwrap_or_default().to_owned())
        .collect())
}

/// Record the person's acceptance of the pulled instructions `named` (every one when none is
/// named), and answer the sharing that stands after it.
///
/// # Errors
/// A path named that is not a pulled instruction, or the room cannot be written.
pub(in crate::verbs) fn accept(p: &Project, named: &[String]) -> Result<Value, String> {
    let room = nightshift_infra::room::folder(p.site.workspace())
        .ok_or("the person has no Nightshift folder to keep a room in")?;
    let tracked = git_sharing::tracked(&p.repo)?;
    let now: BTreeMap<String, String> = instructions(p, &tracked)?
        .into_iter()
        .map(|(rel, _, rev)| (rel, rev))
        .collect();
    let mut accepted = nightshift_infra::room::accepted(&room)?;
    let wanted: Vec<String> = if named.is_empty() {
        now.keys().cloned().collect()
    } else {
        named.iter().map(|n| p.typed(n)).collect::<Result<_, _>>()?
    };
    for rel in wanted {
        let rev = now
            .get(&rel)
            .ok_or_else(|| INSTRUCTION.refusal(&rel, now.keys()))?;
        accepted.insert(rel, rev.clone());
    }
    nightshift_infra::room::record_accepted(&room, &accepted)?;
    state(p)
}

/// The shared instructions that stand at the revision the person accepted, and their room.
pub(super) fn own_instructions(p: &Project) -> Result<Option<(PathBuf, Vec<String>)>, String> {
    let Some(room) = nightshift_infra::room::folder(p.site.workspace()) else {
        return Ok(None);
    };
    let accepted = nightshift_infra::room::accepted(&room)?;
    let own = instructions(p, &git_sharing::tracked(&p.repo)?)?
        .into_iter()
        .filter(|(rel, _, revision)| accepted.get(rel) == Some(revision))
        .map(|(rel, _, _)| rel)
        .collect();
    Ok(Some((room, own)))
}

/// Keep the person's acceptance of the instructions in `own`, which only they cleaned since.
pub(super) fn keep_accepted(
    p: &Project,
    own: Option<(PathBuf, Vec<String>)>,
) -> Result<(), String> {
    let Some((room, own)) = own else {
        return Ok(());
    };
    let mut accepted = nightshift_infra::room::accepted(&room)?;
    let before = accepted.clone();
    for (rel, _, revision) in instructions(p, &git_sharing::tracked(&p.repo)?)? {
        if own.contains(&rel) {
            accepted.insert(rel, revision);
        }
    }
    if accepted == before {
        return Ok(());
    }
    nightshift_infra::room::record_accepted(&room, &accepted)
}
