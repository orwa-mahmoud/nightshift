//! What Git makes of a project's records folder: the repository that holds the records and
//! whether others get them through it, the files it tracks, and which paths its ignore rules keep
//! out, now or under another `.gitignore` text.
//! Only Git answers whether a path is ignored: another text is tried in a scratch repository that
//! carries the same ignore files and folders, never by writing the person's own. Nothing here
//! stages, untracks, commits or touches a remote.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nightshift_domain::events::stream_name;
use nightshift_domain::layout::{RowKind, LAYOUT_VERSION, STATE_VERSION_FILE};
use nightshift_domain::path_text::is_absolute;
use nightshift_domain::sharing::{
    recorded, split, with_project_history, Category, Choice, Target, PROJECT_HISTORY,
};
use nightshift_domain::state_kind::StateKind;

use crate::checkout::git;
use crate::project::paths::shown;
use crate::project::setup;
use crate::project::site::Site;
use crate::project::state_dir::{self, is_plain_folder};
use crate::project::workspace::records_folder;

/// The ignore file Git reads in a folder.
pub const IGNORE_FILE: &str = ".gitignore";
/// The name a question to Git gives one instance of a `*` segment that has none on disk yet.
pub const PROBE: &str = "_";
/// The file that tells Git how to merge the records of a folder.
const MERGE_FILE: &str = ".gitattributes";
/// How the shared records merge, as a project that shares its first ones gets it.
const MERGES: &str = include_str!(
    "../../../../../plugins/nightshift/skills/nightshift/references/templates/gitattributes.txt"
);

/// The repository that holds a workspace's records: the state folder's own once it has a remote,
/// else the one the state folder is in.
#[derive(Debug, Clone)]
pub struct Repo {
    /// The repository's top folder; the folder the state folder is in when that is in none.
    pub top: PathBuf,
    pub state: PathBuf,
    /// Whether there is a Git repository at all.
    pub online: bool,
    /// Whether the state folder keeps a private backup: a repository of its own with no remote,
    /// which the project's Git sees as a folder it cannot look into.
    pub backup: bool,
    /// Whether the rule [`hidden_whole`] wrote is taken for gone, as it is once something is shared.
    opened: bool,
    /// What a path inside the state folder opens with when Git names it from the top:
    /// `/`-separated with its last `/`, and empty when the state folder is the top itself.
    prefix: String,
}

/// `path` as the disk spells it, or as given when it cannot be resolved.
fn canonical(path: &Path) -> PathBuf {
    crate::system::fs::resolved_or_same(path)
}

impl Repo {
    /// The repository that holds the records of the workspace at `workspace`.
    #[must_use]
    pub fn of(workspace: &Path) -> Self {
        let state = records_folder(workspace);
        Self::own(&state).unwrap_or_else(|| Self::enclosing(workspace, state))
    }

    /// The repository the folder that holds the state folder `state` is in, whatever that keeps for
    /// itself; `state` may not be there yet.
    #[must_use]
    pub fn enclosing(workspace: &Path, state: PathBuf) -> Self {
        let beside = state
            .ancestors()
            .skip(1)
            .find(|folder| folder.holds_folder())
            .unwrap_or(workspace)
            .to_path_buf();
        Self::holding(&beside, state)
    }

    /// The repository the state folder `state` keeps for itself, when it has a remote.
    fn own(state: &Path) -> Option<Self> {
        if !git::holds_repository(state) {
            return None;
        }
        let top = canonical(state);
        let its_own = git::toplevel(state).is_some_and(|t| canonical(&t) == top);
        (its_own && git::has_remote(state)).then(|| Self {
            top,
            state: state.to_path_buf(),
            online: true,
            backup: false,
            opened: false,
            prefix: String::new(),
        })
    }

    /// The repository the workspace itself is in, whatever its state folder keeps: the one that
    /// answers for the project's other files.
    #[must_use]
    pub fn around(workspace: &Path) -> Self {
        Self::holding(workspace, records_folder(workspace))
    }

