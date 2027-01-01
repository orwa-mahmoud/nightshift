//! The person's Nightshift projects: `projects.md` in their own configuration folder, one absolute
//! path a line. Setup and a shift add their project; the agents' own records name the projects the
//! person already works in.
//!
//! A listed folder whose link names a project is that project: a repository inside the folder it is
//! worked from, for example. Its line stays, and the project is listed once.
//!
//! The records folder a person chose for a project is a line of its own, its fields separated by a
//! tab: `# records<TAB><project><TAB><records folder>`. A folder they left to start fresh stays as
//! `# records before<TAB><project><TAB><folder>`. A release that knows neither reads them as remarks
//! and keeps them.

use crate::host::accounts;
use crate::project::paths::home_text;
use crate::record::growing_file;
use crate::system::agent_sessions;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::STATE_FOLDER;
use nightshift_domain::path_text::is_absolute;
use nightshift_domain::ports::agent_sessions::Places;

use crate::project::paths::resolved_as_far;
use crate::project::workspace::{
    folders, has_link, holds_records, is_chosen, workspace_regardless,
};
use crate::system::lock::PidLock;

/// The list's own name.
pub const LIST_FILE: &str = "projects.md";

/// The projects list: `$XDG_CONFIG_HOME/nightshift/projects.md`, `~/.config/…` without it, or
/// `%APPDATA%\nightshift\projects.md` on Windows.
#[must_use]
pub fn list_file() -> Option<PathBuf> {
    let folder = crate::project::paths::user_folder()?;
    Some(PathBuf::from(strip(&folder.to_string_lossy())).join(LIST_FILE))
}

/// The path without trailing separators, keeping `/` and a drive root `C:\`.
#[must_use]
pub fn strip(path: &str) -> String {
    let mut p = path.to_owned();
    loop {
        if p == "/" || (p.len() == 3 && p.as_bytes()[1] == b':' && p.ends_with('\\')) {
            break;
        }
        if p.ends_with('/') || p.ends_with('\\') {
            p.pop();
        } else {
            break;
        }
    }
    p
}

fn canonical_dir(path: &Path) -> Option<PathBuf> {
    path.holds_folder()
        .then(|| crate::system::fs::resolved(path).ok())
        .flatten()
}

fn has_prefix(path: &str, root: &str) -> bool {
    let (path, root) = (key(path), key(root));
    !root.is_empty() && (path == root || path.starts_with(&format!("{root}/")))
}

/// Whether a folder sits under the system's temporary folders.
#[must_use]
pub fn under_temp(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let canon = canonical_dir(Path::new(path))
        .map_or_else(|| path.to_owned(), |p| p.to_string_lossy().into_owned());
    let own = crate::system::env::temp_dir();
    let own = canonical_dir(&own).unwrap_or(own);
    let own = own.to_string_lossy();
    [
        &*own,
        "/tmp",
        "/private/tmp",
        "/var/folders",
        "/private/var/folders",
    ]
    .iter()
    .any(|root| has_prefix(&canon, root) || has_prefix(path, root))
}

/// Whether setup or a shift records this folder by itself: a temporary folder only when the list
/// is temporary too.
#[must_use]
pub fn records_by_itself(folder: &str, list: &Path) -> bool {
    !under_temp(folder)
        || list
            .parent()
            .is_some_and(|p| under_temp(&p.to_string_lossy()))
}

fn canon(raw: &str) -> Option<String> {
    if raw.is_empty() || raw.contains(['\n', '\r', '\t']) {
        return None;
    }
    let path = if is_absolute(raw) {
        PathBuf::from(raw)
    } else {
        crate::system::env::current_dir().ok()?.join(raw)
    };
    match canonical_dir(&path) {
        Some(dir) => Some(dir.to_string_lossy().into_owned()),
        None => Some(strip(&path.to_string_lossy())),
    }
}

/// The form two paths compare in: separators as `/`, and case folded where the file system
/// ignores it.
fn key(path: &str) -> String {
    let p = strip(&path.replace('\\', "/"));
    if cfg!(any(target_os = "macos", windows)) {
        p.to_lowercase()
    } else {
        p
    }
}

fn match_key(path: &str) -> String {
    let resolved = canonical_dir(Path::new(path))
        .map_or_else(|| path.to_owned(), |p| p.to_string_lossy().into_owned());
    key(&resolved)
}

fn line_path(line: &str) -> Option<String> {
    let line = line.trim().trim_end_matches('\r');
    if line.is_empty()
        || line.starts_with('#')
        || line.contains(['\n', '\r', '\t'])
        || !is_absolute(line)
    {
        return None;
    }
    Some(strip(line))
}

