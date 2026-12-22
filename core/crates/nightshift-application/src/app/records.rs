//! Reading a project's shift records for the app: where the layout keeps each file of a shift, and
//! reads that treat a missing file as absent and any other failure as an error that names it.

use std::path::{Path, PathBuf};

use nightshift_domain::layout::{
    LayoutTable, AGENTS_FOLDER, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION,
    STATE_FOLDER,
};
use nightshift_domain::shift_records::{self as records, AgentRole, ShiftId};
use nightshift_infra::record_files;

/// Why an operation on a shift did not answer with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError {
    /// No such project, shift or file.
    NotFound,
    /// The records are there but cannot be read; the message names the file.
    Unreadable(String),
}

impl From<std::io::Error> for RecordError {
    fn from(e: std::io::Error) -> Self {
        Self::Unreadable(e.to_string())
    }
}

#[must_use]
pub fn unreadable(path: &Path, e: &std::io::Error) -> RecordError {
    RecordError::Unreadable(format!("{}: {e}", path.display()))
}

/// Where the layout keeps `key` inside a shift's folder.
///
/// # Errors
/// The layout keeps no such per-shift file.
pub fn in_shift(table: &LayoutTable, key: &str) -> Result<String, RecordError> {
    table
        .path_at(LAYOUT_VERSION, key)
        .and_then(nightshift_domain::layout::shift_tail)
        .map(str::to_owned)
        .ok_or_else(|| RecordError::Unreadable(format!("the layout keeps no {key} in a shift")))
}

/// Whether `dir` is a shift that stays in its group's folder of the archive, as layout 3 filed it:
/// `archive/<group>/runs/<shift>/`, or the folder of one of its agents.
fn as_filed(dir: &Path) -> bool {
    let holds = |dir: &Path, name: &str| {
        dir.parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == name)
    };
    let shift = if holds(dir, LAYOUT_3_AGENTS_FOLDER) {
        dir.ancestors().nth(2).unwrap_or(dir)
    } else {
        dir
    };
    holds(shift, LAYOUT_3_SHIFTS_FOLDER)
}

/// Where the record `key` of the shift whose folder is `dir` is kept: at the current layout's place,
/// or for a shift that stays as layout 3 filed it, at layout 3's.
///
/// # Errors
/// The layout keeps no such per-shift file.
pub fn in_folder(table: &LayoutTable, dir: &Path, key: &str) -> Result<PathBuf, RecordError> {
    let now = in_shift(table, key)?;
    if as_filed(dir) {
        let then = table
            .path_at(nightshift_domain::layout::FIRST_SHIFT_FOLDER_LAYOUT, key)
            .and_then(nightshift_domain::layout::shift_tail);
        return Ok(dir.join(then.unwrap_or(&now)));
    }
    Ok(dir.join(now))
}

/// The folder that holds the agents of the shift whose folder is `dir`.
fn agents_folder(dir: &Path) -> PathBuf {
    dir.join(if as_filed(dir) {
        LAYOUT_3_AGENTS_FOLDER
    } else {
        AGENTS_FOLDER
    })
}

/// Every agent of the shift whose folder is `dir`: its role, its item and its folder, by name.
///
/// # Errors
/// The agents' folder is there but cannot be listed.
pub fn agents_of(dir: &Path) -> Result<Vec<(AgentRole, String, PathBuf)>, RecordError> {
    let filed = as_filed(dir);
    let agents = agents_folder(dir);
    Ok(folder_names(&agents)?
        .into_iter()
        .filter_map(|name| {
            let parts = if filed {
                records::layout_3_dir_parts(&name)
            } else {
                records::agent_dir_parts(&name)
            };
            parts.map(|(role, item)| (role, item, agents.join(name)))
        })
        .collect())
}

/// Where the layout keeps the shared folder `key`, relative to the records folder.
///
/// # Errors
/// The layout keeps no such shared folder.
pub fn shared(table: &LayoutTable, key: &str) -> Result<String, RecordError> {
    table
        .path_at(LAYOUT_VERSION, key)
        .map(str::to_owned)
        .ok_or_else(|| RecordError::Unreadable(format!("the layout keeps no {key}")))
}

