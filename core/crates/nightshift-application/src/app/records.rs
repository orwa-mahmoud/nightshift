//! Reading a project's shift records for the app: where the layout keeps each file of a shift, and
//! reads that treat a missing file as absent and any other failure as an error that names it.

use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::checkout::git::GIT_FOLDER;
use crate::filing::filed_shift::{self as in_archive, RECORD_EXTENSION};
use crate::project::site::Site;
use crate::project::workspace::{records_folder, records_name};
use crate::record::record_files;
use crate::shift::punch_file;
use crate::verbs::start_preflight::worktree_root;
use nightshift_domain::layout::{
    LayoutTable, LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, STATE_FOLDER, WORKTREES_FOLDER,
};
use nightshift_domain::shift_records::{self as records, AgentRole, ShiftId};

use super::timeline;
use crate::kept::Kept;

/// Where the first layout kept the shift log, in the folder it was filed in.
const FIRST_SHIFT_LOG: &str = "shift-log.md";

/// Why an operation on a shift did not answer with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError {
    /// No such project, shift or file.
    NotFound,
    /// The records are there but cannot be read; the message names the file.
    Unreadable(String),
}

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("the records are not there"),
            Self::Unreadable(why) => f.write_str(why),
        }
    }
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

/// The layout keeps no `key` in a shift.
fn no_place(key: &str) -> RecordError {
    RecordError::Unreadable(format!("the layout keeps no {key} in a shift"))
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
        .ok_or_else(|| no_place(key))
}

/// Where the record `key` of the shift whose folder is `dir` is kept: at the current layout's
/// place, or for a shift that stays as layout 3 filed it, at layout 3's.
///
/// # Errors
/// The layout keeps no such per-shift file.
pub fn in_folder(table: &LayoutTable, dir: &Path, key: &str) -> Result<PathBuf, RecordError> {
    in_archive::in_folder(table, dir, key).ok_or_else(|| no_place(key))
}

/// Every agent of the shift whose folder is `dir`: its role, its item and its folder, by name.
///
/// # Errors
/// The agents' folder is there but cannot be listed.
pub fn agents_of(dir: &Path) -> Result<Vec<(AgentRole, String, PathBuf)>, RecordError> {
    let filed = in_archive::as_filed(dir);
    let agents = in_archive::agents_folder(dir);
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

fn site_of(project: &Path) -> Result<Site, RecordError> {
    Site::open(project, None)
        .map_err(|e| RecordError::Unreadable(format!("the layout table: {e:?}")))
}

/// The folder the filed shifts of `site` live in: the one `archive.root` names. A setting Archive
/// refuses has nothing filed under it, so the layout's own folder answers then.
fn archive_of(table: &LayoutTable, site: &Site) -> Result<PathBuf, RecordError> {
    match crate::filing::archive::root(site) {
        Some(root) => Ok(root),
        None => Ok(site.state().root().join(shared(table, ARCHIVE)?)),
    }
}

/// The folder the filed shifts of `project` live in.
///
/// # Errors
/// The layout keeps no archive, or its table cannot be read.
pub fn archive_root(table: &LayoutTable, project: &Path) -> Result<PathBuf, RecordError> {
    archive_of(table, &site_of(project)?)
}

/// The folder the filed shifts of `project` live in, relative to its records folder.
///
/// # Errors
/// As [`archive_root`].
pub fn archive_folder(table: &LayoutTable, project: &Path) -> Result<String, RecordError> {
    let site = site_of(project)?;
    Ok(relative(site.state().root(), &archive_of(table, &site)?))
}

/// # Errors
/// A row of the shipped layout table cannot be read.
pub fn layout() -> Result<&'static LayoutTable, RecordError> {
    crate::project::tables::layout_table()
        .map_err(|e| RecordError::Unreadable(format!("the layout table: {e:?}")))
}

