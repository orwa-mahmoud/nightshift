//! The planning records an earlier layout kept outside a plan's folder: one record a plan under
//! `staging/records/`, and the notebook every plan shared, `staging/plan-record.md`. This says
//! what each belongs to. [`settle`] files the ones of one shift with it.
//!
//! A record is a shift's only when it says so itself: the revision that shift works from, or the
//! shift's own folder. A name, a topic, an age or a plan that is no longer there proves nothing:
//! such a match is shown with the shifts it may be of, as is a discussion nobody closed.

use crate::record::said::{said, Listed, Said};
mod join;
mod read;
pub mod settle;
mod shifts;

use crate::system::fs;
use std::collections::BTreeSet;

use nightshift_domain::archive::links;
use nightshift_domain::fits::OLDER_RECORD;
use nightshift_domain::inbox;
use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::migrate::OLD_RECORDS_GUIDE;

use crate::filing::archive_files::PLAN_RECORD_CLOSED;
use crate::planning::plans;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::sharing::{self, Repo};

pub use shifts::{shifts, ShiftAt};

/// How many digits of its text's digest name an entry of the notebook.
const ENTRY_DIGITS: usize = 8;

/// Why a record the team's repository holds stays where it is.
fn team_holds() -> Said {
    said!(
        "teamHolds",
        "the repository the team shares holds it, so it is the team's, and only an edit made and committed there takes it out"
    )
}

/// Where an older planning record is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// The record of one plan, a file of its own.
    Record,
    /// One entry of the notebook: the line it starts on and what it is about.
    Entry { line: usize, topic: String },
}

/// What a record belongs to. Folders are relative to the state folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    /// The one shift whose folder this is.
    Shift(String),
    /// An entry about a shift that still has work to do.
    AtWork(String),
    /// A plan that waits to be started.
    Plan(String),
    /// Everyone who shares the repository that holds it.
    Team,
    /// It may be of one of these shifts, or of none, for the reason given.
    Unsure { why: Said, shifts: Vec<String> },
    /// Nothing that has started, with why.
    Open(Said),
}

/// One older planning record and what it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Older {
    /// The file that holds it, relative to the state folder.
    file: String,
    place: Place,
    text: String,
    pub owner: Owner,
}

/// Every older planning record something is to be said about: each plan record, and each entry of
/// the notebook that is open, or closed and a shift's.
///
/// # Errors
/// A record cannot be read, or Git cannot say what the project shares.
pub fn read(site: &Site) -> Result<Vec<Older>, String> {
    let mut all = everything(site)?;
    all.retain(|e| {
        e.is_record()
            || matches!(e.owner, Owner::Shift(_) | Owner::Unsure { .. })
            || !inbox::handled(&e.text, PLAN_RECORD_CLOSED)
    });
    Ok(all)
}

/// Every plan record and every entry of the notebook.
fn everything(site: &Site) -> Result<Vec<Older>, String> {
    let mut all = records(site)?;
    all.extend(entries(site)?);
    Ok(all)
}

/// The plan records that are the history of one shift, by their place. One that cannot be read is
/// named by [`read`].
#[must_use]
pub fn of_shifts(site: &Site) -> BTreeSet<String> {
    records(site)
        .unwrap_or_default()
        .iter()
        .filter(|o| o.shift().is_some())
        .map(Older::name)
        .collect()
}

/// The text of each notebook entry that may be filed with the shift at `group`: one that is its
/// own. A workspace that keeps one shift at a time has no other for an entry nothing names, so
/// there such a one goes along.
///
/// # Errors
/// As for [`read`].
pub fn of_group(site: &Site, group: &str) -> Result<BTreeSet<String>, String> {
    let one_shift = !site.keeps_shifts();
    Ok(entries(site)?
        .into_iter()
        .filter(|e| match &e.owner {
            Owner::Shift(dir) => dir == group,
            Owner::Open(_) => one_shift,
            Owner::Unsure { .. } => one_shift && e.concerns(group),
            Owner::Plan(_) | Owner::AtWork(_) | Owner::Team => false,
        })
        .map(|e| e.text)
        .collect())
}