fn read_lines(file: &Path) -> Vec<String> {
    fs::read_to_string(file).map_or_default(|text| lines_of(&text))
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim_end_matches('\r').to_owned())
        .collect()
}

/// Every folder on the list, once each, in its order. Two of them can be one project, which
/// [`Listed`] tells.
///
/// # Errors
/// No per-user folder for the list.
pub fn paths() -> Result<Vec<String>, String> {
    let file = list_file().ok_or("no per-user folder for the project list")?;
    if !crate::project::state_dir::is_plain_file(&file) {
        return Ok(Vec::new());
    }
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for line in read_lines(&file) {
        let Some(path) = line_path(&line) else {
            continue;
        };
        let k = match_key(&path);
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        out.push(path);
    }
    Ok(out)
}

/// The folder of the project that `path` is: its own, or the one its link names. A folder that is
/// gone, or whose link cannot be followed, is its own.
fn project_at(path: &str) -> String {
    let folder = Path::new(path);
    if !has_link(folder) {
        return path.to_owned();
    }
    workspace_regardless(folder)
        .map(|project| project.to_string_lossy().into_owned())
        .ok()
        .filter(|project| match_key(project) != match_key(path))
        .unwrap_or_else(|| path.to_owned())
}

/// One project of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// The folder it is worked from: as its own line gives it, or as the link of a listed folder
    /// leads to it.
    pub path: String,
    /// The other folders on the list that are this project.
    pub also: Vec<String>,
}

/// The projects of the list, each once, in its order, under the form its folder compares in.
#[derive(Debug, Clone, Default)]
pub struct Listed(Vec<(String, Project)>);

impl Listed {
    /// Read the person's list.
    ///
    /// # Errors
    /// No per-user folder for the list.
    pub fn read() -> Result<Self, String> {
        Ok(paths()?.into_iter().fold(Self::default(), Self::with))
    }

    /// The list with the folder of its next line, `path`.
    fn with(mut self, path: String) -> Self {
        let folder = project_at(&path);
        let own = folder == path;
        let key = match_key(&folder);
        let Some((_, project)) = self.0.iter_mut().find(|(k, _)| *k == key) else {
            let also = if own { Vec::new() } else { vec![path] };
            self.0.push((key, Project { path: folder, also }));
            return self;
        };
        if own {
            project.path = path;
        } else {
            project.also.push(path);
        }
        self
    }

    pub fn projects(&self) -> impl Iterator<Item = &Project> {
        self.0.iter().map(|(_, project)| project)
    }

    /// The listed project the folder at `path` is, under any spelling and by its link.
    #[must_use]
    pub fn project(&self, path: &str) -> Option<&Project> {
        let key = match_key(&project_at(path));
        self.0
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, project)| project)
    }
}

/// What `list` prints: one path a line, a folder that is gone followed by a tab and `missing`.
///
/// # Errors
/// No per-user folder for the list.
pub fn list() -> Result<Vec<String>, String> {
    Ok(Listed::read()?
        .projects()
        .map(|project| {
            if Path::new(&project.path).holds_folder() {
                project.path.clone()
            } else {
                format!("{}\tmissing", project.path)
            }
        })
        .collect())
}

/// What a line opens with that names a project's records folder.
const RECORDS: &str = "# records";
/// What a line opens with that names a folder the project kept its records in before.
const RECORDS_BEFORE: &str = "# records before";

/// A line that says where a project keeps its records, or kept them before.
struct RecordsLine {
    before: bool,
    project: String,
    records: String,
}

impl RecordsLine {
    fn read(line: &str) -> Option<Self> {
        let mut fields = line.trim_end_matches('\r').split('\t');
        let before = match fields.next()? {
            RECORDS => false,
            RECORDS_BEFORE => true,
            _ => return None,
        };
        let (project, records) = (fields.next()?, fields.next()?);
        (is_absolute(project) && is_absolute(records)).then(|| Self {
            before,
            project: project.to_owned(),
            records: records.to_owned(),
        })
    }

    fn text(&self) -> String {
        let opens = if self.before { RECORDS_BEFORE } else { RECORDS };
        format!("{opens}\t{}\t{}", self.project, self.records)
    }
}

/// Every records line of the list, in its order; none without a list.
fn records_lines() -> Vec<RecordsLine> {
    list_file()
        .filter(|file| crate::project::state_dir::is_plain_file(file))
        .map_or_default(|file| {
            read_lines(&file)
                .iter()
                .filter_map(|l| RecordsLine::read(l))
                .collect()
        })
}