    /// The repository the folder `within` is in, as it names the state folder `state`: by its full
    /// path, which no file of the repository has, when `state` is outside it.
    fn holding(within: &Path, state: PathBuf) -> Self {
        let found = git::toplevel(within).map(|t| canonical(&t));
        let online = found.is_some();
        let top = found.unwrap_or_else(|| canonical(within));
        let at = match (state.parent(), state.file_name()) {
            (Some(parent), Some(name)) => canonical(parent).join(name),
            _ => canonical(&state),
        };
        let state_rel = at
            .strip_prefix(&top)
            .map_or_else(|_| shown(&at), crate::project::paths::shown);
        Self {
            top,
            online,
            backup: git::holds_repository(&state),
            opened: false,
            state,
            prefix: format!("{state_rel}/"),
        }
    }

    /// `rel` (inside the state folder) as Git names it from the top.
    #[must_use]
    pub fn from_top(&self, rel: &str) -> String {
        format!("{}{rel}", self.prefix)
    }

    /// `path`, which Git names from the top, as the state folder names it; `None` for one that is
    /// not inside it.
    #[must_use]
    pub fn in_state<'a>(&self, path: &'a str) -> Option<&'a str> {
        path.strip_prefix(self.prefix.as_str())
    }

    /// Whether others get the records through Git, as far as its ignore rules let them in: from
    /// the state folder's own repository, or from the project's once the state folder has an
    /// ignore file.
    #[must_use]
    pub fn shared(&self) -> bool {
        self.shared_under(self.state.join(IGNORE_FILE).holds_file())
    }

    /// As [`shared`](Self::shared), for a caller that knows whether the state folder has ignore
    /// rules of its own.
    #[must_use]
    pub fn shared_under(&self, own_rules: bool) -> bool {
        self.holds_state() && !self.backup && (own_rules || self.prefix.is_empty())
    }

    /// Whether the state folder is in the repository, there or not.
    #[must_use]
    pub fn holds_state(&self) -> bool {
        self.online && !is_absolute(&self.prefix)
    }

    /// Whether the repository that has the state folder in it lets Git see that folder: no ignore
    /// rule of the repository keeps it out. The folder's own rules go where it goes, so where it
    /// has any they do not count.
    ///
    /// # Errors
    /// Git cannot answer.
    pub fn sees_state(&self) -> Result<bool, String> {
        let asked = if self.state.join(IGNORE_FILE).holds_file() {
            self.state_rel().to_owned()
        } else {
            self.from_top(STATE_VERSION_FILE)
        };
        Ok(self.holds_state() && ignored_now(self, &[asked])?.is_empty())
    }

    /// The ignore rule that keeps the whole state folder out of the repository, and nothing else.
    #[must_use]
    pub fn hiding_rule(&self) -> String {
        let mut rule = String::from("/");
        for c in self.prefix.chars() {
            if matches!(c, '\\' | '*' | '?' | '[') {
                rule.push('\\');
            }
            rule.push(c);
        }
        rule
    }

    /// The same repository without the rule [`hidden_whole`] wrote, to ask what it would let in.
    #[must_use]
    pub fn opened(&self) -> Self {
        Self {
            opened: true,
            ..self.clone()
        }
    }

    /// Whether the state folder has ignore rules of its own.
    #[must_use]
    pub fn has_rules(&self) -> bool {
        self.state.join(IGNORE_FILE).is_named()
    }

    /// The state folder as Git names it from the top, with no `/` at its end.
    fn state_rel(&self) -> &str {
        self.prefix.trim_end_matches('/')
    }

    /// What names every file of the state folder to a Git command run at the top.
    fn pathspec(&self) -> &str {
        if self.prefix.is_empty() {
            "."
        } else {
            self.state_rel()
        }
    }
}

/// A file of the state folder that is private wherever the records are kept.
const PRIVATE_FILE: &str = "runtime/work-target";

