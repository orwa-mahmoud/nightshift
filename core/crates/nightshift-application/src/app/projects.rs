//! The person's projects: the folders on their project list, each with its state.

use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::project::paths::shown;
use crate::project::projects::{self, Change, Did, Listed, Project};
use crate::project::site::Site;
use crate::project::workspace::{self, records_name, ChosenBy, WorkspaceError};
use crate::record::records_move::{self, Way};
use crate::record::said::Words;
use crate::rules::catalog::copies;
use nightshift_domain::state_kind::StateKind;
use serde_json::Value;

use super::contract::value;
use super::{folders, verbs};

/// Whether a listed folder can be worked in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The folder holds Nightshift's records.
    Ready,
    /// It holds the records of an earlier version, which have to be migrated first.
    Older,
    /// The folder is gone.
    Missing,
    /// The folder exists but has no records yet.
    NotSetUp,
    /// The folder chosen for its records cannot be used.
    RecordsGone,
    /// Its link leads outside it and waits for the person to accept it.
    LinkWaits,
}

impl State {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Older => "older",
            Self::Missing => "missing",
            Self::NotSetUp => "not-set-up",
            Self::RecordsGone => "records-gone",
            Self::LinkWaits => "link-waits",
        }
    }
}

/// Why the folder chosen for a project's records cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TroubleKind {
    /// It is not there.
    Gone,
    /// The project's link does not name one folder.
    BadLink,
    /// The project's link leads outside it, and the person has not accepted it.
    Unaccepted,
}

impl TroubleKind {
    /// The word the app's contract has for it.
    #[must_use]
    pub fn word(self) -> &'static str {
        value(
            "RECORDS_TROUBLES",
            match self {
                Self::Gone => "gone",
                Self::BadLink => "badLink",
                Self::Unaccepted => "unaccepted",
            },
        )
    }
}

/// What is wrong with a project's records folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    pub kind: TroubleKind,
    /// What is wrong, as a person reads it.
    pub said: String,
    /// The command that puts it right.
    pub command: String,
    /// Where the records still are after a move to the folder was cut short.
    pub left: Option<String>,
}

/// Where a project keeps its records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Records {
    /// The folder; for a link that names none, the link.
    pub folder: String,
    /// The folder as a message names it.
    pub name: String,
    pub chosen_by: ChosenBy,
    /// The folder the project's link names, when the person's list names a different one.
    pub other: Option<String>,
    /// The project's other folders that still hold records, the last one left first.
    pub before: Vec<String>,
    pub trouble: Option<Trouble>,
}

impl Records {
    /// Where the project in the folder `project` keeps its records.
    fn of(project: &Path) -> Self {
        let mut kept = match workspace::choice(project) {
            Ok(choice) => Self {
                folder: shown(&choice.records),
                name: records_name(project),
                chosen_by: choice.by,
                other: choice.other.as_deref().map(shown),
                before: Vec::new(),
                trouble: None,
            },
            Err(e) => Self::in_trouble(project, e),
        };
        let mut before: Vec<String> = projects::records_before(project)
            .iter()
            .map(|folder| shown(folder))
            .filter(|folder| *folder != kept.folder)
            .collect();
        kept.before.retain(|folder| !before.contains(folder));
        before.append(&mut kept.before);
        kept.before = before;
        kept
    }

    /// The folder chosen for `project`'s records, and why it cannot be used.
    fn in_trouble(project: &Path, error: WorkspaceError) -> Self {
        let explained = workspace::explained(&error);
        let mut before = Vec::new();
        let (kind, folder, name, chosen_by, left) = match error {
            WorkspaceError::Gone { by, records, left } => {
                let mut left = left.as_deref().map(shown);
                if !cut_short(project, &records) {
                    before.extend(left.take());
                }
                (
                    TroubleKind::Gone,
                    shown(&records),
                    records_name(project),
                    by,
                    left,
                )
            }
            WorkspaceError::Unaccepted { records, .. } => {
                let folder = shown(&records);
                (
                    TroubleKind::Unaccepted,
                    folder.clone(),
                    folder,
                    ChosenBy::Link,
                    None,
                )
            }
            WorkspaceError::Link(at) | WorkspaceError::Project(at) => (
                TroubleKind::BadLink,
                shown(&at),
                records_name(project),
                ChosenBy::Link,
                None,
            ),
        };
        Self {
            folder,
            name,
            chosen_by,
            other: None,
            before,
            trouble: Some(Trouble {
                kind,
                said: explained.wrong.text,
                command: explained.command,
                left,
            }),
        }
    }
}