/// The records lines of `project`. Their text is compared first, and the disk is asked whether
/// another path names the same folder only when no line gives this one.
fn records_lines_of(project: &Path) -> Vec<RecordsLine> {
    let mut all = records_lines();
    if all.is_empty() {
        return all;
    }
    let given = key(&project.to_string_lossy());
    let real = match_key(&project.to_string_lossy());
    let by_text = |l: &RecordsLine| [&given, &real].contains(&&key(&l.project));
    if all.iter().any(by_text) {
        all.retain(by_text);
    } else {
        all.retain(|l| match_key(&l.project) == real);
    }
    all
}

/// The records folder the person's list names for `project`, there or not; `None` when it names
/// none.
#[must_use]
pub fn records_of(project: &Path) -> Option<PathBuf> {
    records_lines_of(project)
        .into_iter()
        .find(|l| !l.before)
        .map(|l| PathBuf::from(l.records))
}

/// The folders `project` kept its records in before that still hold them, the last one left first.
#[must_use]
pub fn records_before(project: &Path) -> Vec<PathBuf> {
    records_lines_of(project)
        .into_iter()
        .rev()
        .filter(|l| l.before)
        .map(|l| PathBuf::from(l.records))
        .filter(|folder| holds_records(folder))
        .collect()
}

/// Every project the list names a records folder for and that is there, with that folder resolved.
#[must_use]
pub fn records_by_project() -> Vec<(PathBuf, PathBuf)> {
    records_lines()
        .into_iter()
        .filter(|l| !l.before)
        .map(|l| {
            (
                resolved_as_far(Path::new(&l.project)),
                resolved_as_far(Path::new(&l.records)),
            )
        })
        .filter(|(project, _)| project.holds_folder())
        .collect()
}

/// `folder` as a records line names it.
fn field(folder: &Path) -> Result<String, String> {
    let path = resolved_as_far(folder).to_string_lossy().into_owned();
    if path.contains(['\n', '\r', '\t']) || !is_absolute(&path) {
        return Err(format!(
            "projects: {path} cannot be listed: a listed folder is a whole path with no tab or line break in it"
        ));
    }
    Ok(strip(&path))
}

/// Whether `folder` is gone from a place that is still there, unlike one on a disk that is not
/// connected.
fn is_gone(folder: &Path) -> bool {
    !folder.holds_folder() && folder.parent().is_some_and(Path::holds_folder)
}

/// Name `records` as the records folder of `project` in the person's list, or no folder with `None`,
/// which leaves the choice to the project's link or the default. `left` is a folder its records are
/// in until now: it is kept as one to go back to for as long as it is there. Before the records
/// themselves are moved, it says where they still are; naming the same folder again afterwards drops
/// it.
///
/// # Errors
/// A path that cannot be listed, or a list that cannot be read or written; the message names it.
pub fn keep_records(
    project: &Path,
    records: Option<&Path>,
    left: Option<&Path>,
) -> Result<(), String> {
    let own = field(project)?;
    let records = records.map(field).transpose()?;
    let left = left.map(field).transpose()?;
    let used = match &records {
        Some(folder) => folder.clone(),
        None => field(&project.join(STATE_FOLDER))?,
    };
    rewrite(|mut lines| {
        let before: Vec<String> = taken(&mut lines, &own)
            .into_iter()
            .filter(|l| l.before)
            .map(|l| l.records)
            .filter(|folder| Some(folder) != left.as_ref())
            .chain(left.clone())
            .filter(|folder| *folder != used && !is_gone(Path::new(folder)))
            .collect();
        let line = |before: bool, records: String| {
            RecordsLine {
                before,
                project: own.clone(),
                records,
            }
            .text()
        };
        let named = records
            .clone()
            .into_iter()
            .map(|folder| line(false, folder))
            .chain(before.into_iter().map(|folder| line(true, folder)));
        let target = match_key(&own);
        let after = lines
            .iter()
            .position(|l| line_path(l).is_some_and(|p| match_key(&p) == target))
            .map_or(lines.len(), |at| at + 1);
        let rest = lines.split_off(after);
        lines.extend(named);
        lines.extend(rest);
        Ok((lines, ()))
    })
}