/// Whether Git sees the private files of the state folder, so they would go wherever the repository
/// goes.
///
/// # Errors
/// Git cannot answer.
pub fn is_open(repo: &Repo) -> Result<bool, String> {
    Ok(!repo.backup
        && repo.holds_state()
        && ignored_now(repo, &[repo.from_top(PRIVATE_FILE)])?.is_empty())
}

/// Keep a state folder nobody shares out of Git, for this copy of the repository alone. One that has
/// rules of its own, or that Git tracks already, stays as it is. Answers whether it was hidden.
///
/// # Errors
/// Git cannot answer, or the rule cannot be written.
pub fn hidden_whole(repo: &Repo) -> Result<bool, String> {
    if repo.has_rules() || !is_open(repo)? || !tracked(repo)?.is_empty() {
        return Ok(false);
    }
    setup::hide_from_git(&repo.top, &repo.hiding_rule())
        .map(|()| true)
        .map_err(|e| format!("{} cannot be kept out of Git: {e}", repo.state.display()))
}

/// Take away the rule [`hidden_whole`] wrote, so the state folder's own rules say what Git sees. It
/// stays for a state folder that is a repository of its own, which the project's Git has no use for.
///
/// # Errors
/// The rule cannot be taken out.
pub fn shown_again(repo: &Repo) -> Result<(), String> {
    if repo.backup || repo.prefix.is_empty() {
        return Ok(());
    }
    setup::show_to_git(&repo.top, &repo.hiding_rule())
        .map_err(|e| format!("Git still leaves {} out: {e}", repo.state.display()))
}

/// A line of somebody's own that leaves the whole state folder out of Git.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// The file that holds it, as Git names it.
    pub file: String,
    pub line: String,
}

/// The line that leaves the whole state folder out of Git, other than the one [`hidden_whole`]
/// wrote; `None` when there is none.
///
/// # Errors
/// Git cannot answer.
pub fn left_out_by(repo: &Repo) -> Result<Option<LeftOut>, String> {
    if !repo.holds_state() || repo.prefix.is_empty() {
        return Ok(None);
    }
    let found = git::ignored(&repo.top, &[], &[repo.state_rel().to_owned()])?;
    Ok(found
        .into_iter()
        .find(|one| one.rule != repo.hiding_rule())
        .map(|one| LeftOut {
            file: one.file,
            line: one.rule,
        }))
}

/// Every file and folder under the state folder, relative to it, `/`-separated, in byte order;
/// links are not followed, and a repository of its own, the state folder's or a worktree's inside
/// it, is left out.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    pub files: Vec<String>,
    pub dirs: Vec<String>,
}

/// What a folder or an entry that cannot be read is reported as.
fn unreadable(path: &Path, e: &std::io::Error) -> String {
    format!("{} cannot be read: {e}", path.display())
}

/// `name` inside the folder `rel` names, `/`-separated; `rel` empty is the state folder itself.
fn joined(rel: &str, name: String) -> String {
    if rel.is_empty() {
        name
    } else {
        format!("{rel}/{name}")
    }
}

/// Adds everything under `dir`, named from `rel`, to `out`. A folder that holds a repository of
/// its own, such as a shift's worktree, is listed but not walked: its files are that repository's.
/// One that is gone by the time it is read, as a lock of a shift at work is, holds nothing.
fn walk_tree(dir: &Path, rel: &str, out: &mut Tree) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        read => read.map_err(|e| unreadable(dir, &e))?,
    };
    for entry in entries {
        let entry = entry.map_err(|e| unreadable(dir, &e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if rel.is_empty() && name == git::GIT_FOLDER {
            continue;
        }
        let path = joined(rel, name);
        let kind = entry
            .file_type()
            .map_err(|e| unreadable(&entry.path(), &e))?;
        if !kind.is_dir() {
            out.files.push(path);
            continue;
        }
        out.dirs.push(path.clone());
        if !git::holds_repository(&entry.path()) {
            walk_tree(&entry.path(), &path, out)?;
        }
    }
    Ok(())
}

/// The state folder's tree.
///
/// # Errors
/// A folder that cannot be read.
pub fn tree(state: &Path) -> Result<Tree, String> {
    let mut out = Tree::default();
    if is_plain_folder(state) {
        walk_tree(state, "", &mut out)?;
    }
    out.files.sort();
    out.dirs.sort();
    Ok(out)
}

fn nul_list(bytes: &[u8], strip: &str) -> BTreeSet<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .map(|p| p.strip_prefix(strip).map_or(p.clone(), str::to_owned))
        .collect()
}