/// The folder filed shifts live in, relative to the records folder: the one `archive.root` names.
/// A setting Archive refuses has nothing filed under it, so the layout's own folder answers then.
///
/// # Errors
/// The layout keeps no archive, or its table cannot be read.
pub fn archive_folder(table: &LayoutTable, project: &Path) -> Result<String, RecordError> {
    let site = nightshift_infra::site::Site::open(project, None)
        .map_err(|e| RecordError::Unreadable(format!("the layout table: {e:?}")))?;
    match nightshift_infra::archive::root(&site) {
        Some(root) => Ok(relative(site.state().root(), &root)),
        None => shared(table, ARCHIVE),
    }
}

/// # Errors
/// A row of the shipped layout table cannot be read.
pub fn layout() -> Result<LayoutTable, RecordError> {
    nightshift_infra::layout_table()
        .map_err(|e| RecordError::Unreadable(format!("the layout table: {e:?}")))
}

#[must_use]
pub fn relative(project: &Path, path: &Path) -> String {
    path.strip_prefix(project)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// # Errors
/// The record is there but cannot be read.
pub fn text(path: &Path) -> Result<Option<String>, RecordError> {
    record_files::text(path).map_err(|e| unreadable(path, &e))
}

/// # Errors
/// The marker is there but cannot be read.
pub fn present(path: &Path) -> Result<bool, RecordError> {
    Ok(record_files::text(path)
        .map_err(|e| unreadable(path, &e))?
        .is_some())
}

/// The file in a filed shift's folder that keeps the shift's identity.
const SHIFT_ID_FILE: &str = ".shift-id";
/// What an archive folder named by the shift's identity opens with.
const BY_IDENTITY: &str = "shift-";
/// What a morning page's file name opens with, before its day.
pub(super) const MORNING: &str = "morning-";

/// One filed shift: the archive folder that holds it and the name of its own folder, which its id
/// is made from, and that folder's place. The two names are one unless the shift stays in a group's
/// folder, as layout 3 filed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filed {
    pub archive: String,
    pub name: String,
    pub dir: PathBuf,
}

impl Filed {
    /// The shift's id in the app: its archive folder and its name.
    #[must_use]
    pub fn id(&self) -> String {
        records::listed_shift_id(Some(&self.archive), &self.name)
    }