/// The file at `rel` in the state folder, when it is a plain one.
fn text_at(site: &Site, rel: &str) -> Result<Option<String>, String> {
    let path = site.state().root().join(rel);
    if !is_plain_file(&path) {
        return Ok(None);
    }
    fs::read_to_string(&path)
        .map(Some)
        .map_err(|e| format!("{rel} cannot be read: {e}"))
}

/// The files under the state folder that the team's repository holds: what is there is the team's.
/// Records in a private backup are its owner's alone.
fn team_files(site: &Site) -> Result<BTreeSet<String>, String> {
    let repo = Repo::of(site.workspace());
    if repo.backup {
        return Ok(BTreeSet::new());
    }
    sharing::tracked(&repo)
}

/// The plan records in `staging/records/`, each with what it belongs to.
fn records(site: &Site) -> Result<Vec<Older>, String> {
    let Some(dir) = site.table().path_at(LAYOUT_VERSION, "plan-records") else {
        return Ok(Vec::new());
    };
    let names = shifts::files_in(&site.state().root().join(dir), ".md");
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let (known, team) = (shifts(site), team_files(site)?);
    let waiting = read::waiting(site, &known);
    let mut out = Vec::new();
    for name in names {
        let file = format!("{dir}/{name}");
        let Some(text) = text_at(site, &file)? else {
            continue;
        };
        let owner = if team.contains(&file) {
            Owner::Team
        } else {
            read::record(name.trim_end_matches(".md"), &text, &known, &waiting)
        };
        out.push(Older {
            file,
            place: Place::Record,
            text,
            owner,
        });
    }
    Ok(out)
}

/// The entries of the notebook, each with what it belongs to.
fn entries(site: &Site) -> Result<Vec<Older>, String> {
    let Some(file) = site.layout().relative("plan-record", "") else {
        return Ok(Vec::new());
    };
    let text = text_at(site, &file)?.unwrap_or_default();
    let book = inbox::read(&text);
    let found: Vec<(usize, String)> = book
        .entries()
        .filter(|(line, _)| book.rule.is_none_or(|rule| *line > rule))
        .map(|(line, text)| (line, text.clone()))
        .collect();
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let known = shifts(site);
    let waiting = read::waiting(site, &known);
    let team = team_files(site)?.contains(&file);
    Ok(found
        .into_iter()
        .map(|(line, text)| {
            let topic = read::topic(&text);
            let owner = if team {
                Owner::Team
            } else {
                read::entry((&text, &topic), &known, &waiting)
            };
            Older {
                file: file.clone(),
                place: Place::Entry { line, topic },
                text,
                owner,
            }
        })
        .collect())
}

impl Older {
    /// What a command names it by: its file, and for an entry of the notebook a digest of its
    /// words, which no longer names it once the entry is edited. Where its links point is no part of
    /// the name, since a migration points them at the new place of a record.
    #[must_use]
    pub fn name(&self) -> String {
        match self.place {
            Place::Record => self.file.clone(),
            Place::Entry { .. } => {
                let words = links(&self.text, |_| String::new());
                let digest = nightshift_domain::digest::sha256_hex(words.trim_end().as_bytes());
                format!("{}#{}", self.file, &digest[..ENTRY_DIGITS])
            }
        }
    }

    #[must_use]
    pub fn is_record(&self) -> bool {
        self.place == Place::Record
    }

    /// The folder of the one shift it belongs to.
    #[must_use]
    pub fn shift(&self) -> Option<&str> {
        match &self.owner {
            Owner::Shift(dir) => Some(dir),
            _ => None,
        }
    }

    /// Whether somebody has to read what it belongs to.
    #[must_use]
    pub fn unsure(&self) -> bool {
        matches!(self.owner, Owner::Unsure { .. })
    }