/// The files under the state folder Git tracks, relative to it; none when no repository holds it.
///
/// # Errors
/// Git cannot list them.
pub fn tracked(repo: &Repo) -> Result<BTreeSet<String>, String> {
    if !repo.online {
        return Ok(BTreeSet::new());
    }
    let (_, out) = git::exchange(
        &repo.top,
        &["ls-files", "-z", "--full-name", "--", repo.pathspec()],
        &[],
        |c| c == 0,
    )?;
    Ok(nul_list(&out, &repo.prefix))
}

/// What Git's own log calls a commit written on this computer. One that came with a clone, a pull, a
/// merge or a rebase has another name there.
const WRITTEN_HERE: [&str; 3] = ["commit: ", "commit (initial): ", "commit (amend): "];

/// The commits of a repository that were written on this computer, as far back as Git's log goes.
#[derive(Debug, Default)]
pub struct OwnCommits(BTreeSet<String>);

impl OwnCommits {
    /// The commits written on this computer in `repo`, on any of its branches.
    ///
    /// # Errors
    /// Git cannot read its log.
    pub fn of(repo: &Repo) -> Result<Self, String> {
        if git::head(&repo.top).is_none() {
            return Ok(Self::default());
        }
        let args = ["log", "-g", "--all", "--format=%H %gs"];
        let (_, out) = git::exchange(&repo.top, &args, &[], |c| c == 0)?;
        let own = String::from_utf8_lossy(&out)
            .lines()
            .filter_map(|line| line.split_once(' '))
            .filter(|(_, what)| WRITTEN_HERE.iter().any(|w| what.starts_with(w)))
            .map(|(commit, _)| commit.to_owned())
            .collect();
        Ok(Self(own))
    }

    /// Whether everything in the tracked file `rel` of the state folder since the text `accepted`
    /// knows was written on this computer: its last commit from elsewhere left that text, or
    /// there is none.
    ///
    /// # Errors
    /// Git cannot read the file's history.
    pub fn wrote(
        &self,
        repo: &Repo,
        rel: &str,
        accepted: impl Fn(&[u8]) -> bool,
    ) -> Result<bool, String> {
        if git::head(&repo.top).is_none() {
            return Ok(true);
        }
        let file = repo.from_top(rel);
        let literal = format!(":(literal){file}");
        let args = ["log", "--format=%H", "--", &literal];
        let (_, out) = git::exchange(&repo.top, &args, &[], |c| c == 0)?;
        let history = String::from_utf8_lossy(&out);
        let Some(from_elsewhere) = history.lines().find(|c| !self.0.contains(*c)) else {
            return Ok(true);
        };
        let left = format!("{from_elsewhere}:{file}");
        let args = ["cat-file", "--filters", &left];
        // A commit that took the file away left nothing to accept.
        let (code, text) = git::exchange(&repo.top, &args, &[], |c| matches!(c, 0 | 128))?;
        Ok(code != 0 || accepted(&text))
    }
}

/// The tracked files under the state folder that the ignore rules now keep out: what the index
/// holds against the rules.
///
/// # Errors
/// Git cannot list them.
pub fn tracked_ignored(repo: &Repo) -> Result<BTreeSet<String>, String> {
    if !repo.online {
        return Ok(BTreeSet::new());
    }
    let (_, out) = git::exchange(
        &repo.top,
        &[
            "ls-files",
            "-z",
            "--full-name",
            "-ci",
            "--exclude-standard",
            "--",
            repo.pathspec(),
        ],
        &[],
        |c| c == 0,
    )?;
    Ok(nul_list(&out, &repo.prefix))
}