/// `path` from `folder`, whether it opens with the name `folder` is given by or with the one the
/// disk resolves it to, with `/` between its folders; in full when it is outside.
#[must_use]
pub fn relative(folder: &Path, path: &Path) -> String {
    let below = |from: &Path| path.strip_prefix(from).ok().map(Path::to_path_buf);
    below(folder)
        .or_else(|| below(&crate::system::fs::resolved(folder).ok()?))
        .unwrap_or_else(|| path.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/")
}

/// # Errors
/// The record is there but cannot be read.
pub fn text(path: &Path) -> Result<Option<String>, RecordError> {
    record_files::text(path).map_err(|e| unreadable(path, &e))
}

/// The punch list whose first file is `path`, as one text.
///
/// # Errors
/// A file of it is there but cannot be read.
pub fn list_text(path: &Path) -> Result<Option<String>, RecordError> {
    punch_file::shown_if_there(path).map_err(|e| unreadable(path, &e))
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

    /// The name the shift had while it was live, else its folder's own.
    ///
    /// # Errors
    /// A record is there but cannot be read.
    pub fn live_name(&self, table: &LayoutTable) -> Result<String, RecordError> {
        static READ: Kept<PathBuf, String> = Kept::new();
        READ.or_read(
            self.dir.clone(),
            &self.dir,
            |_| true,
            || Ok(in_archive::live_name(table, &self.dir)?),
        )
    }

    /// The day the shift was archived; `None` when its records do not say.
    #[must_use]
    pub fn archived_on(&self) -> Option<String> {
        crate::filing::archive::archived_on(&self.dir)
    }

    /// The day the shift is ordered by among others: the day it was archived, else the one its
    /// folder's name opens with, else the day it ended.
    ///
    /// # Errors
    /// A record is there but cannot be read.
    pub fn day(&self, table: &LayoutTable) -> Result<Option<String>, RecordError> {
        match self.archived_on() {
            Some(day) => Ok(Some(day)),
            None => Ok(in_archive::day(table, &self.dir)?),
        }
    }

    /// The identity the shift was filed under.
    ///
    /// # Errors
    /// The file that keeps it cannot be read.
    pub(super) fn identity(&self) -> Result<Option<String>, RecordError> {
        Ok(text(&self.dir.join(SHIFT_ID_FILE))?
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
    filed_in(table, &archive_root(table, project)?, archive, name)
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
    let own = (name == archive).then(|| folder.clone());
    for dir in own.into_iter().chain([grouped]) {
        if is_folder(&dir)? && present(&in_folder(table, &dir, "punch-list")?)? {
            return Ok(Some(dir));
        }
    }
    let beside = folder.join(name);
    Ok((name != archive && is_shift_of_a_group(table, &beside)?).then_some(beside))
}

/// Whether the folder `dir`, straight inside an archive folder that groups several shifts, is one of
/// them: it keeps a shift's identity beside its punch list.
fn is_shift_of_a_group(table: &LayoutTable, dir: &Path) -> Result<bool, RecordError> {
    Ok(is_folder(dir)?
        && present(&dir.join(SHIFT_ID_FILE))?
        && present(&in_folder(table, dir, "punch-list")?)?)
}

/// Every filed shift of the project, by archive folder and name: the one discovery the shifts
/// list, a shift's page, its timeline and the live refresh all use, whatever layout named the
/// archive folders.
///
/// # Errors
/// A folder cannot be listed, or the layout keeps no archive.
pub fn filed_shifts(table: &LayoutTable, project: &Path) -> Result<Vec<Filed>, RecordError> {
    static READ: Kept<PathBuf, Vec<Filed>> = Kept::new();
    let root = archive_root(table, project)?;
    READ.or_read_if_told(root.clone(), &root, || filed_shifts_in(table, &root))
}

fn filed_shifts_in(table: &LayoutTable, root: &Path) -> Result<Vec<Filed>, RecordError> {
    let mut out = Vec::new();
    for archive in folder_names(root)? {
        let mut names = folder_names(&root.join(&archive).join(LAYOUT_3_SHIFTS_FOLDER))?;
        for name in folder_names(&root.join(&archive))? {
            if !names.contains(&name)
                && is_shift_of_a_group(table, &root.join(&archive).join(&name))?
            {
                names.push(name);
            }
        }
        names.retain(|n| *n != archive);
        names.push(archive.clone());
        for name in names {
            if let Some(dir) = filed_in(table, root, &archive, &name)? {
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

/// How many folders of the archive hold a shift's records and no list of its items, as the first
/// shifts were filed, and how many receipts those keep.
///
/// # Errors
/// A folder cannot be listed, or the layout keeps no archive.
pub fn filed_without_list(project: &Path) -> Result<(usize, usize), RecordError> {
    let table = layout()?;
    let root = archive_root(table, project)?;
    let listed = filed_shifts(table, project)?;
    let (mut folders, mut receipts) = (0, 0);
    for archive in folder_names(&root)? {
        if listed.iter().any(|filed| filed.archive == archive) {
            continue;
        }
        let dir = root.join(archive);
        let pages = in_folder(table, &dir, "receipts")?;
        let kept = is_folder(&pages)?;
        if !kept && !present(&dir.join(FIRST_SHIFT_LOG))? {
            continue;
        }
        folders += 1;
        if kept {
            let (_, files) = record_files::entries(&pages).map_err(|e| unreadable(&pages, &e))?;
            let other = timeline::receipts_pages(table)?;
            let its = files
                .iter()
                .filter(|name| timeline::is_receipt(name, &other));
            receipts += its.count();
        }
    }
    Ok((folders, receipts))
}

/// The decisions the parking lot of the filed shift in `dir` still holds as entries, each the
/// record it stands for after the path of that list; none for a live shift.
///
/// # Errors
/// A record is there but cannot be read.
pub fn listed_decisions(project: &Path, dir: &Path) -> Result<Vec<(String, String)>, RecordError> {
    let lists = in_archive::lists(dir);
    if lists.is_empty() {
        return Ok(Vec::new());
    }
    let site = site_of(project)?;
    if !dir.starts_with(archive_of(site.table(), &site)?) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for list in lists {
        let path = relative(site.state().root(), &list);
        for entry in in_archive::listed(&site, dir, &list)? {
            out.push((path.clone(), entry));
        }
    }
    Ok(out)
}

/// The title of the shift whose folder is `dir`, as its punch list gives it.
///
/// # Errors
/// The list is there but cannot be read.
pub fn title_at(table: &LayoutTable, dir: &Path) -> Result<Option<String>, RecordError> {
    let list = list_text(&in_folder(table, dir, "punch-list")?)?;
    Ok(records::punch_title(list.as_deref()))
}

/// What the shift that `plan` became is called, live or filed: the one that keeps that plan's
/// identity, else the only one that had that name while it was live. `None` when there is none.
///
/// # Errors
/// A record is there but cannot be read.
pub fn title_of_started(project: &Path, plan: &str) -> Result<Option<String>, RecordError> {
    let table = layout()?;
    let folder = records_folder(project).join(shared(table, "shifts")?);
    let live = folder_names(&folder)?;
    let filed = filed_shifts(table, project)?;
    let all = live.iter().map(|name| folder.join(name));
    for dir in all.chain(filed.iter().map(|f| f.dir.clone())) {
        let kept = crate::planning::plans::identity_at(&in_folder(table, &dir, "shift-identity")?);
        if kept.is_some_and(|i| i.id == plan) {
            return title_at(table, &dir);
        }
    }
    let mut called: Vec<PathBuf> = Vec::new();
    called.extend(live.iter().filter(|n| *n == plan).map(|n| folder.join(n)));
    for shift in filed {
        if shift.live_name(table)? == plan {
            called.push(shift.dir);
        }
    }
    match called.as_slice() {
        [only] => title_at(table, only),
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
        let ended = in_archive::ended_on(table, &filed.dir)?;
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
    let folder = records_folder(project)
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
        let dir = records_folder(project)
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
    let id = current_id(table, project, id)?;
    let Some(parsed) = records::parse_shift_id(&id) else {
        return Ok(None);
    };
    let Some((_, shift, dir)) = shift_dir(table, project, &id)? else {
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
            shift_dir(table, project, &owner_id)?.map(|(_, _, d)| d)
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

/// The path inside the records folder `root` of `project` that `given` names: from that folder, or
/// from the project, opened by the default folder's name, as a stored path always is, or by the
/// folder's own. That name can also be the name of a folder among the records, so it counts only
/// when it leads to one of them. `None` for a path that is not plain.
pub(super) fn inside<'a>(project: &Path, root: &Path, given: &'a str) -> Option<&'a str> {
    let plain = nightshift_domain::path_text::is_plain_relative;
    let below = |name: &str| -> Option<&'a str> { given.strip_prefix(name)?.strip_prefix('/') };
    below(STATE_FOLDER)
        .or_else(|| {
            below(&records_name(project)).filter(|rest| plain(rest) && root.join(rest).is_there())
        })
        .or(Some(given))
        .filter(|path| plain(path))
}

/// A Markdown record's text, by its path relative to the project or to its records folder, for
/// "Open the file". Only a plain `.md` file that really lies inside the records folder is read.
///
/// # Errors
/// No such record, a path that steps outside the records folder, or a file that cannot be read.
pub fn record_text(project: &Path, path: &str) -> Result<String, RecordError> {
    let root = records_folder(project);
    let file = inside(project, &root, path)
        .filter(|path| has_extension(path, RECORD_EXTENSION))
        .map(|path| root.join(path))
        .ok_or(RecordError::NotFound)?;
    let Some(text) = text(&file)? else {
        return Err(RecordError::NotFound);
    };
    // A folder on the way that is a link could lead outside the records folder.
    let real = |p: &Path| crate::system::fs::resolved(p).map_err(|e| unreadable(p, &e));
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

/// The part of a record folder's pattern that stands for each subfolder.
const EVERY_SUBFOLDER: &str = "*";

/// The folders under a records folder where records live, relative to it, `*` each subfolder.
/// Only these are watched: worktrees and saved evidence can hold whole code trees.
pub const RECORD_FOLDERS: [&str; 31] = [
    "",
    "shifts",
    "shifts/*",
    "shifts/*/items",
    "shifts/*/inbox",
    "shifts/*/inbox/decisions",
    "shifts/*/receipts",
    "shifts/*/runtime",
    "shifts/*/runtime/events",
    "shifts/*/agents/*/runtime",
    "shifts/*/agents/*/runtime/events",
    "plans",
    "plans/*",
    "plans/*/items",
    "plans/*/decisions",
    "staging",
    "inbox",
    "inbox/decisions",
    "archive",
    "archive/*",
    "archive/*/items",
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

/// Every real subfolder of `dir`; none, said on the way, when it cannot be listed.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    match record_files::entries(dir) {
        Ok((names, _)) => names.into_iter().map(|name| dir.join(name)).collect(),
        Err(e) => {
            eprintln!(
                "ns ui: listing {} for its records failed: {e}",
                dir.display()
            );
            Vec::new()
        }
    }
}

/// The real subfolder `name` of `dir`, when it is there; said on the way when that cannot be told.
fn subfolder(dir: &Path, name: &str) -> Option<PathBuf> {
    let folder = dir.join(name);
    record_files::is_folder(&folder)
        .unwrap_or_else(|e| {
            eprintln!(
                "ns ui: looking at {} for its records failed: {e}",
                folder.display()
            );
            false
        })
        .then_some(folder)
}

/// The record folders of one records folder, in two parts that are listed apart: the filed shifts
/// are many and seldom change, and the rest is few and changes as the shifts work.
pub struct RecordFolders {
    root: PathBuf,
    /// The folder the filed shifts live in, relative to `root`.
    archive: String,
}

impl RecordFolders {
    /// Those under `root`, which holds the records of `project`, whose archive is the folder it files
    /// its shifts in; without a project it is a folder of the person's own.
    #[must_use]
    pub fn of(root: &Path, project: Option<&Path>) -> Self {
        let archive = project
            .map_or_else(
                || Ok(ARCHIVE.to_owned()),
                |project| archive_folder(layout()?, project),
            )
            .unwrap_or_else(|e| {
                eprintln!(
                    "ns ui: the archive of {} was not found: {e:?}",
                    root.display()
                );
                ARCHIVE.to_owned()
            });
        Self {
            root: root.to_path_buf(),
            archive,
        }
    }

    /// The folder the filed shifts live in, there or not.
    #[must_use]
    pub fn archive(&self) -> PathBuf {
        self.root.join(&self.archive)
    }

    /// The record folders outside the archive that exist now.
    #[must_use]
    pub fn live(&self) -> BTreeSet<PathBuf> {
        self.listed(false)
    }

    /// The archive and the record folders of the shifts filed in it, as far as they exist now.
    #[must_use]
    pub fn filed(&self) -> BTreeSet<PathBuf> {
        self.listed(true)
    }

    /// The folders that exist now of the patterns of the archive, or of all the others, each `*`
    /// expanded to every real subfolder.
    fn listed(&self, in_archive: bool) -> BTreeSet<PathBuf> {
        let mut found = BTreeSet::new();
        let mut listed = BTreeMap::new();
        for pattern in RECORD_FOLDERS {
            let pattern = match pattern.strip_prefix(ARCHIVE) {
                Some(inside) if in_archive => format!("{}{inside}", self.archive),
                None if !in_archive => pattern.to_owned(),
                _ => continue,
            };
            let mut current = vec![self.root.clone()];
            for part in pattern.split('/').filter(|p| !p.is_empty()) {
                current = current
                    .iter()
                    .flat_map(|dir| {
                        if part == EVERY_SUBFOLDER {
                            listed
                                .entry(dir.clone())
                                .or_insert_with(|| subfolders(dir))
                                .clone()
                        } else {
                            Vec::from_iter(subfolder(dir, part))
                        }
                    })
                    .collect();
            }
            found.extend(current.into_iter().filter(|d| d.holds_folder()));
        }
        found
    }
}

/// The record folders under `root` that exist now, each `*` expanded to every real subfolder.
/// `root` holds the records of `project`, whose archive is the folder it files its shifts in;
/// without a project it is a folder of the person's own.
#[must_use]
pub fn record_folders(root: &Path, project: Option<&Path>) -> BTreeSet<PathBuf> {
    let folders = RecordFolders::of(root, project);
    let mut found = folders.live();
    found.extend(folders.filed());
    found
}

/// The folders in the records folder `root` of `project` that hold no record and may change far more
/// often than the records do: the worktrees with the code and builds in them, and Git's own. They
/// need not be there yet.
#[must_use]
pub fn beside_records(root: &Path, project: &Path) -> BTreeSet<PathBuf> {
    let chosen = Site::open(project, None)
        .inspect_err(|e| {
            eprintln!(
                "ns ui: the worktrees of {} were not found: {e}",
                project.display()
            );
        })
        .ok()
        .map(|site| crate::system::fs::resolved_or_same(&worktree_root(&site)));
    [root.join(WORKTREES_FOLDER), root.join(GIT_FOLDER)]
        .into_iter()
        .chain(chosen)
        .filter(|folder| folder != root && folder.starts_with(root))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crate::project::workspace::{records_folder, records_name, LINK_FILE};

    use super::{
        current_id, filed_shifts, layout, record_folders, record_text, relative, Filed, RecordError,
    };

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
            filed_shifts(table, &self.0)
                .expect("the archive reads")
                .into_iter()
                .map(|f| {
                    let name = f.live_name(table).expect("its records read");
                    (f.archive, name)
                })
                .collect()
        }

        fn now(&self, id: &str) -> String {
            current_id(layout().expect("the layout"), Path::new(&self.0), id)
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
        put("state-version", "5\n");
        put("rules.json", r#"{"archive": {"root": "history/shifts"}}"#);
        put(
            "history/shifts/night/punch-list.md",
            "# Punch List — Night\n\n## Items\n",
        );
        put("history/shifts/night/receipts/01-a-aa11.md", "# 1. A\n");
        assert_eq!(p.names(), [("night".to_owned(), "night".to_owned())]);
        let watched = record_folders(&state, Some(&p.0));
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

    #[test]
    fn records_kept_elsewhere_are_read_there_and_nothing_beside_them_is() {
        let p = Project::new("elsewhere");
        let project = p.0.join("harbor");
        fs::create_dir_all(&project).expect("the project is made");
        // One has the name of a folder the records hold themselves, one is outside the project.
        for place in ["harbor/plans", "notes/night"] {
            let folder = p.0.join(place);
            let put = |rel: &str, text: &str| {
                let at = folder.join(rel);
                fs::create_dir_all(at.parent().expect("a folder")).expect("the folder is made");
                fs::write(at, text).expect("the record is written");
            };
            put("state-version", "5\n");
            put("plans/night/plan.md", "# Night\n");
            put("shifts/live/punch-list.md", "# Punch List — Live\n");
            put("archive/filed/punch-list.md", "# Punch List — Filed\n");
            put("../secret.md", "no\n");
            let link = format!("{}\n", folder.display());
            fs::write(project.join(LINK_FILE), link).expect("the link is written");
            let (records, name) = (records_folder(&project), records_name(&project));

            let filed = filed_shifts(layout().expect("the layout"), &project).expect("it reads");
            let ids: Vec<String> = filed.iter().map(Filed::id).collect();
            assert_eq!(ids, ["filed~filed"], "{place}");
            let watched = record_folders(&records, Some(&project));
            assert!(watched.contains(&records.join("archive/filed")), "{place}");
            let changed = format!("{name}/shifts/live/punch-list.md");
            let touched = crate::app::timeline::shifts_touched(&project, &[changed]);
            assert_eq!(touched, Ok(vec!["live".to_owned()]), "{place}");

            let plan = relative(&project, &records.join("plans/night/plan.md"));
            for given in [
                "plans/night/plan.md",
                ".nightshift/plans/night/plan.md",
                &plan,
            ] {
                let read = record_text(&project, given);
                assert_eq!(read, Ok("# Night\n".to_owned()), "{given}");
            }
            for outside in [
                "../secret.md".to_owned(),
                ".nightshift/../secret.md".to_owned(),
                format!("{name}/../secret.md"),
                relative(&project, &records.with_file_name("secret.md")),
            ] {
                let read = record_text(&project, &outside);
                assert_eq!(read, Err(RecordError::NotFound), "{outside}");
            }
        }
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
        let log = super::in_folder(table, &a.dir, "shift-log").expect("the log has a place");
        assert!(log.is_file(), "{}", log.display());
        let agent = super::folder_of(&p.0, "2026-12-04~a-attempt2-ab12").expect("it reads");
        assert_eq!(agent, Some(agents[0].dir.clone()), "an earlier id opens it");
    }
}