/// One project as the screens list it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub id: String,
    /// The ids its other folders on the list go by.
    pub other_ids: Vec<String>,
    pub name: String,
    pub path: String,
    pub records: Records,
    pub state: State,
}

/// Whether a move of the records of `project` to `records` was cut short, so the same move finishes
/// it.
fn cut_short(project: &Path, records: &Path) -> bool {
    Site::open(project, None)
        .is_ok_and(|site| records_move::plan(&site, Way::Move, records).is_ok())
}

/// How the project in `folder` stands, with its records where `records` says.
fn state_of(folder: &Path, records: &Records) -> State {
    if !folder.holds_folder() {
        return State::Missing;
    }
    match records.trouble.as_ref().map(|t| t.kind) {
        Some(TroubleKind::Unaccepted) => State::LinkWaits,
        Some(TroubleKind::Gone | TroubleKind::BadLink) => State::RecordsGone,
        None => match crate::project::state_dir::kind(folder) {
            StateKind::Absent => State::NotSetUp,
            StateKind::Legacy => State::Older,
            _ => State::Ready,
        },
    }
}

/// The id a project whose folder is `path` goes by.
fn id_of(path: &str) -> String {
    nightshift_domain::project::id(path)
}

fn summary(project: &Project) -> Summary {
    let path = &project.path;
    let folder = Path::new(path);
    let mut records = Records::of(folder);
    let state = state_of(folder, &records);
    if state == State::Missing {
        // The project itself is what has to come back; nothing is wrong with its choice until then.
        records.trouble = None;
    }
    Summary {
        id: id_of(path),
        other_ids: project.also.iter().map(|other| id_of(other)).collect(),
        name: nightshift_domain::project::name(path),
        path: path.clone(),
        records,
        state,
    }
}

/// Whether the project is as `was` says, as far as its folders tell: the list and the project's link
/// are not read for a ready one, so every project can be asked about often.
#[must_use]
pub fn stands(was: &Summary) -> bool {
    let folder = Path::new(&was.path);
    if was.state == State::Ready {
        return folder.holds_folder() && Path::new(&was.records.folder).holds_folder();
    }
    state_of(folder, &was.records) == was.state
}

/// The listed projects by the ids they and their other folders go by.
pub struct Ids(Listed);

impl Ids {
    /// As the list stands now. A person without a folder of their own has no list, and so no ids.
    #[must_use]
    pub fn read() -> Self {
        Self(Listed::read().unwrap_or_default())
    }

    /// The id the project goes by whose other folder goes by `id`; `None` when `id` is no other
    /// folder's.
    #[must_use]
    pub fn replaced(&self, id: &str) -> Option<String> {
        self.0
            .projects()
            .find(|project| project.also.iter().any(|other| id_of(other) == id))
            .map(|project| id_of(&project.path))
    }

    /// The id of the listed project that the folder at `path` is.
    #[must_use]
    pub fn of_folder(&self, path: &str) -> Option<String> {
        self.0.project(path).map(|project| id_of(&project.path))
    }
}

/// The list file's path and every project on it, in its order.
///
/// # Errors
/// The list cannot be read.
pub fn list() -> Result<(String, Vec<Summary>), String> {
    let file = projects::list_file().map_or_default(|f| f.display().to_string());
    Ok((file, Listed::read()?.projects().map(summary).collect()))
}