/// Which of `paths` (named from the repository's top) Git's ignore rules keep out, asked with
/// `check-ignore` in `dir`, tracked or not.
fn check(dir: &Path, paths: &[String], config: &[String]) -> Result<BTreeSet<String>, String> {
    let found = git::ignored(dir, config, paths)?;
    Ok(found.into_iter().map(|one| one.path).collect())
}

/// Which of `paths` (named from the repository's top) Git ignores now.
///
/// # Errors
/// Git cannot answer.
pub fn ignored_now(repo: &Repo, paths: &[String]) -> Result<BTreeSet<String>, String> {
    if repo.online {
        return check(&repo.top, paths, &[]);
    }
    let text = ignore_text(&repo.state)?;
    ignored_with(repo, &text, paths, &[])
}

/// Which of `paths` (named from the repository's top) Git would ignore if the state folder's
/// ignore file read `text`, every other ignore rule of the repository as it is now; `dirs` are
/// those of them that are folders though not on disk yet.
///
/// # Errors
/// The scratch repository cannot be made, or Git cannot answer.
pub fn ignored_with(
    repo: &Repo,
    text: &str,
    paths: &[String],
    dirs: &[String],
) -> Result<BTreeSet<String>, String> {
    let mirror = Mirror::new(repo, text, (paths, dirs), &str::to_owned)?;
    mirror.ignored(repo, paths)
}

/// Which of `paths` (named from the repository's top) Git would ignore if the state folder's ignore
/// file read `text` and each file and folder in it were where `place` puts it.
///
/// # Errors
/// The scratch repository cannot be made, or Git cannot answer.
pub fn ignored_moved(
    repo: &Repo,
    text: &str,
    paths: &[String],
    place: &dyn Fn(&str) -> String,
) -> Result<BTreeSet<String>, String> {
    Mirror::new(repo, text, (paths, &[]), place)?.ignored(repo, paths)
}

/// The excludes file the repository's own configuration names, if any.
fn excludes_file(repo: &Repo) -> Result<Option<String>, String> {
    let (code, out) = git::exchange(
        &repo.top,
        &["config", "--path", "--get", "core.excludesFile"],
        &[],
        |c| c == 0 || c == 1,
    )?;
    let named = String::from_utf8_lossy(&out).trim().to_owned();
    Ok((code == 0 && !named.is_empty()).then_some(named))
}

/// The repository's own `info/exclude`, if it has one.
fn info_exclude(repo: &Repo) -> Result<Option<PathBuf>, String> {
    if !repo.online {
        return Ok(None);
    }
    let (_, out) = git::exchange(
        &repo.top,
        &["rev-parse", "--git-path", "info/exclude"],
        &[],
        |c| c == 0,
    )?;
    let path = repo.top.join(String::from_utf8_lossy(&out).trim());
    Ok(path.holds_file().then_some(path))
}

/// A scratch repository with the project's ignore files and the folders of the paths asked
/// about, so Git answers for another text of the state folder's ignore file.
struct Mirror {
    root: PathBuf,
}

impl Mirror {
    /// Which of `paths` Git ignores here, under the excludes file the project's repository names.
    fn ignored(&self, repo: &Repo, paths: &[String]) -> Result<BTreeSet<String>, String> {
        let mut config = Vec::new();
        if repo.online {
            if let Some(file) = excludes_file(repo)? {
                config.push(format!("core.excludesFile={file}"));
            }
        }
        check(&self.root, paths, &config)
    }