    /// The name the shift had while it was live, which its sessions, its agents and the decisions
    /// carried on from it still say: the newest session's, else its agents', else its decisions'.
    /// An archive folder named by a day, an identity or a title is another name. The folder's own
    /// name when no record says one.
    ///
    /// # Errors
    /// A record is there but cannot be read.
    pub fn live_name(&self, table: &LayoutTable) -> Result<String, RecordError> {
        let newest = self
            .sessions(table)?
            .into_iter()
            .filter(|s| s.shift.is_some())
            .max_by_key(|s| s.ended_at)
            .and_then(|s| s.shift)
            .map(|shift| records::agent_name_parts(&shift).map_or(shift, |(shift, _, _)| shift));
        if let Some(name) = newest {
            return Ok(name);
        }
        let agents = agents_folder(&self.dir);
        for agent in folder_names(&agents)? {
            let record = in_folder(
                table,
                &agents.join(agent),
                nightshift_domain::layout::AGENT_RECORD,
            )?;
            let parent = head(&record)?.and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("parent=").map(|p| p.trim().to_owned()))
            });
            if let Some(name) = parent.filter(|n| records::is_shift_name(n)) {
                return Ok(name);
            }
        }
        let parked = in_folder(table, &self.dir, "parked")?;
        for file in file_names(&parked, |n| has_extension(n, RECORD_EXTENSION))? {
            let shift = head(&parked.join(&file))?
                .and_then(|t| nightshift_domain::plan_records::decision(&file, &t))
                .map(|d| d.shift);
            if let Some(name) = shift.filter(|n| records::is_shift_name(n)) {
                return Ok(name);
            }
        }
        Ok(self.name.clone())
    }

    /// The day the shift was filed, as its archive folder's name opens with it; for a folder that
    /// names no day, the day the shift ended: its last morning page's, else its last session's.
    ///
    /// # Errors
    /// A record is there but cannot be read.
    pub fn day(&self, table: &LayoutTable) -> Result<Option<String>, RecordError> {
        if let Some(day) = records::archive_date(&self.archive) {
            return Ok(Some(day.to_owned()));
        }
        self.ended_on(table)
    }

    fn ended_on(&self, table: &LayoutTable) -> Result<Option<String>, RecordError> {
        let pages = file_names(&in_folder(table, &self.dir, "receipts")?, |n| {
            n.starts_with(MORNING)
        })?;
        let last = pages
            .iter()
            .filter_map(|n| records::archive_date(n.strip_prefix(MORNING)?.strip_suffix(".md")?))
            .max();
        if let Some(day) = last {
            return Ok(Some(day.to_owned()));
        }
        let ended = self
            .sessions(table)?
            .into_iter()
            .filter_map(|s| s.ended_at)
            .max();
        Ok(ended
            .and_then(|at| i64::try_from(at).ok())
            .and_then(nightshift_infra::clock::local_day))
    }

    /// Every session the shift's receipts hold.
    fn sessions(
        &self,
        table: &LayoutTable,
    ) -> Result<Vec<nightshift_domain::session_spend::Spend>, RecordError> {
        let receipts = in_folder(table, &self.dir, "receipts")?;
        let mut out = Vec::new();
        for name in file_names(&receipts, |n| has_extension(n, RECORD_EXTENSION))? {
            let Some(text) = head(&receipts.join(name))? else {
                continue;
            };
            out.extend(
                nightshift_domain::session_spend::lines_from_receipt(&text)
                    .into_iter()
                    .filter_map(nightshift_domain::session_spend::parse),
            );
        }
        Ok(out)
    }

    /// The identity the shift was filed under.
    fn identity(&self) -> Result<Option<String>, RecordError> {
        Ok(head(&self.dir.join(SHIFT_ID_FILE))?
            .and_then(|t| t.lines().next().map(|l| l.trim().to_owned()))
            .filter(|id| !id.is_empty()))
    }
}

fn is_folder(path: &Path) -> Result<bool, RecordError> {
    record_files::is_folder(path).map_err(|e| unreadable(path, &e))
}

/// The folder of the shift `name` filed under `archive/<archive>/`, when it holds the shift's punch
/// list: that folder itself, whose name is the shift's, or `runs/<name>/` inside it for a shift
/// that stays in its group's folder. A folder that holds only some of a shift's files, the rest
/// filed elsewhere, is not a shift of its own.
///
/// # Errors
/// A folder cannot be looked at, or the layout keeps no archive.
pub fn filed_shift(
    table: &LayoutTable,
    project: &Path,
    archive: &str,
    name: &str,
) -> Result<Option<PathBuf>, RecordError> {
    let root = project
        .join(STATE_FOLDER)
        .join(archive_folder(table, project)?);
    filed_in(table, &root, archive, name)
}

/// As [`filed_shift`], in the archive at `root`, which takes the project's rules to find.
fn filed_in(
    table: &LayoutTable,
    root: &Path,
    archive: &str,
    name: &str,
) -> Result<Option<PathBuf>, RecordError> {
    if !records::is_archive_folder(archive) || !records::is_shift_name(name) {
        return Ok(None);
    }
    let folder = root.join(archive);
    let grouped = folder.join(LAYOUT_3_SHIFTS_FOLDER).join(name);
    let own = (name == archive).then_some(folder);
    for dir in own.into_iter().chain([grouped]) {
        if is_folder(&dir)? && present(&in_folder(table, &dir, "punch-list")?)? {
            return Ok(Some(dir));
        }
    }
    Ok(None)
}

/// Every filed shift of the project, by archive folder and name: the one discovery the shifts
/// list, a shift's page, its timeline and the live refresh all use, whatever layout named the
/// archive folders.
///
/// # Errors
/// A folder cannot be listed, or the layout keeps no archive.
pub fn filed_shifts(table: &LayoutTable, project: &Path) -> Result<Vec<Filed>, RecordError> {
    let archive_root = project
        .join(STATE_FOLDER)
        .join(archive_folder(table, project)?);
    let mut out = Vec::new();
    for archive in folder_names(&archive_root)? {
        let mut names = folder_names(&archive_root.join(&archive).join(LAYOUT_3_SHIFTS_FOLDER))?;
        names.retain(|n| *n != archive);
        names.push(archive.clone());
        for name in names {
            if let Some(dir) = filed_in(table, &archive_root, &archive, &name)? {
                out.push(Filed {
                    archive: archive.clone(),
                    name,
                    dir,
                });
            }
        }
    }
    out.sort_by(|a, b| (&a.archive, &a.name).cmp(&(&b.archive, &b.name)));
    Ok(out)
}

