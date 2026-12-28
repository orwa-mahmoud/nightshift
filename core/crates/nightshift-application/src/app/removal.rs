//! Deleting everything Nightshift keeps for a project and taking it off the person's list: what that
//! would take and what stays, and the delete itself, which `ns purge-workspace` makes through the same
//! [`purge`](crate::filing::purge).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::checkout::provision;
use crate::filing::purge::{Found, Kept, Purge, Purged, Refused};
use crate::planning::drafts;
use crate::project::paths::{resolved_as_far, shown};
use crate::project::projects::{self as project_list, Change, Listed};
use crate::project::site::Site;
use crate::record::records_move::{in_use_besides, shifts_at_work};
use crate::system::process::Processes;
use nightshift_domain::decision::State as Standing;

use super::contract::value;
use super::look_up::{decisions_of, plain, shifts, unreadable};
use super::plans;
use super::projects::{self, State, Summary, TroubleKind};
use super::records::filed_without_list;
use super::shifts::{ReceiptKind, Shift};

/// Why a purge did not run, or did not get to its end with an answer.
#[derive(Debug)]
pub enum PurgeError {
    /// No listed project has that id.
    NotFound,
    /// Nothing was touched: the contract's word for why, and what a purge would take now.
    Refused { why: &'static str, removal: Value },
    /// The list or the records cannot be read; nothing was touched.
    Unreadable(String),
}

/// Why nothing of a project can be deleted: the contract's word, and the projects that need the
/// folder.
struct WhyNot {
    word: &'static str,
    used_by: Vec<PathBuf>,
}

impl WhyNot {
    fn new(key: &str) -> Self {
        Self {
            word: value("REMOVAL_WHY_NOT", key),
            used_by: Vec::new(),
        }
    }
}

impl From<Refused> for WhyNot {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Another(_) | Refused::OutOfReach(_) => Self::new("recordsGone"),
            Refused::Unsafe(_) | Refused::Unknown { .. } => Self::new("unsafe"),
            Refused::NotRecords(_) => Self::new("notRecords"),
            Refused::Needed { by, .. } => Self {
                used_by: by,
                ..Self::new("usedByOthers")
            },
        }
    }
}

/// One project of the list.
struct Project {
    summary: Summary,
    /// Its other folders on the list.
    others: Vec<String>,
}

impl Project {
    /// The listed project `id`; `None` when none has that id.
    fn read(id: &str) -> Result<Option<Self>, String> {
        let Some(summary) = projects::by_id(id)? else {
            return Ok(None);
        };
        let others = Listed::read()?
            .project(&summary.path)
            .map_or_default(|project| project.also.clone());
        Ok(Some(Self { summary, others }))
    }

    /// Where its records are, or were; `None` when they are not its own to delete.
    fn found(&self) -> Option<Found> {
        let own = Path::new(&self.summary.path);
        let others: Vec<PathBuf> = self.others.iter().map(PathBuf::from).collect();
        let found = said(Found::of(own, &others).map_err(|e| e.to_string()))?;
        (found.workspace() == resolved_as_far(own)).then_some(found)
    }

    /// The purge of the records it has now.
    fn purge(&self) -> Result<Purge, WhyNot> {
        match self.summary.state {
            State::Ready | State::Older => {}
            State::Missing => return Err(WhyNot::new("missing")),
            State::NotSetUp => return Err(WhyNot::new("notSetUp")),
            State::LinkWaits => return Err(WhyNot::new("linkWaits")),
            State::RecordsGone => {
                let trouble = self.summary.records.trouble.as_ref();
                let is_link = trouble.is_some_and(|t| t.kind == TroubleKind::BadLink);
                return Err(WhyNot::new(if is_link { "badLink" } else { "recordsGone" }));
            }
        }
        let found = self.found().ok_or_else(|| WhyNot::new("badLink"))?;
        let folder = found.records().display().to_string();
        found.confirmed(&folder).map_err(|why| {
            log(&why.to_string());
            WhyNot::from(why)
        })
    }