    /// The scratch repository for `paths`, `dirs` of them folders though not on disk yet, with the
    /// state folder's own files and folders where `place` puts them.
    fn new(
        repo: &Repo,
        text: &str,
        (paths, dirs): (&[String], &[String]),
        place: &dyn Fn(&str) -> String,
    ) -> Result<Self, String> {
        let root = crate::system::env::temp_dir().join(format!(
            "nightshift-sharing-{}-{}",
            crate::system::env::process_id(),
            crate::record::ids::random_hex(12)
        ));
        let made = |e: std::io::Error, at: &Path| format!("{} cannot be made: {e}", at.display());
        fs::create_dir_all(&root).map_err(|e| made(e, &root))?;
        let mirror = Self { root };
        git::exchange(&mirror.root, &["init", "-q"], &[], |c| c == 0)?;
        if let Some(exclude) = info_exclude(repo)? {
            let to = mirror.root.join(".git/info/exclude");
            fs::create_dir_all(to.parent().unwrap_or(&mirror.root)).map_err(|e| made(e, &to))?;
            fs::copy(&exclude, &to).map_err(|e| made(e, &to))?;
        }
        if repo.opened {
            setup::show_to_git(&mirror.root, &repo.hiding_rule())
                .map_err(|e| made(e, &mirror.root))?;
        }
        // The ignore files of every folder from the top down to the state folder, and inside it.
        let mut folder = PathBuf::new();
        let state_rel = PathBuf::from(repo.state_rel());
        let mut chain: Vec<PathBuf> = vec![PathBuf::new()];
        for part in state_rel.components() {
            folder.push(part);
            chain.push(folder.clone());
        }
        chain.pop();
        for rel in chain {
            mirror.copy_ignore(
                &repo.top.join(&rel).join(IGNORE_FILE),
                &rel.join(IGNORE_FILE),
            )?;
        }
        let inside = tree(&repo.state)?;
        for file in inside
            .files
            .iter()
            .filter(|f| f.ends_with(&format!("/{IGNORE_FILE}")))
        {
            mirror.copy_ignore(&repo.state.join(file), &state_rel.join(place(file)))?;
        }
        for dir in &inside.dirs {
            let at = mirror.root.join(&state_rel).join(place(dir));
            fs::create_dir_all(&at).map_err(|e| made(e, &at))?;
        }
        // A folder Git is asked about must exist for a folder-only rule to match it.
        for p in paths {
            let on_disk = repo.top.join(p);
            let at = mirror.root.join(p);
            let folder = if is_plain_folder(&on_disk) || dirs.contains(p) {
                at
            } else {
                at.parent()
                    .map_or_else(|| mirror.root.clone(), Path::to_path_buf)
            };
            fs::create_dir_all(&folder).map_err(|e| made(e, &folder))?;
        }
        let own = mirror.root.join(&state_rel).join(IGNORE_FILE);
        fs::create_dir_all(own.parent().unwrap_or(&mirror.root)).map_err(|e| made(e, &own))?;
        fs::write(&own, text).map_err(|e| made(e, &own))?;
        Ok(mirror)
    }

    fn copy_ignore(&self, from: &Path, rel: &Path) -> Result<(), String> {
        if !from.holds_file() {
            return Ok(());
        }
        let to = self.root.join(rel);
        fs::create_dir_all(to.parent().unwrap_or(&self.root))
            .and_then(|()| fs::copy(from, &to).map(|_| ()))
            .map_err(|e| {
                format!(
                    "{} cannot be copied to {}: {e}",
                    from.display(),
                    to.display()
                )
            })
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.root) {
            eprintln!(
                "sharing: the scratch repository {} was not removed: {e}",
                self.root.display()
            );
        }
    }
}

/// The state folder's own ignore file as it reads now; empty when there is none.
///
/// # Errors
/// It is a link, or it cannot be read.
pub fn ignore_text(state: &Path) -> Result<String, String> {
    let file = state.join(IGNORE_FILE);
    match fs::symlink_metadata(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{} cannot be read: {e}", file.display())),
        Ok(m) if m.file_type().is_symlink() => Err(format!(
            "{} is a link; Nightshift reads and writes no ignore file through a link",
            file.display()
        )),
        Ok(_) => {
            fs::read_to_string(&file).map_err(|e| format!("{} cannot be read: {e}", file.display()))
        }
    }
}

