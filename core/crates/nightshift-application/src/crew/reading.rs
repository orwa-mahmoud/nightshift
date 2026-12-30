//! What a Reviewer or a Judge reads, in place: the Builder's own worktrees before its work is
//! merged, the Coordinator's checkout for work it built itself or has merged, or every candidate's
//! worktrees. A reader owns none of them, so nothing that ends or restarts it touches one.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::shifts;
use nightshift_domain::reading::{parse, render, Read};
use nightshift_domain::shift_records::{agent_name, AgentRole};

use crate::checkout::checkouts::{self, Checkout};
use crate::checkout::git;
use crate::checkout::repositories;
use crate::checkout::revision;
use crate::crew::agents;
use crate::crew::competition;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;

/// The folder and checkouts the reader of `site` borrowed; nothing for anyone else.
fn borrowed(site: &Site) -> Option<(PathBuf, Vec<Read>)> {
    let file = site.path("reading").filter(|p| is_plain_file(p))?;
    let (folder, reads) = parse(&fs::read_to_string(file).ok()?);
    Some((PathBuf::from(folder), reads))
}

/// The checkouts the reader of `site` borrowed.
#[must_use]
pub fn of(site: &Site) -> Vec<Read> {
    borrowed(site).map_or_default(|(_, reads)| reads)
}

/// The folder the reader of `site` works from, while it is there.
#[must_use]
pub fn folder(site: &Site) -> Option<PathBuf> {
    borrowed(site)
        .map(|(dir, _)| dir)
        .filter(|dir| dir.holds_folder())
}

/// Record that the reader of `site` reads `reads`, as they stand now. Returns the folder it works
/// from.
///
/// # Errors
/// The record could not be written.
pub fn borrow(site: &Site, reads: &[Read]) -> std::io::Result<PathBuf> {
    let first = reads.first();
    let owner = first.map_or("", |r| r.owner.as_str());
    let paths: Vec<&Path> = reads
        .iter()
        .filter(|r| r.owner == owner)
        .map(|r| Path::new(r.path.as_str()))
        .collect();
    let folder = checkouts::holding(first.map_or("", |r| r.repository.as_str()), &paths)
        .unwrap_or_else(|| site.workspace().to_path_buf());
    let file = site
        .path("reading")
        .ok_or_else(|| std::io::Error::other("this layout keeps no record of what is read"))?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    crate::system::write::replace(&file, &render(&folder.display().to_string(), reads))?;
    Ok(folder)
}

/// The agents of `shift` that are at work reading one of `paths`.
#[must_use]
pub fn readers(site: &Site, shift: &str, paths: &[&Path]) -> Vec<String> {
    agents::of(site, shift)
        .into_iter()
        .filter(|name| {
            of(&site.for_shift(name))
                .iter()
                .any(|r| paths.contains(&Path::new(&r.path)))
        })
        .filter(|name| agents::busy(site, name))
        .collect()
}

/// `checkouts` of `owner` as they stand.
fn read(owner: &str, checkouts: Vec<Checkout>) -> Result<Vec<Read>, String> {
    checkouts
        .into_iter()
        .map(|c| {
            let w = c.worktree;
            if !w.path.holds_folder() {
                return Err(format!(
                    "the worktree {} of {owner} is not there",
                    w.path.display()
                ));
            }
            Ok(Read {
                owner: owner.to_owned(),
                repository: c.repository,
                revision: revision::of(&w.path)?,
                path: w.path.display().to_string(),
                branch: w.branch,
            })
        })
        .collect()
}

/// Whether `own` holds work that is not in `ours`, the shift's own checkouts.
fn unmerged(own: &Checkout, ours: &[Checkout]) -> Result<bool, String> {
    let w = &own.worktree;
    let Some(into) = ours.iter().find(|c| c.repository == own.repository) else {
        return Ok(true);
    };
    if w.path.holds_folder() && revision::dirty(&w.path)? {
        return Ok(true);
    }
    git::contains(
        &into.worktree.path,
        "HEAD",
        &format!("refs/heads/{}", w.branch),
    )
    .map(|in_| !in_)
}