/// What the shift that `plan` became is called, live or filed: the one that keeps that plan's
/// identity, else the only one that had that name while it was live. `None` when there is none.
///
/// # Errors
/// A record is there but cannot be read.
pub fn title_of_started(project: &Path, plan: &str) -> Result<Option<String>, RecordError> {
    let table = layout()?;
    let folder = project.join(STATE_FOLDER).join(shared(&table, "shifts")?);
    let live = folder_names(&folder)?;
    let filed = filed_shifts(&table, project)?;
    let titled = |dir: &Path| -> Result<Option<String>, RecordError> {
        let list = text(&in_folder(&table, dir, "punch-list")?)?;
        Ok(records::punch_title(list.as_deref()))
    };
    let all = live.iter().map(|name| folder.join(name));
    for dir in all.chain(filed.iter().map(|f| f.dir.clone())) {
        let kept =
            nightshift_infra::plans::identity_at(&in_folder(&table, &dir, "shift-identity")?);
        if kept.is_some_and(|i| i.id == plan) {
            return titled(&dir);
        }
    }
    let mut called: Vec<PathBuf> = Vec::new();
    called.extend(live.iter().filter(|n| *n == plan).map(|n| folder.join(n)));
    for shift in filed {
        if shift.live_name(&table)? == plan {
            called.push(shift.dir);
        }
    }
    match called.as_slice() {
        [only] => titled(only),
        _ => Ok(None),
    }
}

/// The shift among `called` whose identity is `identity`; `None` when none has it.
fn with_identity(called: Vec<Filed>, identity: &str) -> Result<Option<Filed>, RecordError> {
    for filed in called {
        if filed.identity()?.as_deref() == Some(identity) {
            return Ok(Some(filed));
        }
    }
    Ok(None)
}

/// The filed shift an earlier id named, when the folder `archive` held the shift `name`: the same
/// folder, or the one that holds that shift now. A folder named by the shift's identity names it
/// outright; of several shifts with one name, the day the old folder opens with tells which, and
/// one that ended after that day is never the shift that was filed on it. `None` when the records
/// do not tell one from another.
fn filed_as(
    table: &LayoutTable,
    project: &Path,
    archive: &str,
    name: &str,
) -> Result<Option<Filed>, RecordError> {
    let mut called = Vec::new();
    for filed in filed_shifts(table, project)? {
        if filed.name == name || filed.live_name(table)? == name {
            called.push(filed);
        }
    }
    if let Some(at) = called.iter().position(|f| f.archive == archive) {
        return Ok(Some(called.swap_remove(at)));
    }
    if let Some(identity) = archive.strip_prefix(BY_IDENTITY) {
        return with_identity(called, identity);
    }
    let day = records::archive_date(archive);
    let mut then = Vec::new();
    let mut that_day = Vec::new();
    for filed in called {
        let ended = filed.ended_on(table)?;
        match (day, ended.as_deref()) {
            (Some(day), Some(ended)) if ended > day => {}
            (Some(day), Some(ended)) if ended == day => that_day.push(filed),
            _ => then.push(filed),
        }
    }
    let mut from = if that_day.is_empty() { then } else { that_day };
    Ok(if from.len() == 1 { from.pop() } else { None })
}