/// The project of `listed` that `folder` is in, the innermost one.
#[must_use]
pub fn holder<'a>(listed: &'a [Summary], folder: &str) -> Option<&'a Summary> {
    listed
        .iter()
        .filter(|project| Path::new(folder).starts_with(&project.path))
        .max_by_key(|project| project.path.len())
}

/// The project whose id is `id`, or one of whose other folders on the list goes by it.
///
/// # Errors
/// The list cannot be read.
pub fn by_id(id: &str) -> Result<Option<Summary>, String> {
    Ok(list()?
        .1
        .into_iter()
        .find(|p| p.id == id || p.other_ids.iter().any(|other| other == id)))
}

/// The listed project that the folder at `path` is.
///
/// # Errors
/// The list cannot be read.
pub fn at(path: &str) -> Result<Option<Summary>, String> {
    Ok(Listed::read()?.project(path).map(summary))
}

/// The project at `path` as the list has it, or as it would be on it.
fn standing(path: &str) -> Result<Summary, String> {
    Ok(at(path)?.unwrap_or_else(|| {
        summary(&Project {
            path: path.to_owned(),
            also: Vec::new(),
        })
    }))
}

/// Add the folder at `path` to the list; with `own` also as a project of its own when it is inside
/// another one. Answers what it came to and the project the folder is, or is inside.
///
/// # Errors
/// The folder cannot be added, in words a person reads.
pub fn add(path: &str, own: bool) -> Result<(Did, Summary), String> {
    let op = if own { Change::AddAsOwn } else { Change::Add };
    let added = projects::change(op, path)?;
    Ok((added.did, standing(&added.path)?))
}

/// Take the project `id` off the list.
///
/// # Errors
/// No project has that id, or the list cannot be written.
pub fn remove(id: &str) -> Result<(), String> {
    let project = by_id(id)?.ok_or_else(|| format!("no project has the id {id}"))?;
    projects::change(Change::Remove, &project.path).map(|_| ())
}

/// The folders the person's agents worked in that hold Nightshift's records and are not listed.
///
/// # Errors
/// The agents' records cannot be read.
pub fn found() -> Result<Vec<(String, String)>, String> {
    Ok(projects::found()?
        .into_iter()
        .map(|p| (nightshift_domain::project::name(&p), p))
        .collect())
}

/// The choices of the setup screen and the option of `ns setup-project` each one is.
const SETUP_WORDS: [(&str, &str); 4] = [
    ("mode", "--mode"),
    ("verificationProfile", "--verificationProfile"),
    ("execution", "--execution"),
    ("toolingPolicy", "--toolingPolicy"),
];

fn setup_args(path: &str, body: &Value) -> Result<Vec<String>, String> {
    let mut args = vec![
        "setup-project".to_owned(),
        "--project".to_owned(),
        path.to_owned(),
    ];
    for (field, option) in SETUP_WORDS {
        match body.get(field) {
            None | Some(Value::Null) => {}
            Some(Value::String(word))
                if word.starts_with(|c: char| c.is_ascii_lowercase())
                    && word.chars().all(|c| c.is_ascii_lowercase() || c == '-') =>
            {
                args.extend([option.to_owned(), word.clone()]);
            }
            Some(other) => return Err(format!("{field} is not a choice: {other}")),
        }
    }
    match body.get("hours") {
        None => {}
        Some(Value::Null) => args.extend(["--hours".to_owned(), "null".to_owned()]),
        Some(Value::Number(n)) if n.as_u64().is_some_and(|h| h > 0) => {
            args.extend(["--hours".to_owned(), n.to_string()]);
        }
        Some(other) => return Err(format!("hours is a whole number above zero, not {other}")),
    }
    for field in ["worktree", "autoRemoveMergedWorktrees"] {
        match body.get(field) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(on)) => args.extend([
                format!("--{field}"),
                if *on { "yes" } else { "no" }.to_owned(),
            ]),
            Some(other) => return Err(format!("{field} is true or false, not {other}")),
        }
    }
    Ok(args)
}