    /// What a purge would take now and what stays, a `ProjectRemoval`.
    fn removal(&self) -> Result<Value, String> {
        let purge = match self.purge() {
            Ok(purge) => purge,
            Err(why) => return Ok(self.nothing(&why)),
        };
        let site = site_of(&purge)?;
        if has_open_install(&site) {
            return Ok(self.nothing(&WhyNot::new("installOpen")));
        }
        let found = purge.found();
        let every = said(shifts(&self.summary, &Processes::listed_once()));
        let unsaved: Vec<Value> = found
            .unsaved()
            .iter()
            .map(|work| json!({ "branch": work.branch, "path": shown(&work.path) }))
            .collect();
        Ok(json!({
            "records": shown(found.records()),
            "whyNot": null,
            "usedBy": [],
            "folders": self.others,
            "shared": said(found.is_shared()).unwrap_or_default(),
            "counts": self.counts(&site, every.as_deref()),
            "atWork": self.at_work(&site, every.as_deref().unwrap_or_default()),
            "unsaved": unsaved,
            "kept": folders_kept(&found.kept()),
        }))
    }

    /// The `ProjectRemoval` of a project that has nothing to delete.
    fn nothing(&self, why: &WhyNot) -> Value {
        let used_by: Vec<Value> = why.used_by.iter().map(|path| named(path)).collect();
        json!({
            "records": null, "whyNot": why.word, "usedBy": used_by, "folders": self.others,
            "shared": false,
            "counts": {
                "shifts": null, "archived": null, "plans": null, "drafts": null, "decisions": null,
                "receipts": null,
            },
            "atWork": [], "unsaved": [], "kept": [],
        })
    }

    /// How many of each kind of record there are, a `RemovalCounts`. `every` is each shift, `None`
    /// when they could not be read.
    fn counts(&self, site: &Site, every: Option<&[Shift]>) -> Value {
        let folder = Path::new(&self.summary.path);
        let sum = |of: fn(&Shift) -> usize| every.map(|all| all.iter().map(of).sum::<usize>());
        let plans = plans::plans(folder).map_err(|e| unreadable(&self.summary, "plans", e));
        let open = decisions_of(&self.summary).map(|all| {
            all.iter()
                .filter(|d| d.state == Standing::Open && !d.archived)
                .count()
        });
        let bare =
            said(filed_without_list(folder).map_err(|e| unreadable(&self.summary, "archive", e)));
        let with_bare =
            |listed: Option<usize>, more: fn((usize, usize)) -> usize| Some(listed? + more(bare?));
        json!({
            "shifts": sum(|shift| usize::from(shift.archive.is_none())),
            "archived": with_bare(sum(|shift| usize::from(shift.archive.is_some())), |(folders, _)| folders),
            "plans": said(plans).map(|all| all.len()),
            "drafts": said(drafts_in(site)),
            "decisions": said(open),
            "receipts": with_bare(sum(receipts_of), |(_, receipts)| receipts),
        })
    }

    /// The shifts at work, each a `RemovalShift` titled as `every` has it.
    fn at_work(&self, site: &Site, every: &[Shift]) -> Vec<Value> {
        let shown_as = |working: &Site| {
            let name = working.selected_shift().unwrap_or_default();
            let shift = every
                .iter()
                .find(|shift| shift.archive.is_none() && shift.live_name == name);
            let title = shift
                .map(|shift| plain(&shift.title))
                .into_iter()
                .chain([name.clone(), self.summary.name.clone()])
                .find(|title| !title.is_empty());
            json!({ "id": shift.map_or(name, |shift| shift.id.clone()), "title": title })
        };
        shifts_at_work(site)
            .iter()
            .map(|(working, _)| shown_as(working))
            .collect()
    }

    /// A refusal for the contract's reason `key`; nothing was touched.
    fn refused(&self, key: &str) -> PurgeError {
        self.removal()
            .map_or_else(PurgeError::Unreadable, |removal| PurgeError::Refused {
                why: value("PURGE_REFUSALS", key),
                removal,
            })
    }

    /// The purge of its records in `folder`, the one the person was shown. The folder can be gone by
    /// now: a purge that was cut short after it is finished the same way.
    fn confirmed(&self, folder: &str) -> Result<Purge, PurgeError> {
        let changed = || self.refused("changed");
        let purge = self
            .found()
            .filter(|found| found.is_there() || found.is_gone())
            .and_then(|found| found.confirmed(folder).ok())
            .ok_or_else(changed)?;
        if !purge.found().is_there() {
            return Ok(purge);
        }
        let site = site_of(&purge).map_err(PurgeError::Unreadable)?;
        if has_open_install(&site) {
            return Err(changed());
        }
        if !shifts_at_work(&site).is_empty() {
            return Err(self.refused("atWork"));
        }
        if let Some(why) = in_use_besides(&site) {
            log(&format!("{folder} was not deleted: {why}"));
            return Err(self.refused("busy"));
        }
        Ok(purge)
    }