/// The agent that builds `item` in `shift`: its Builder, or the one whose candidate was chosen.
#[must_use]
pub fn builder_of(site: &Site, shift: &str, item: &str, receipt: &str) -> Option<String> {
    let chosen = competition::load(&competition::file(site, receipt))
        .chosen()
        .and_then(|v| u32::try_from(v.take).ok());
    let role = chosen.map_or(AgentRole::Builder, AgentRole::Candidate);
    let name = agent_name(shift, role, item);
    shifts(site.state()).contains(&name).then_some(name)
}

/// What a review of `item`, whose receipt is `receipt`, reads now.
///
/// # Errors
/// A worktree that holds the work is gone, or a checkout cannot be read.
pub fn for_review(
    site: &Site,
    shift: &str,
    item: &str,
    receipt: &str,
) -> Result<Vec<Read>, String> {
    let ours = checkouts::worked(site)?;
    if let Some(builder) = builder_of(site, shift, item, receipt) {
        let own = checkouts::recorded(&site.for_shift(&builder))?;
        let mut waiting = false;
        for one in &own {
            waiting |= unmerged(one, &ours)?;
        }
        if waiting {
            return read(&builder, own);
        }
    }
    let scope = repositories::scope_of(site, item)?;
    read(
        shift,
        ours.into_iter()
            .filter(|c| c.repository.is_empty() || scope.iter().any(|r| r.name == c.repository))
            .collect(),
    )
}

/// What a Judge of the candidates for `item` reads now: every candidate's own worktrees.
///
/// # Errors
/// No candidate was built, or a candidate's worktree is gone or cannot be read.
pub fn for_judge(site: &Site, shift: &str, item: &str) -> Result<Vec<Read>, String> {
    let mut reads = Vec::new();
    for candidate in competition::agents(site, shift, item, false) {
        let own = checkouts::recorded(&site.for_shift(&candidate.agent))?;
        reads.extend(read(&candidate.agent, own)?);
    }
    if reads.is_empty() {
        return Err(format!("item {item} has no candidate to judge yet"));
    }
    Ok(reads)
}

/// The numbers the reviews of `item` in `shift` have, in order.
#[must_use]
pub fn reviews(site: &Site, shift: &str, item: &str) -> Vec<u32> {
    let mut all: Vec<u32> = agents::of(site, shift)
        .iter()
        .filter_map(|name| nightshift_domain::shift_records::agent_name_parts(name))
        .filter(|(_, _, of)| of == item)
        .filter_map(|(_, role, _)| match role {
            AgentRole::Review(n) => Some(n),
            _ => None,
        })
        .collect();
    all.sort_unstable();
    all
}

/// What review `number` of `item` in `shift` read.
#[must_use]
pub fn of_review(site: &Site, shift: &str, item: &str, number: u32) -> Vec<Read> {
    let name = agent_name(shift, AgentRole::Review(number), item);
    of(&site.for_shift(&name))
}

/// Whether every repository both read holds the same files in both.
#[must_use]
pub fn same_work(before: &[Read], now: &[Read]) -> bool {
    before.iter().all(|b| {
        now.iter()
            .find(|n| n.repository == b.repository)
            .is_none_or(|n| n.revision.same_files(&b.revision))
    })
}

/// Whether a reader finished what it was started for: its run ended by itself, not by a stop order
/// or a failure.
#[must_use]
pub fn finished(site: &Site, reader: &str) -> bool {
    let run = site.for_shift(reader);
    run.path("ended").is_some_and(|e| is_plain_file(&e))
        && !run.path("stop").is_some_and(|s| s.is_there())
        && agents::worker_result(site, reader, "exit").is_none_or(|code| code == "0")
}