/// Take what the list says of the records of `project` out of it: the folder it names, and the ones
/// kept to go back to.
///
/// # Errors
/// A list that cannot be read or written; the message names it.
pub fn forget_records(project: &Path) -> Result<(), String> {
    if records_lines_of(project).is_empty() {
        return Ok(());
    }
    let own = field(project)?;
    rewrite(|mut lines| {
        taken(&mut lines, &own);
        Ok((lines, ()))
    })
}

/// The records lines of the project at `own`, taken out of `lines`.
fn taken(lines: &mut Vec<String>, own: &str) -> Vec<RecordsLine> {
    let target = match_key(own);
    let mut theirs = Vec::new();
    lines.retain(|line| {
        let found = RecordsLine::read(line).filter(|l| match_key(&l.project) == target);
        let kept = found.is_none();
        theirs.extend(found);
        kept
    });
    theirs
}

/// What to do with a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// List it, unless it is a folder inside another project.
    Add,
    /// List it as a project of its own, also inside another one.
    AddAsOwn,
    Remove,
}

fn write(file: &Path, lines: &[String]) -> io::Result<()> {
    if lines.is_empty() {
        return match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let text = lines.iter().fold(String::new(), |out, l| out + l + "\n");
    crate::system::write::replace(file, &text)
}

/// What a change of the list came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Did {
    Added,
    /// The project was on the list before.
    Already,
    /// The folder is inside another project, whose folder the change names, and was not added.
    Inside,
    Removed,
}

/// A change of the list, which prints as its word, a tab and the project's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub did: Did,
    /// The project's folder, as the list gives it.
    pub path: String,
}

impl Did {
    /// The word a command prints and the app's contract knows it by.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Already => "already",
            Self::Inside => "inside",
            Self::Removed => "removed",
        }
    }
}

impl std::fmt::Display for Changed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}\t{}", self.did.word(), self.path)
    }
}

/// Add or remove the project that one folder is. Every listed folder that is the project counts: a
/// second one is not added, and a removal takes them all.
///
/// # Errors
/// The message the shell prints for a folder that is not one, a list that is a link, a folder
/// that is not listed, or a write that failed.
pub fn change(op: Change, raw: &str) -> Result<Changed, String> {
    let named = canon(raw).ok_or_else(|| format!("projects: not a folder: {raw}"))?;
    if op != Change::Remove && !Path::new(&named).holds_folder() {
        return Err(format!("projects: not a folder: {raw}"));
    }
    let project = project_at(&named);
    rewrite(|lines| {
        let (mut keep, listed) = deduplicated(lines, &match_key(&project), op);
        let did = match (op, &listed) {
            (Change::Remove, InList::No) => return Err(format!("projects: not listed: {raw}")),
            (Change::Remove, _) => Did::Removed,
            (_, InList::Itself(_) | InList::ByLink) => Did::Already,
            (Change::Add, InList::No) => {
                if let Some(path) = around(&project) {
                    let did = Did::Inside;
                    return Ok((keep, Changed { did, path }));
                }
                Did::Added
            }
            (Change::AddAsOwn, InList::No) => Did::Added,
        };
        let path = match listed {
            InList::Itself(line) => line,
            InList::ByLink | InList::No => {
                if op != Change::Remove {
                    keep.push(project.clone());
                }
                project.clone()
            }
        };
        if op == Change::Remove {
            taken(&mut keep, &path);
        }
        Ok((keep, Changed { did, path }))
    })
}

/// The project with records that the folder `project` is inside, when it has none of its own.
fn around(project: &str) -> Option<String> {
    canon(&workspace_of(project)?).filter(|holder| match_key(holder) != match_key(project))
}