    /// Takes every folder of the project off the list. The other folders were the project by their
    /// links, so each is taken off by itself once those are gone.
    fn take_off(&self) -> Result<(), String> {
        for path in std::iter::once(&self.summary.path).chain(&self.others) {
            if Listed::read()?.project(path).is_some() {
                project_list::change(Change::Remove, path)?;
            }
        }
        Ok(())
    }
}

/// What the project `id` would lose by a purge and what stays, a `ProjectRemoval`; `None` when no
/// listed project has that id.
///
/// # Errors
/// The person's list cannot be read, or the layout the records are kept in.
pub fn of(id: &str) -> Result<Option<Value>, String> {
    Project::read(id)?
        .map(|project| project.removal())
        .transpose()
}

/// Deletes the records of the project `id`, which are in `folder` as the person was shown, then takes
/// the project off the list: a `PurgeResponse`. While something is left the project stays on the
/// list, and the same call finishes it.
///
/// # Errors
/// No such project, or the reason nothing was touched.
pub fn purge(id: &str, folder: &str) -> Result<Value, PurgeError> {
    let project = Project::read(id)
        .map_err(PurgeError::Unreadable)?
        .ok_or(PurgeError::NotFound)?;
    let purge = project.confirmed(folder)?;
    let deleted = shown(purge.found().records());
    let done = purge.delete().map_err(|why| {
        log(&why.to_string());
        project.refused("changed")
    })?;
    let mut left = what_is_left(&done);
    if left.is_empty() {
        if let Err(why) = project.take_off() {
            log(&format!(
                "{deleted} is deleted, and its project is still listed: {why}"
            ));
            left.push(the_list());
        }
    }
    Ok(json!({ "deleted": deleted, "kept": folders_kept(&done.kept), "left": left }))
}

/// Everything `done` could not delete, by path, each reason in the log.
fn what_is_left(done: &Purged) -> Vec<String> {
    let mut left = Vec::new();
    for one in done.left.iter().chain(&done.links) {
        let path = shown(&one.path);
        log(&format!("{path} was not deleted: {}", one.why));
        left.push(path);
    }
    if let Some(why) = &done.listed {
        log(&format!("the project list still names the folder: {why}"));
        left.push(the_list());
    }
    left
}

/// The person's project list, by path.
fn the_list() -> String {
    project_list::list_file().map_or_default(|file| shown(&file))
}

/// The site of the records `purge` deletes.
fn site_of(purge: &Purge) -> Result<Site, String> {
    Site::open(purge.found().workspace(), None).map_err(|e| e.to_string())
}

/// Whether an install that was begun for one of the site's shifts is not settled: its record tells
/// how to undo it.
fn has_open_install(site: &Site) -> bool {
    site.each_shift().iter().any(provision::is_open)
}

/// The receipts a shift wrote for its items.
fn receipts_of(shift: &Shift) -> usize {
    let its = shift.receipts.iter();
    its.filter(|r| r.kind == ReceiptKind::Receipt).count()
}

/// How many drafts and ideas wait in the records of `site`.
fn drafts_in(site: &Site) -> Result<usize, String> {
    if let Some(Err(e)) = drafts::folder(site).map(crate::system::fs::read_dir) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(format!("the drafts cannot be read: {e}"));
        }
    }
    let waiting = drafts::waiting(site);
    Ok(waiting.drafts + waiting.ideas)
}

/// The folders that stay, by path. A link Git tracks is one of the project's own files.
fn folders_kept(kept: &[Kept]) -> Vec<String> {
    kept.iter()
        .filter(|one| !matches!(one, Kept::Link(_)))
        .map(|one| shown(one.path()))
        .collect()
}

/// A project as a removal names it.
fn named(path: &Path) -> Value {
    let path = shown(path);
    json!({ "name": nightshift_domain::project::name(&path), "path": path })
}

fn log(why: &str) {
    eprintln!("ns ui: {why}");
}

/// What was read. What could not be is `None`, never nothing found, and the log says why.
fn said<T>(read: Result<T, String>) -> Option<T> {
    read.map_err(|why| log(&why)).ok()
}