/// The folder `body` names for the records of `project`, as an absolute path; `None` when it names
/// none.
fn typed_folder(project: &Summary, body: &Value, field: &str) -> Result<Option<String>, String> {
    let typed = match body.get(field) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(typed)) => typed,
        Some(other) => return Err(format!("{field} is a folder, not {other}")),
    };
    let home = crate::project::paths::home().unwrap_or_default();
    folders::resolve_in(Path::new(&project.path), typed, &home)
        .map(|folder| Some(folder.display().to_string()))
}

/// Why a command was not run, or what it said as it refused.
fn why_refused(e: verbs::VerbError) -> String {
    match e {
        verbs::VerbError::NoCopy(why) => why.to_string(),
        verbs::VerbError::Refused { stderr, .. } => stderr,
    }
}

/// A shift that works in a project's records now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Working {
    /// Its name; empty for the one an early version kept.
    pub shift: String,
    /// It was told to stop, and whoever works on it has not left yet.
    pub stopping: bool,
}

/// What migrating a project's records came to, or would.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migrated {
    /// The project's records are at their current places.
    pub done: bool,
    /// Nothing stands in the way of migrating.
    pub able: bool,
    /// The shifts at work, which stand in the way.
    pub at_work: Vec<Working>,
    /// How many records move, lists are written as a contract and a file for each item, settings
    /// change, links are written again and decisions of filed shifts get files of their own.
    pub moves: usize,
    pub lists: usize,
    /// The contracts of an earlier version that keep only the person's words.
    pub contracts: usize,
    pub settings: usize,
    pub links: usize,
    pub decisions: usize,
    /// The snags that get a file each.
    pub snags: usize,
    /// What the project keeps of the catalogs that one set for every project makes unneeded, and what
    /// stays because it differs, each as a `CatalogCopy`.
    pub copies: Vec<Value>,
    /// The command's own lines.
    pub said: String,
    pub project: Summary,
}

/// Preview the migration of the records of the listed project `id`, or with `apply` do it, by
/// `ns migrate-state`, with the `team_copies` somebody picked to go too. A project at the current layout has some left while a filed shift's list
/// still holds decisions.
///
/// # Errors
/// No project has that id, it holds no records, they cannot be read, or no plugin.
pub fn migrate(id: &str, team_copies: &[String], apply: bool) -> Result<Migrated, String> {
    use nightshift_domain::migrate::Record;
    let project = by_id(id)?.ok_or_else(|| format!("no project has the id {id}"))?;
    if !matches!(project.state, State::Older | State::Ready) {
        return Err(format!(
            "{} is {}, so there is nothing to migrate",
            project.name,
            project.state.word()
        ));
    }
    let root = Path::new(&project.path);
    let site = Site::open(root, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.name))?;
    let at_work = working(&site);
    let records = crate::record::migrate::plan(&site)?.records;
    let count = |of: fn(&Record) -> bool| records.iter().filter(|r| of(r)).count();
    let mut args = vec![
        "migrate-state".to_owned(),
        "--project".to_owned(),
        project.path.clone(),
    ];
    for copy in team_copies {
        args.extend(["--team-copy".to_owned(), copy.clone()]);
    }
    if apply {
        args.push("--apply".to_owned());
    }
    let copies = super::plugin::found()
        .map_err(|e| e.to_string())
        .and_then(|copy| copies::of_project(&copy.root, &site))
        .unwrap_or_else(|why| {
            eprintln!(
                "ns ui: the catalogs of {} were not compared: {why}",
                project.path
            );
            Vec::new()
        });
    let ran = verbs::run(root, &args, &[]).map_err(why_refused)?;
    let able = ran.code == Some(0);
    let said = format!("{}{}", ran.stdout, ran.stderr).trim().to_owned();
    if apply && !able {
        eprintln!("ns ui: migrating {} was not done: {said}", project.path);
    }
    Ok(Migrated {
        done: apply && able,
        able,
        at_work,
        moves: count(|r| matches!(r, Record::Move(..) | Record::Sort(..))),
        lists: count(|r| matches!(r, Record::Split(..))),
        contracts: count(|r| matches!(r, Record::Contract(..))),
        settings: count(|r| {
            matches!(
                r,
                Record::Rename(..) | Record::Drop(..) | Record::Retire(..)
            )
        }),
        links: count(|r| matches!(r, Record::Link(..) | Record::Point(..) | Record::Path(..))),
        decisions: count(|r| matches!(r, Record::Decision(..))),
        snags: count(|r| matches!(r, Record::Snag(..))),
        copies: copies
            .iter()
            .map(|one| super::catalog_copies::copy_json(id, one))
            .collect(),
        said,
        project: standing(&project.path)?,
    })
}