/// Replace the state folder's ignore file with `text`; with nothing to say it is removed only
/// when Nightshift's block was all it held.
///
/// # Errors
/// It is a link, or it cannot be written.
pub fn write_ignore(state: &Path, text: &str) -> Result<(), String> {
    let file = state.join(IGNORE_FILE);
    if text.is_empty() {
        return match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{} was not removed: {e}", file.display()))
            }
            _ => Ok(()),
        };
    }
    crate::system::write::replace(&file, text)
        .map_err(|e| format!("{} was not written: {e}", file.display()))
}

/// Tell Git how to merge the shared records of the state folder: its merge file gets the shipped
/// rules for the files it says nothing about. A rule somebody wrote for one of them stays.
///
/// # Errors
/// The file cannot be read, or it is a link or cannot be written.
pub fn write_merges(state: &Path) -> Result<(), String> {
    let file = state.join(MERGE_FILE);
    let text = match fs::read_to_string(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        read => read.map_err(|e| format!("{} was not read: {e}", file.display()))?,
    };
    let Some(whole) = with_merges(&text) else {
        return Ok(());
    };
    crate::system::write::replace(&file, &whole)
        .map_err(|e| format!("{} was not written: {e}", file.display()))
}

/// The merge file `text` with every shipped rule for a file it names nowhere; `None` when it needs
/// none.
fn with_merges(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return Some(MERGES.to_owned());
    }
    let named = |line: &str| {
        let line = line.trim_start().trim_start_matches(['#', ' ']);
        let file = line.split_whitespace().next().unwrap_or_default();
        file.trim_start_matches('/').to_owned()
    };
    let known: BTreeSet<String> = text.lines().map(named).collect();
    let missing: Vec<&str> = MERGES
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !known.contains(&named(line)))
        .collect();
    let gap = if text.ends_with('\n') { "" } else { "\n" };
    (!missing.is_empty()).then(|| format!("{text}{gap}{}\n", missing.join("\n")))
}

/// The path `key` has in the layout `version`, without a trailing `/`, and whether it is a folder.
#[must_use]
pub fn pattern(site: &Site, version: u32, key: &str) -> Option<(String, bool)> {
    let path = site.table().path_at(version, key)?;
    let dir = site
        .table()
        .rows()
        .iter()
        .filter(|r| r.key == key && r.since <= version && r.kind.resolves())
        .max_by_key(|r| r.since)
        .is_some_and(|r| matches!(r.kind, RowKind::Dir | RowKind::Group));
    Some((path.trim_end_matches('/').to_owned(), dir))
}

/// What the person's own lines share of the event history while Git leaves one of the project's own
/// `folders` of it out; empty when they share none of it, or all.
fn shared_by_hand(site: &Site, folders: &[String]) -> Result<Vec<Target>, String> {
    let repo = Repo::of(site.workspace());
    if repo.backup || !repo.holds_state() {
        return Ok(Vec::new());
    }
    let targets: Vec<Target> = Category::Events
        .keys()
        .iter()
        .copied()
        .filter(|key| !PROJECT_HISTORY.contains(key))
        .filter_map(|key| pattern(site, LAYOUT_VERSION, key))
        .map(|(path, dir)| Target {
            path,
            dir,
            literal: false,
            choice: Choice::Shared,
        })
        .collect();
    let stream = stream_name(PROBE);
    let of_shifts: Vec<String> = targets
        .iter()
        .map(|t| {
            let at = t.path.replace('*', PROBE);
            repo.from_top(&if t.dir { format!("{at}/{stream}") } else { at })
        })
        .collect();
    let of_project: Vec<String> = folders
        .iter()
        .map(|folder| repo.from_top(&format!("{folder}/{stream}")))
        .collect();
    let ignored = ignored_now(&repo, &[of_shifts.clone(), of_project.clone()].concat())?;
    let by_hand = of_shifts.iter().all(|p| !ignored.contains(p))
        && of_project.iter().any(|p| ignored.contains(p));
    Ok(if by_hand { targets } else { Vec::new() })
}