/// The id a saved link's shift id has now. A filed shift's id is its archive folder, and an earlier
/// id, the folder and the name the shift had in it (`2026-11-18~export-notes`), still names the
/// shift. An agent's id follows its shift's, and names its role in the current word. Any other id
/// is given back as it is.
///
/// # Errors
/// The archive cannot be read.
pub fn current_id(table: &LayoutTable, project: &Path, id: &str) -> Result<String, RecordError> {
    let (archive, name) = match records::parse_shift_id(id) {
        None => return Ok(id.to_owned()),
        Some(ShiftId::Live { name }) => return live_id(table, project, name),
        Some(ShiftId::Filed { archive, name }) => (archive, name),
    };
    let agent = records::agent_name_parts(&name);
    if filed_shift(table, project, &archive, &name)?.is_some() {
        return Ok(records::listed_shift_id(Some(&archive), &name));
    }
    if let Some((shift, role, item)) = &agent {
        if filed_shift(table, project, &archive, shift)?.is_some() {
            let own = records::agent_name(shift, *role, item);
            return Ok(records::listed_shift_id(Some(&archive), &own));
        }
    }
    if let Some(filed) = filed_as(table, project, &archive, &name)? {
        return Ok(filed.id());
    }
    if let Some((shift, role, item)) = agent {
        if let Some(filed) = filed_as(table, project, &archive, &shift)? {
            let agent = records::agent_name(&filed.name, role, &item);
            return Ok(records::listed_shift_id(Some(&filed.archive), &agent));
        }
    }
    Ok(id.to_owned())
}

/// The id a live shift or agent called `name` has now: an agent's name in the current word for its
/// role, unless a shift has that name.
fn live_id(table: &LayoutTable, project: &Path, name: String) -> Result<String, RecordError> {
    let Some((shift, role, item)) = records::agent_name_parts(&name) else {
        return Ok(name);
    };
    let folder = project
        .join(STATE_FOLDER)
        .join(shared(table, "shifts")?)
        .join(&name);
    Ok(if is_folder(&folder)? {
        name
    } else {
        records::agent_name(&shift, role, &item)
    })
}

/// The folder of the shift an id names, live or filed, with the archive folder it is filed in
/// and its name; an agent's id names its shift.
///
/// # Errors
/// A folder cannot be looked at, or the layout cannot be read.
pub fn shift_dir(
    table: &LayoutTable,
    project: &Path,
    id: &str,
) -> Result<Option<(Option<String>, String, PathBuf)>, RecordError> {
    let (archive, name) = match records::parse_shift_id(id) {
        None => return Ok(None),
        Some(ShiftId::Live { name }) => (None, name),
        Some(ShiftId::Filed { archive, name }) => (Some(archive), name),
    };
    let find = |shift: &str| -> Result<Option<PathBuf>, RecordError> {
        if let Some(folder) = &archive {
            return filed_shift(table, project, folder, shift);
        }
        let dir = project
            .join(STATE_FOLDER)
            .join(shared(table, "shifts")?)
            .join(shift);
        Ok(is_folder(&dir)?.then_some(dir))
    };
    // A shift whose own name ends like an agent's is still that shift.
    if let Some(dir) = find(&name)? {
        return Ok(Some((archive, name, dir)));
    }
    let Some((shift, _, _)) = records::agent_name_parts(&name) else {
        return Ok(None);
    };
    Ok(find(&shift)?.map(|dir| (archive, shift, dir)))
}

/// The folder of the shift `id`, found from the id alone.
///
/// # Errors
/// A folder cannot be looked at, or the layout cannot be read.
pub fn folder_of(project: &Path, id: &str) -> Result<Option<PathBuf>, RecordError> {
    let table = layout()?;
    let id = current_id(&table, project, id)?;
    let Some(parsed) = records::parse_shift_id(&id) else {
        return Ok(None);
    };
    let Some((_, shift, dir)) = shift_dir(&table, project, &id)? else {
        return Ok(None);
    };
    if let Some((owner, role, item)) = records::agent_name_parts(parsed.name()) {
        let of_owner = if owner == shift {
            Some(dir.clone())
        } else {
            let owner_id = match &parsed {
                ShiftId::Live { .. } => owner,
                ShiftId::Filed { archive, .. } => records::listed_shift_id(Some(archive), &owner),
            };
            shift_dir(&table, project, &owner_id)?.map(|(_, _, d)| d)
        };
        if let Some(owner_dir) = of_owner {
            let agent = agents_of(&owner_dir)?
                .into_iter()
                .find(|(r, i, _)| *r == role && *i == item);
            if let Some((_, _, folder)) = agent {
                return Ok(Some(folder));
            }
        }
    }
    Ok((shift == parsed.name()).then_some(dir))
}