/// Write the list again as `edit` makes it of its lines, while no other process writes it, and
/// answer what `edit` says. An `edit` that fails leaves the list as it is. An edit that
/// changes nothing writes nothing and takes no lock: adding a project already listed is
/// already done, not a failure, and it succeeds where the list's folder is not writable, as
/// inside a worker's sandbox.
fn rewrite<T>(
    mut edit: impl FnMut(Vec<String>) -> Result<(Vec<String>, T), String>,
) -> Result<T, String> {
    let file = list_file().ok_or("projects: no per-user folder for the project list")?;
    if file.is_link() {
        return Err(format!("projects: {} is a symlink", file.display()));
    }
    if file.is_there() && !file.holds_file() {
        return Err(format!("projects: {} is not a file", file.display()));
    }
    let read = |file: &Path| match fs::read_to_string(file) {
        Ok(text) => Ok(lines_of(&text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("projects: cannot read {}: {e}", file.display())),
    };
    let lines = read(&file)?;
    let (edited, said) = edit(lines.clone())?;
    if edited == lines {
        return Ok(said);
    }
    let dir = file.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(|_| format!("projects: cannot create {}", dir.display()))?;
    let _lock = PidLock::acquire(&dir.join(".projects.md.lock.d"), 10);
    // Read and edit again under the lock: another writer may have made this very change
    // since the first read, and then there is still nothing to write.
    let lines = read(&file)?;
    let (edited, said) = edit(lines.clone())?;
    if edited != lines {
        write(&file, &edited).map_err(|_| format!("projects: cannot write {}", file.display()))?;
    }
    Ok(said)
}

/// Whether a project is on the list.
enum InList {
    /// By a line of its own, with the path it gives.
    Itself(String),
    /// Only by a folder whose link names it.
    ByLink,
    No,
}

/// The list's lines with each folder listed once, and every folder that is the project `target`
/// names dropped for a removal; and whether that project was listed.
fn deduplicated(lines: Vec<String>, target: &str, op: Change) -> (Vec<String>, InList) {
    let (mut keep, mut seen) = (Vec::new(), Vec::<String>::new());
    let mut listed = InList::No;
    for line in lines {
        let Some(path) = line_path(&line) else {
            keep.push(line);
            continue;
        };
        let k = match_key(&path);
        if seen.contains(&k) {
            continue;
        }
        let is_target = k == target || match_key(&project_at(&path)) == target;
        seen.push(k.clone());
        if k == target {
            listed = InList::Itself(path);
        } else if is_target && matches!(listed, InList::No) {
            listed = InList::ByLink;
        }
        if op != Change::Remove || !is_target {
            keep.push(line);
        }
    }
    (keep, listed)
}

fn unjson(text: &str) -> String {
    text.replace("\\/", "/")
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
}

fn cwd_in(text: &str) -> Option<String> {
    let at = text.find("\"cwd\":\"")? + "\"cwd\":\"".len();
    let end = text[at..].find('"')?;
    Some(unjson(&text[at..at + end]))
}

/// Each Claude Code project's working folder, from the newest of its three latest sessions that
/// names one.
pub(crate) fn claude_folders() -> Vec<String> {
    let mut out = Vec::new();
    for dir in accounts::settings_folders("claude")
        .into_iter()
        .filter_map(|settings| fs::read_dir(settings.join("projects")).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter(|d| d.path().holds_folder())
    {
        let Ok(files) = fs::read_dir(dir.path()) else {
            continue;
        };
        let mut sessions: Vec<(std::time::SystemTime, PathBuf)> = files
            .filter_map(Result::ok)
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
            .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?, p)))
            .collect();
        sessions.sort_by_key(|s| std::cmp::Reverse(s.0));
        for (_, file) in sessions.into_iter().take(3) {
            let named = growing_file::first_to_last(&file, |mut lines| {
                (&mut lines).find_map(|line| cwd_in(&line))
            });
            if let Ok(Some(cwd)) = named {
                out.push(cwd);
                break;
            }
        }
    }
    out
}

/// The folder each Codex session ran in, also of one that Codex has compressed since.
pub(crate) fn codex_folders() -> Vec<String> {
    let Some(codex) = agent_sessions::all()
        .iter()
        .find(|one| one.agent() == "codex")
    else {
        return Vec::new();
    };
    let places = Places {
        settings: accounts::settings_folders("codex"),
        ..Places::default()
    };
    let found = match codex.find(&places) {
        Ok(found) => found.unwrap_or_default(),
        Err(why) => {
            eprintln!("ns: the folders of Codex's sessions could not be read: {why}");
            return Vec::new();
        }
    };
    found
        .sessions
        .into_iter()
        .filter_map(|session| {
            let told = session.told.folder.clone();
            told.or_else(|| codex.words(&session).ok()?.folder)
        })
        .collect()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = text.get(i + 1..i + 3).filter(|_| bytes[i] == b'%');
        if let Some(value) = code.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            out.push(value);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The folder where the system's desktop applications keep their data; `None` when Windows names none.
pub(crate) fn applications_folder() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        Some(PathBuf::from(home_text()).join("Library/Application Support"))
    } else if cfg!(windows) {
        crate::system::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        Some(
            crate::system::env::var_os("XDG_CONFIG_HOME")
                .map_or_else(|| PathBuf::from(home_text()).join(".config"), PathBuf::from),
        )
    }
}

