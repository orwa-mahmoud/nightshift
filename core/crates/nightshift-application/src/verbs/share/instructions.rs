//! The rules, plans and catalogs a pull brings in, and what a start says of them.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::planning::drafts;
use crate::project::site::Site;
use crate::record::sharing::{self as git_sharing, Repo};
use nightshift_domain::sharing;
use nightshift_domain::sharing::Category;

use super::state::{pulled, Project};

/// How many changed files a start names before it counts the rest.
const NAMED: usize = 5;

/// Whether a shift could ever follow the tracked file `rel`: not the identity of a plan or a shift.
fn is_followed(p: &Project, rel: &str) -> bool {
    !["plan-identity", "shift-identity"].iter().any(|key| {
        p.pattern(key)
            .is_some_and(|(pat, _)| sharing::covers(&pat, rel))
    })
}

/// Every tracked file of a category that instructs a shift, with its category and
/// revision now. The drafting table is one once somebody typed in it; else it only lists the drafts.
pub(super) fn instructions(
    p: &Project,
    tracked: &BTreeSet<String>,
) -> Result<Vec<(String, Category, String)>, String> {
    let table = p.site.path("drafting-table");
    let mut out = Vec::new();
    for rel in tracked.iter().filter(|rel| is_followed(p, rel)) {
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
        if !path.holds_file() {
            continue;
        }
        let bytes =
            fs::read(&path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
        if table.as_ref() == Some(&path) && !drafts::has_typed(&String::from_utf8_lossy(&bytes)) {
            continue;
        }
        out.push((
            rel.clone(),
            category,
            nightshift_domain::digest::sha256_hex(&bytes),
        ));
    }
    Ok(out)
}

/// Whether a start of the plan or shift in `folder` goes by the instruction `rel`: anything but what
/// belongs to another plan or shift, or waits as a draft.
fn governs(p: &Project, folder: &str, rel: &str) -> bool {
    let own = format!("{folder}/");
    let elsewhere = ["plans", "shifts", "staging"].iter().any(|key| {
        p.pattern(key)
            .is_some_and(|(pat, _)| rel.starts_with(&format!("{pat}/")))
    });
    !elsewhere || (!folder.is_empty() && rel.starts_with(&own))
}

/// What a pull changed since the person's last start here, of what a start of the plan or shift in
/// `folder` (from the records folder; empty for none) goes by: one line that names it, `None` when
/// nothing did. With `told` those revisions are kept, so the next start names only what changes after.
///
/// # Errors
/// Git or the room cannot be read, or the room cannot be written; the line that says so.
pub fn changed_by_others(site: &Site, folder: &str, told: bool) -> Result<Option<String>, String> {
    changes(site, folder, told).map(told_of).map_err(|why| {
        format!("pulled the shared rules, plans and catalogs could not be checked: {why}")
    })
}

fn changes(site: &Site, folder: &str, told: bool) -> Result<Vec<String>, String> {
    if !Repo::of(site.workspace()).online {
        return Ok(Vec::new());
    }
    let p = Project::open(site.workspace())?;
    let tracked = git_sharing::tracked(&p.repo)?;
    let changed: Vec<(String, String)> = pulled(&p, &tracked)?
        .iter()
        .filter_map(|v| {
            Some((
                v["path"].as_str()?.to_owned(),
                v["revision"].as_str()?.to_owned(),
            ))
        })
        .filter(|(rel, _)| governs(&p, folder, rel))
        .collect();
    let names = changed.iter().map(|(rel, _)| rel.clone()).collect();
    if told && !changed.is_empty() {
        if let Some(room) = crate::planning::room::folder(p.site.workspace()) {
            let mut seen = crate::planning::room::accepted(&room)?;
            seen.extend(changed);
            crate::planning::room::record_accepted(&room, &seen)?;
        }
    }
    Ok(names)
}

/// The files others changed since the person's last start, of those a start of the work in `folder`
/// follows, for a page to name before it starts.
///
/// # Errors
/// Git or the records could not be read.
pub fn followed_changes(site: &Site, folder: &str) -> Result<Vec<String>, String> {
    changes(site, folder, false)
}

/// The line of a start that names `names`.
fn told_of(mut names: Vec<String>) -> Option<String> {
    let rest = names.split_off(names.len().min(NAMED)).len();
    if names.is_empty() {
        return None;
    }
    let more = if rest == 0 {
        String::new()
    } else {
        format!(" and {rest} more, which ns share lists")
    };
    Some(format!(
        "pulled others wrote or changed what this start follows since your last one here: {}{more}",
        names.join(", ")
    ))
}

/// The shared instructions that stand at the revision the person last started on, and their room.
pub(super) fn own_instructions(p: &Project) -> Result<Option<(PathBuf, Vec<String>)>, String> {
    let Some(room) = crate::planning::room::folder(p.site.workspace()) else {
        return Ok(None);
    };
    let accepted = crate::planning::room::accepted(&room)?;
    let own = instructions(p, &git_sharing::tracked(&p.repo)?)?
        .into_iter()
        .filter(|(rel, _, revision)| accepted.get(rel) == Some(revision))
        .map(|(rel, _, _)| rel)
        .collect();
    Ok(Some((room, own)))
}

/// Keep the instructions in `own` as ones the person knows, which only they cleaned since.
pub(super) fn keep_known(p: &Project, own: Option<(PathBuf, Vec<String>)>) -> Result<(), String> {
    let Some((room, own)) = own else {
        return Ok(());
    };
    let mut accepted = crate::planning::room::accepted(&room)?;
    let before = accepted.clone();
    for (rel, _, revision) in instructions(p, &git_sharing::tracked(&p.repo)?)? {
        if own.contains(&rel) {
            accepted.insert(rel, revision);
        }
    }
    if accepted == before {
        return Ok(());
    }
    crate::planning::room::record_accepted(&room, &accepted)
}