    /// Whether it is, or may be, of the shift in the folder `dir`.
    #[must_use]
    pub fn concerns(&self, dir: &str) -> bool {
        match &self.owner {
            Owner::Shift(one) => one == dir,
            Owner::Unsure { shifts, .. } => shifts.iter().any(|s| s == dir),
            _ => false,
        }
    }

    /// The record as a message names it.
    fn called(&self) -> Said {
        match &self.place {
            Place::Record => said!("olderRecord", "{file}", file = self.file),
            Place::Entry { line, topic } => said!(
                "olderEntry",
                "{file} line {line} \"{topic}\"",
                file = self.file,
                line = line,
                topic = topic
            ),
        }
    }

    /// The command that files it with the shift in the folder `dir`.
    #[must_use]
    pub fn command(&self, dir: &str) -> String {
        format!("ns repair archive --file '{}' --shift '{dir}'", self.name())
    }

    /// What it belongs to, and what happens to it or what the owner can do, in one line. `now`
    /// gives a shift's folder the name it has when the command is run.
    #[must_use]
    pub fn said(&self, now: &dyn Fn(&str) -> String) -> String {
        self.worded(now).text
    }

    /// What `said` says, with the words a page puts it in.
    #[must_use]
    pub fn worded(&self, now: &dyn Fn(&str) -> String) -> Said {
        let called = self.called();
        match &self.owner {
            Owner::Shift(dir) => said!(
                "olderOfShift",
                "{record} belongs to the shift in {shift}; ns repair archive --shift '{shift}' files it there",
                record = called,
                shift = now(dir)
            ),
            Owner::AtWork(dir) => said!(
                "olderAtWork",
                "{record} stays: the shift in {shift} still has work to do",
                record = called,
                shift = now(dir)
            ),
            Owner::Plan(plan) => said!(
                "olderOfPlan",
                "{record} stays: it belongs to the waiting plan {plan}",
                record = called,
                plan = plan
            ),
            Owner::Team => said!(
                "olderStays",
                "{record} stays: {why}",
                record = called,
                why = team_holds()
            ),
            Owner::Open(why) => said!(
                "olderStays",
                "{record} stays: {why}",
                record = called,
                why = why
            ),
            Owner::Unsure { why, shifts } => {
                let all = shifts
                    .iter()
                    .map(|dir| {
                        let shift = now(dir);
                        said!(
                            "olderFileWith",
                            "{command} adds it to the shift in {shift} and removes it from here",
                            command = self.command(&shift),
                            shift = shift
                        )
                    })
                    .collect();
                said!(
                    "olderUnsure",
                    "{record} is not placed: {why}. {choices}; {guide}",
                    record = called,
                    why = why,
                    choices = Listed::and(all, "; "),
                    guide = OLD_RECORDS_GUIDE
                )
            }
        }
    }
}

/// The record of `all` that a command calls `name`.
///
/// # Errors
/// None is called so, and the ones there are.
pub fn find<'a>(all: &'a [Older], name: &str) -> Result<&'a Older, String> {
    all.iter()
        .find(|older| older.name() == name)
        .ok_or_else(|| OLDER_RECORD.refusal(name, all.iter().map(Older::name)))
}

/// The shifts of `known` that `named` names: by folder, else by its last part.
#[must_use]
pub fn named<'s>(known: &'s [ShiftAt], named: &str) -> Vec<&'s ShiftAt> {
    let named = named.trim_matches('/');
    let exact: Vec<&ShiftAt> = known.iter().filter(|s| s.dir == named).collect();
    if exact.is_empty() {
        known.iter().filter(|s| s.name() == named).collect()
    } else {
        exact
    }
}

/// The folder of a waiting plan as a message names it.
fn plan_name(site: &Site, key: &str) -> String {
    plans::path_in(site, "plan-list", key)
        .and_then(|f| {
            let dir = f.parent()?.strip_prefix(site.state().root()).ok()?;
            Some(crate::project::paths::shown(dir))
        })
        .unwrap_or_else(|| key.to_owned())
}