/// Stop `shift`, one that works in the records of the listed project `id`, as `ns stop-shift` does,
/// and answer what migrating the project comes to now. One that nothing works on any more, or that
/// was told to stop already, is stopped.
///
/// # Errors
/// As [`migrate`], or the shift could not be told to stop.
pub fn stop_to_migrate(id: &str, shift: &str) -> Result<Migrated, String> {
    let standing = migrate(id, &[], false)?;
    let goes_on = standing
        .at_work
        .iter()
        .any(|one| one.shift == shift && !one.stopping);
    if !goes_on {
        return Ok(standing);
    }
    let order = super::shift_actions::StopOrder::default();
    super::shift_actions::stop(Path::new(&standing.project.path), shift, &order)
        .map_err(why_refused)?;
    migrate(id, &[], false)
}

/// What changing a project's records folder came to, or would.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rehomed {
    /// The project uses the folder.
    pub done: bool,
    /// Nothing stands in the way.
    pub able: bool,
    /// The shifts at work, by name, that stand in the way.
    pub at_work: Vec<String>,
    pub from: String,
    pub to: String,
    /// What changes or changed, line by line, or what stands in the way.
    pub said: String,
    /// What a page words `said` from while something stands in the way.
    pub why: Option<Words>,
    pub project: Summary,
}

/// The way of changing the records folder that the contract's word `way` names.
fn way_of(way: &str) -> Option<Way> {
    Way::ALL
        .into_iter()
        .find(|one| value("RECORDS_WAYS", one.word()) == way)
}

/// The shifts of `site` at work now: those started and not paused, wherever their layout marks them,
/// and those somebody still works on.
fn working(site: &Site) -> Vec<Working> {
    let of = |shift: &str| {
        if shift.is_empty() {
            site.clone()
        } else {
            site.for_shift(shift)
        }
    };
    let marked = crate::record::migrate::at_work(site)
        .into_iter()
        .filter(|shift| !crate::shift::fence::site_paused(&of(shift)));
    let worked = records_move::shifts_at_work(site)
        .into_iter()
        .map(|(shift, _)| shift.selected_shift().unwrap_or_default());
    let names: std::collections::BTreeSet<String> = marked.chain(worked).collect();
    names
        .into_iter()
        .map(|shift| Working {
            stopping: crate::shift::fence::site_paused(&of(&shift)),
            shift,
        })
        .collect()
}