/// Has a shared event history take in the signed actions of the project and the public keys they are
/// checked with, when the records hold either: the lines go into Nightshift's block of the ignore file,
/// and every line of the person's stays. Answers whether the file changed.
///
/// # Errors
/// Git cannot answer, or a file cannot be read or written.
fn take_in_project_history(site: &Site) -> Result<bool, String> {
    let records = site.state().root();
    let folders: Vec<String> = PROJECT_HISTORY
        .iter()
        .filter_map(|key| pattern(site, LAYOUT_VERSION, key))
        .map(|(path, _)| path)
        .filter(|path| records.join(path).holds_folder())
        .collect();
    if folders.is_empty() || state_dir::kind_of(records) != StateKind::Current {
        return Ok(false);
    }
    let text = ignore_text(records)?;
    if text.is_empty() {
        return Ok(false);
    }
    let chosen = recorded(&split(&text).1)
        .categories
        .contains_key(&Category::Events);
    let by_hand = if chosen {
        Vec::new()
    } else {
        shared_by_hand(site, &folders)?
    };
    let Some(whole) = with_project_history(&text, &folders, &by_hand) else {
        return Ok(false);
    };
    write_merges(records)?;
    write_ignore(records, &whole)?;
    Ok(true)
}

/// Keep what a shared event history covers whole, as [`take_in_project_history`] does, and say on
/// stderr when it could not be: it must not stop the work it goes with. Answers whether what Git
/// shares changed.
pub(crate) fn share_whole_history(site: &Site) -> bool {
    take_in_project_history(site).unwrap_or_else(|why| {
        eprintln!("nightshift: the event history is shared without the signed actions of the project and its keys: {why}");
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_merge_rule_somebody_wrote_for_a_file_stays_the_only_one_for_it() {
        let own = "decisions.md -merge\nplans/*/plan-record.md merge=union";
        let whole = with_merges(own).expect("rules are missing");
        assert!(whole.starts_with(&format!("{own}\n")), "{whole}");
        assert_eq!(whole.matches("decisions.md").count(), 1, "{whole}");
        assert_eq!(whole.matches("plans/*/plan-record.md").count(), 1);
        assert!(whole.contains("/staging/drafting-table.md merge=union\n"));
        assert_eq!(with_merges(&whole), None, "a second time adds nothing");
    }

    #[test]
    fn a_folder_that_goes_while_the_records_are_read_stops_nothing() {
        let gone = std::env::temp_dir().join(format!("ns-sharing-gone-{}", std::process::id()));
        let mut out = Tree::default();
        assert_eq!(walk_tree(&gone, "runtime/lock", &mut out), Ok(()));
        assert_eq!(out.files, Vec::<String>::new());
    }

    #[test]
    fn a_worktree_inside_the_state_folder_is_listed_but_not_walked() {
        let state = std::env::temp_dir().join(format!("ns-sharing-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&state);
        fs::create_dir_all(state.join("shifts/r1")).expect("the run folder is made");
        fs::write(state.join("shifts/r1/punch-list.md"), "# r1\n")
            .expect("the punch list is written");
        fs::create_dir_all(state.join("worktrees/w1/src")).expect("the worktree is made");
        fs::write(state.join("worktrees/w1/.git"), "gitdir: elsewhere\n")
            .expect("the worktree's link is written");
        fs::write(state.join("worktrees/w1/src/app.ts"), "export {};\n")
            .expect("a worktree file is written");

        let found = tree(&state).expect("the tree is read");
        fs::remove_dir_all(&state).expect("the scratch folder is removed");

        assert_eq!(found.files, ["shifts/r1/punch-list.md"]);
        assert_eq!(
            found.dirs,
            ["shifts", "shifts/r1", "worktrees", "worktrees/w1"]
        );
    }
}