/// Every local folder Cursor opened.
pub(crate) fn cursor_folders() -> Vec<String> {
    let Some(root) = applications_folder().map(|at| at.join("Cursor/User/workspaceStorage")) else {
        return Vec::new();
    };
    let Ok(dirs) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dir in dirs.filter_map(Result::ok) {
        let Ok(text) = fs::read_to_string(dir.path().join("workspace.json")) else {
            continue;
        };
        let Some(at) = text.find("\"folder\"") else {
            continue;
        };
        let rest = text[at + "\"folder\"".len()..].trim_start();
        let Some(rest) = rest.strip_prefix(':').map(str::trim_start) else {
            continue;
        };
        let Some(url) = rest.strip_prefix("\"file://") else {
            continue;
        };
        let Some(end) = url.find('"') else { continue };
        let mut path = percent_decode(&url[..end]);
        let b = path.as_bytes();
        if b.len() >= 4
            && b[0] == b'/'
            && b[1].is_ascii_alphabetic()
            && b[2] == b':'
            && b[3] == b'/'
        {
            path.remove(0);
        }
        out.push(path);
    }
    out
}

/// The Nightshift workspace a folder belongs to: it, or a folder above it short of the home
/// folder, holding a records folder or one the person's list or a link names. A folder inside the
/// records names none.
fn workspace_of(folder: &str) -> Option<String> {
    let mut d = folder.replace('\\', "/");
    if d.split('/').skip(1).any(|part| part == STATE_FOLDER) {
        return None;
    }
    let real = crate::system::fs::resolved(folder).ok();
    d = strip(&d);
    let home = home_text();
    while !d.is_empty() && d != home {
        if is_chosen(Path::new(&d)) {
            let at = folders(Path::new(&d)).ok()?;
            let in_records = real
                .as_ref()
                .is_some_and(|real| *real != at.workspace && real.starts_with(&at.records));
            return (!in_records).then(|| at.workspace.to_string_lossy().into_owned());
        }
        if crate::project::state_dir::is_plain_folder(&Path::new(&d).join(STATE_FOLDER)) {
            return Some(d);
        }
        let parent = d.rfind('/').map_or_default(|at| d[..at].to_owned());
        if parent.is_empty() || (parent.len() == 2 && parent.as_bytes()[1] == b':') || parent == d {
            return None;
        }
        d = parent;
    }
    None
}

/// The Nightshift projects the agents worked in that the list does not hold yet.
///
/// # Errors
/// No per-user folder for the list.
pub fn found() -> Result<Vec<String>, String> {
    let file = list_file().ok_or("no per-user folder for the project list")?;
    let listed = Listed::read()?;
    let mut folders: Vec<String> = crate::host::hosts::names()
        .into_iter()
        .filter_map(crate::host::hosts::adapter)
        .flat_map(crate::host::host_adapter::HostAdapter::project_folders)
        .collect();
    folders.sort();
    folders.dedup();
    let (mut seen, mut out) = (Vec::new(), Vec::new());
    for folder in folders.iter().filter(|f| !f.is_empty()) {
        let Some(ws) = workspace_of(folder) else {
            continue;
        };
        let Some(canonical) = canon(&ws) else {
            continue;
        };
        if !Path::new(&canonical).holds_folder() || !records_by_itself(&canonical, &file) {
            continue;
        }
        let k = match_key(&canonical);
        if seen.contains(&k) || listed.project(&canonical).is_some() {
            continue;
        }
        seen.push(k);
        out.push(canonical);
    }
    Ok(out)
}

/// Record a workspace once on the person's project list, unless it sits under a temporary folder
/// the list itself does not.
///
/// # Errors
/// The workspace could not be recorded; the message names it.
pub fn remember(workspace: &Path) -> Result<(), String> {
    let folder = workspace.display().to_string();
    if !workspace.holds_folder() {
        return Ok(());
    }
    let Some(file) = list_file() else {
        return Ok(());
    };
    let list_dir = file.parent().map_or_default(|p| p.display().to_string());
    if under_temp(&folder) && !under_temp(&list_dir) {
        return Ok(());
    }
    change(Change::AddAsOwn, &folder)
        .map(|_| ())
        .map_err(|e| format!("projects: could not record {folder} ({e})"))
}

#[cfg(test)]
mod tests {
    use super::under_temp;

    /// On every system: Windows names its temporary folder in a way of its own.
    #[test]
    fn a_project_in_the_system_s_temporary_folder_is_told_from_one_that_lasts() {
        assert!(under_temp(&std::env::temp_dir().to_string_lossy()));
        assert!(!under_temp("/srv/projects/harbour"));
    }
}