/// A record's whole text; `None` when it is absent.
///
/// # Errors
/// The record is there but cannot be read.
pub fn head(path: &Path) -> Result<Option<String>, RecordError> {
    record_files::text(path).map_err(|e| unreadable(path, &e))
}

/// The extension of a record a person opens as a file.
const RECORD_EXTENSION: &str = "md";

/// A Markdown record's text, by its path relative to the project or to its records folder, for
/// "Open the file". Only a plain `.md` file that really lies inside the records folder is read.
///
/// # Errors
/// No such record, a path that steps outside the records folder, or a file that cannot be read.
pub fn record_text(project: &Path, path: &str) -> Result<String, RecordError> {
    let inside = path
        .strip_prefix(STATE_FOLDER)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(path);
    let plain = nightshift_domain::path_text::is_plain_relative(inside);
    if !plain || !has_extension(inside, RECORD_EXTENSION) {
        return Err(RecordError::NotFound);
    }
    let root = project.join(STATE_FOLDER);
    let file = root.join(inside);
    let Some(text) = head(&file)? else {
        return Err(RecordError::NotFound);
    };
    // A folder on the way that is a link could lead outside the records folder.
    let real = |p: &Path| nightshift_infra::paths::resolved(p).map_err(|e| unreadable(p, &e));
    if !real(&file)?.starts_with(real(&root)?) {
        return Err(RecordError::NotFound);
    }
    Ok(text)
}

/// The plain files of `dir` that `keep` takes, by name; none when the folder is absent.
///
/// # Errors
/// The folder is there but cannot be listed.
pub fn file_names(dir: &Path, keep: impl Fn(&str) -> bool) -> Result<Vec<String>, RecordError> {
    let (_, files) = record_files::entries(dir).map_err(|e| unreadable(dir, &e))?;
    Ok(files.into_iter().filter(|n| keep(n)).collect())
}

/// The real subfolders of `dir`, by name; none when the folder is absent.
///
/// # Errors
/// The folder is there but cannot be listed.
pub fn folder_names(dir: &Path) -> Result<Vec<String>, RecordError> {
    Ok(record_files::entries(dir)
        .map_err(|e| unreadable(dir, &e))?
        .0)
}