/// Preview a change of the records folder of the listed project `id` that a `RecordsRequest` asks
/// for, or with its `apply` make it, as `ns records-folder` does.
///
/// # Errors
/// No project has that id, its folder is gone, or the request names no way or no folder.
pub fn change_records(id: &str, body: &Value) -> Result<Rehomed, String> {
    let project = by_id(id)?.ok_or_else(|| format!("no project has the id {id}"))?;
    if project.state == State::Missing {
        return Err(format!("the folder {} is not there", project.path));
    }
    let way = body
        .get("way")
        .and_then(Value::as_str)
        .and_then(way_of)
        .ok_or("the request needs a way to change the folder")?;
    let to = typed_folder(&project, body, "folder")?.ok_or("name a folder")?;
    let is_set = |field: &str| body.get(field).and_then(Value::as_bool) == Some(true);
    let root = Path::new(&project.path);
    let site = Site::open(root, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.name))?;
    let planned = match records_move::plan(&site, way, Path::new(&to)) {
        Ok(planned) => planned,
        Err(why) => {
            return Ok(Rehomed {
                done: false,
                able: false,
                at_work: working(&site)
                    .into_iter()
                    .filter(|one| !one.stopping)
                    .map(|one| one.shift)
                    .collect(),
                from: project.records.folder.clone(),
                to,
                said: why.text,
                why: Some(why.words),
                project,
            })
        }
    };
    let (from, to) = (shown(&planned.from), shown(&planned.to));
    let (done, able, said) = if is_set("apply") {
        match records_move::carry_out(&site, way, &planned, is_set("shareLink")) {
            Ok(lines) => (true, true, lines.join("\n")),
            Err(why) => {
                eprintln!(
                    "ns ui: changing the storage location of {} from {from} to {to} was not done: {why}",
                    project.path
                );
                (false, false, why)
            }
        }
    } else {
        (false, true, planned.lines.join("\n"))
    };
    Ok(Rehomed {
        done,
        able,
        at_work: Vec::new(),
        from,
        to,
        said,
        why: None,
        project: standing(&project.path)?,
    })
}

/// Accept the link of the listed project `id`, which leads outside it to `folder`, the folder the
/// person was shown.
///
/// # Errors
/// No project has that id, no link of it waits, it leads elsewhere by now, or the acceptance cannot
/// be kept.
pub fn accept_link(id: &str, folder: &str) -> Result<Summary, String> {
    let project = by_id(id)?.ok_or_else(|| format!("no project has the id {id}"))?;
    if project.state != State::LinkWaits {
        return Err(format!("no link of {} waits to be accepted", project.name));
    }
    if project.records.folder != folder {
        return Err(format!(
            "the link of {} leads to {} now; look at that folder first",
            project.name, project.records.folder
        ));
    }
    workspace::accept_link(Path::new(&project.path))?;
    standing(&project.path)
}

/// Set the listed project `id` up with the choices `body` names, by `ns setup-project`, and
/// answer whether it finished, the command's own lines, and the project as it stands after.
///
/// # Errors
/// No project has that id, it is already set up or its folder is gone, or a choice is not one.
pub fn setup(id: &str, body: &Value) -> Result<(bool, String, Summary), String> {
    let project = by_id(id)?.ok_or_else(|| format!("no project has the id {id}"))?;
    // A clone whose link leads to a folder that is not there is set up in that folder.
    let gone = project.state == State::RecordsGone
        && project.records.before.is_empty()
        && matches!(&project.records.trouble, Some(t) if t.kind == TroubleKind::Gone && t.left.is_none());
    if project.state != State::NotSetUp && !gone {
        return Err(project.records.trouble.map_or_else(
            || {
                format!(
                    "{} is {}, so there is nothing to set up",
                    project.name,
                    project.state.word()
                )
            },
            |trouble| trouble.said,
        ));
    }
    let mut args = setup_args(&project.path, body)?;
    let typed = match typed_folder(&project, body, "recordsFolder") {
        Ok(typed) => typed,
        Err(why) => return Ok((false, why, project)),
    };
    if let Some(folder) = typed.or_else(|| gone.then(|| project.records.folder.clone())) {
        args.extend(["--records-folder".to_owned(), folder]);
    }
    let (done, said) = match verbs::run(Path::new(&project.path), &args, &[]) {
        Ok(ran) => (
            ran.code == Some(0),
            format!("{}{}", ran.stdout, ran.stderr).trim().to_owned(),
        ),
        Err(verbs::VerbError::NoCopy(why)) => (false, why.to_string()),
        Err(verbs::VerbError::Refused { stderr, .. }) => (false, stderr),
    };
    Ok((done, said, standing(&project.path)?))
}