/// Whether `name` ends in the extension `ext`, in any case.
#[must_use]
pub fn has_extension(name: &str, ext: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// The layout's key of the folder filed shifts live in, which opens its record folders below.
const ARCHIVE: &str = "archive";

/// The folders under a records folder where records live, relative to it, `*` each subfolder.
/// Only these are watched: worktrees and saved evidence can hold whole code trees.
pub const RECORD_FOLDERS: [&str; 28] = [
    "",
    "shifts",
    "shifts/*",
    "shifts/*/inbox",
    "shifts/*/inbox/decisions",
    "shifts/*/receipts",
    "shifts/*/runtime",
    "shifts/*/runtime/events",
    "shifts/*/agents/*/runtime",
    "shifts/*/agents/*/runtime/events",
    "plans",
    "plans/*",
    "plans/*/decisions",
    "staging",
    "inbox",
    "inbox/decisions",
    "archive",
    "archive/*",
    "archive/*/inbox",
    "archive/*/inbox/decisions",
    "archive/*/receipts",
    "archive/*/runs",
    "archive/*/runs/*",
    "archive/*/runs/*/inbox",
    "archive/*/runs/*/inbox/decisions",
    "archive/*/runs/*/receipts",
    "schedules",
    "schedules/starts/*",
];

/// The record folders under `root` that exist now, each `*` expanded to every real subfolder, those
/// of the archive in the folder the project files its shifts in.
#[must_use]
pub fn record_folders(root: &Path) -> std::collections::BTreeSet<PathBuf> {
    let archive = root
        .parent()
        .filter(|_| root.file_name().is_some_and(|n| n == STATE_FOLDER))
        .map_or_else(
            || Ok(ARCHIVE.to_owned()),
            |project| archive_folder(&layout()?, project),
        )
        .unwrap_or_else(|e| {
            eprintln!(
                "ns ui: the archive of {} was not found: {e:?}",
                root.display()
            );
            ARCHIVE.to_owned()
        });
    let mut found = std::collections::BTreeSet::new();
    for pattern in RECORD_FOLDERS {
        let pattern = match pattern.strip_prefix(ARCHIVE) {
            Some(inside) => format!("{archive}{inside}"),
            None => pattern.to_owned(),
        };
        let mut current = vec![root.to_path_buf()];
        for part in pattern.split('/').filter(|p| !p.is_empty()) {
            current = current
                .iter()
                .flat_map(|dir| {
                    let names = record_files::entries(dir).map_or_else(
                        |e| {
                            eprintln!(
                                "ns ui: listing {} for its records failed: {e}",
                                dir.display()
                            );
                            Vec::new()
                        },
                        |(folders, _)| folders,
                    );
                    names
                        .into_iter()
                        .filter(|n| part == "*" || n == part)
                        .map(|n| dir.join(n))
                        .collect::<Vec<_>>()
                })
                .collect();
        }
        found.extend(current.into_iter().filter(|d| d.is_dir()));
    }
    found
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{current_id, filed_shifts, layout, record_folders};

    struct Project(PathBuf);

    impl Project {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("ns-filed-{name}-{}", std::process::id()));
            fs::create_dir_all(&root).expect("a temporary project");
            Self(root)
        }

        fn file(&self, rel: &str, text: &str) {
            let at = self.0.join(".nightshift/archive").join(rel);
            fs::create_dir_all(at.parent().expect("a folder")).expect("the folder is made");
            fs::write(at, text).expect("the record is written");
        }

        fn shift(&self, folder: &str) {
            self.file(
                &format!("{folder}/punch-list.md"),
                "# Punch List — Night\n\n## Items\n",
            );
        }

        /// The name each filed folder's shift had while live.
        fn names(&self) -> Vec<(String, String)> {
            let table = layout().expect("the layout");
            filed_shifts(&table, &self.0)
                .expect("the archive reads")
                .into_iter()
                .map(|f| {
                    let name = f.live_name(&table).expect("its records read");
                    (f.archive, name)
                })
                .collect()
        }

        fn now(&self, id: &str) -> String {
            current_id(&layout().expect("the layout"), Path::new(&self.0), id)
                .expect("the archive reads")
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            if let Err(e) = fs::remove_dir_all(&self.0) {
                eprintln!("{} stays: {e}", self.0.display());
            }
        }
    }

    #[test]
    fn shifts_are_read_and_watched_where_the_project_files_them() {
        let p = Project::new("archive-root");
        let state = p.0.join(".nightshift");
        let put = |rel: &str, text: &str| {
            let at = state.join(rel);
            fs::create_dir_all(at.parent().expect("a folder")).expect("the folder is made");
            fs::write(at, text).expect("the record is written");
        };
        put("state-version", "4\n");
        put("rules.json", r#"{"archive": {"root": "history/shifts"}}"#);
        put(
            "history/shifts/night/punch-list.md",
            "# Punch List — Night\n\n## Items\n",
        );
        put("history/shifts/night/receipts/01-a-aa11.md", "# 1. A\n");
        assert_eq!(p.names(), [("night".to_owned(), "night".to_owned())]);
        let watched = record_folders(&state);
        for folder in ["history/shifts", "history/shifts/night/receipts"] {
            assert!(watched.contains(&state.join(folder)), "{folder}");
        }
        let touched = crate::app::timeline::shifts_touched(
            &p.0,
            &[".nightshift/history/shifts/night/punch-list.md".to_owned()],
        );
        assert_eq!(touched, Ok(vec!["night~night".to_owned()]));
        // One Archive refuses, as it names where live shifts are.
        put("rules.json", r#"{"archive": {"root": "shifts"}}"#);
        p.shift("plain");
        assert_eq!(p.names(), [("plain".to_owned(), "plain".to_owned())]);
    }

    const AT_WORK: &str = "a1 1794967200 1794970800 3600 1 1 ticked";

    #[test]
    fn a_filed_shift_keeps_the_name_its_records_call_it_by() {
        let p = Project::new("names");
        for folder in ["2026-11-18", "agents", "parked", "plain"] {
            p.shift(folder);
        }
        // The item was worked in an earlier shift first, and by an agent of this one last.
        p.file(
            "2026-11-18/receipts/01-a-aa11.md",
            &format!(
                "# 1. A\n\n<!-- session-data\n{AT_WORK} run=night-review-aa11\na0 1794880000 1794880900 900 1 1 stopped run=evening\n-->\n"
            ),
        );
        p.file(
            "agents/agents/helper-aa11/runtime/agent",
            "parent=dawn\nitem=aa11\n",
        );
        p.file(
            "parked/inbox/decisions/keep-it-k7qm.md",
            "---\nkind: decision\nrun: dusk\nitem: aa11\nstatus: approved\n---\n# Keep it\n\nYes.\n",
        );
        let names: Vec<(String, String)> = [
            ("2026-11-18", "night"),
            ("agents", "dawn"),
            ("parked", "dusk"),
            ("plain", "plain"),
        ]
        .map(|(folder, name)| (folder.to_owned(), name.to_owned()))
        .to_vec();
        assert_eq!(p.names(), names);
    }

    #[test]
    fn an_earlier_id_names_the_one_shift_it_was_given_to() {
        let p = Project::new("ids");
        for (folder, ended, id) in [
            ("night", "2026-11-18", "a11ce001"),
            ("night-shift-2", "2026-11-25", "b22ce002"),
        ] {
            p.shift(folder);
            p.file(&format!("{folder}/.shift-id"), &format!("{id}\n"));
            p.file(
                &format!("{folder}/receipts/morning-{ended}-{id}.md"),
                "# Morning\n",
            );
            p.file(
                &format!("{folder}/receipts/01-a-aa11.md"),
                &format!("<!-- session-data\n{AT_WORK} run=night\n-->\n"),
            );
        }
        for (earlier, now) in [
            ("2026-11-18~night", "night~night"),
            ("2026-11-25~night", "night-shift-2~night-shift-2"),
            // Filed the day after it ended, before the other one had.
            ("2026-11-19-night~night", "night~night"),
            ("shift-b22ce002~night", "night-shift-2~night-shift-2"),
            (
                "2026-11-25~night-review-aa11",
                "night-shift-2~night-shift-2-review-aa11",
            ),
            // Both had ended by then, and neither on that day.
            ("2026-12-01~night", "2026-12-01~night"),
            ("shift-c33~night", "shift-c33~night"),
            ("2026-11-18~evening", "2026-11-18~evening"),
            ("night~night", "night~night"),
            ("night", "night"),
        ] {
            assert_eq!(p.now(earlier), now, "{earlier}");
        }
    }

    #[test]
    fn a_shift_that_stays_in_its_group_is_found_with_its_records_and_agents() {
        let p = Project::new("grouped");
        p.shift("night");
        for shift in ["a", "b"] {
            p.shift(&format!("2026-12-04/runs/{shift}"));
            p.file(
                &format!("2026-12-04/runs/{shift}/run/shift-log.md"),
                "- ran\n",
            );
        }
        p.file("2026-12-04/runs/a/receipts/01-one-ab12.md", "# 1. One\n");
        p.file(
            "2026-12-04/runs/a/helpers/attempt2-ab12/run/helper",
            "parent=a\nitem=ab12\nrole=attempt2\n",
        );
        let ids: Vec<String> = crate::app::shifts::all(&p.0)
            .expect("the shifts read")
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(
            ids,
            [
                "2026-12-04~a",
                "2026-12-04~a-builder2-ab12",
                "2026-12-04~b",
                "night~night"
            ]
        );
        let (a, agents) = crate::app::shifts::one(&p.0, "2026-12-04~a").expect("the shift opens");
        assert_eq!((a.receipts.len(), agents.len()), (1, 1));
        let table = layout().expect("the layout");
        let log = super::in_folder(&table, &a.dir, "shift-log").expect("the log has a place");
        assert!(log.is_file(), "{}", log.display());
        let agent = super::folder_of(&p.0, "2026-12-04~a-attempt2-ab12").expect("it reads");
        assert_eq!(agent, Some(agents[0].dir.clone()), "an earlier id opens it");
    }
}
