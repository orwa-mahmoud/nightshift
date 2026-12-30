//! Git, run as a process: the only questions the core asks of a repository.

use crate::system::fs::OnDisk as _;
use crate::system::process::{Command, Run as _, Stdio};
use std::path::{Path, PathBuf};

/// The entry that makes a folder a repository of its own: a folder, or a worktree's link file.
pub const GIT_FOLDER: &str = ".git";

/// Whether `dir` holds a repository of its own, such as a shift's worktree, whose files are that
/// repository's rather than the folder above it.
#[must_use]
pub fn holds_repository(dir: &Path) -> bool {
    dir.join(GIT_FOLDER).is_named()
}

/// The top folder of the Git repository that holds `dir`, when it is inside one.
#[must_use]
pub fn toplevel(dir: &Path) -> Option<PathBuf> {
    located(dir, Place::Top).map(PathBuf::from)
}

/// The Git folder of the repository that holds `dir`, shared by all its linked worktrees.
#[must_use]
pub fn common_dir(dir: &Path) -> Option<PathBuf> {
    located(dir, Place::Shared).map(|said| dir.join(said))
}

/// Whether the repository that holds `dir` has a remote: another place its commits come from and
/// go to.
#[must_use]
pub fn has_remote(dir: &Path) -> bool {
    !remotes(dir).is_empty()
}

/// A question about a repository that one command asks again and again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Place {
    Top,
    Shared,
}

impl Place {
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Top => &["rev-parse", "--show-toplevel"],
            Self::Shared => &["rev-parse", "--git-common-dir"],
        }
    }
}

/// The Git folder of the checkout whose entry is `entry`: the one a link file, which says `link`,
/// leads to, else the entry itself.
fn own_folder(entry: &Path, link: Option<&str>) -> PathBuf {
    link.and_then(|said| said.trim_end().strip_prefix("gitdir: "))
        .map_or_else(
            || entry.to_path_buf(),
            |to| entry.parent().unwrap_or(entry).join(to),
        )
}

/// What the Git folder `own` of a linked worktree says leads to the one all checkouts of the
/// repository share; `None` for any other.
fn shared_from(own: &Path) -> Option<String> {
    crate::system::fs::read_to_string(own.join("commondir")).ok()
}

/// The folder in the main checkout that stands where the resolved folder `dir` does in its linked
/// worktree, read from the files Git keeps; `None` when `dir` is in no linked worktree, or its
/// repository has no main checkout.
#[must_use]
pub fn in_main_checkout(dir: &Path) -> Option<PathBuf> {
    let top = dir.ancestors().find(|above| holds_repository(above))?;
    let entry = top.join(GIT_FOLDER);
    let link = crate::system::fs::read_to_string(&entry).ok()?;
    let own = own_folder(&entry, Some(&link));
    let common = crate::system::fs::resolved(own.join(shared_from(&own)?.trim_end())).ok()?;
    let main = common.parent().filter(|_| common.ends_with(GIT_FOLDER))?;
    let inside = dir.strip_prefix(top).ok()?;
    Some(main.join(inside).components().collect())
}

/// Whether Git tracks the file `path`. Git is started only when its index may name the file.
#[must_use]
pub fn tracks(path: &Path) -> bool {
    let name = path.file_name().and_then(std::ffi::OsStr::to_str);
    let (Some(dir), Some(name)) = (path.parent(), name) else {
        return false;
    };
    let Ok(dir) = crate::system::fs::resolved(dir) else {
        return false;
    };
    let Some(top) = dir.ancestors().find(|above| holds_repository(above)) else {
        return false;
    };
    let entry = top.join(GIT_FOLDER);
    let link = crate::system::fs::read_to_string(&entry).ok();
    if index_lacks(&own_folder(&entry, link.as_deref()), name) {
        return false;
    }
    let listed = ["--literal-pathspecs", "ls-files", "--error-unmatch", "--"];
    succeeds(&dir, &[listed.as_slice(), &[name]].concat())
}

/// Whether the index in the Git folder `own` surely names no file called `name`. An index of the
/// second or third version holds every path whole. One that shortens its paths, or that leaves some
/// to another file, does not tell.
fn index_lacks(own: &Path, name: &str) -> bool {
    /// What an index of a version that holds its paths whole opens with.
    const WHOLE: [&[u8]; 2] = [b"DIRC\0\0\0\x02", b"DIRC\0\0\0\x03"];
    let index = match crate::system::fs::read(own.join("index")) {
        Ok(index) => index,
        // A repository nothing was ever added to has none.
        Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
    };
    let split = crate::system::fs::read_dir(own).map_or(true, |all| {
        all.filter_map(Result::ok)
            .any(|e| e.file_name().to_string_lossy().starts_with("sharedindex."))
    });
    let name = name.as_bytes();
    !split
        && WHOLE.iter().any(|opens| index.starts_with(opens))
        && !index.windows(name.len()).any(|at| at == name)
}

/// The variables that name a repository whatever folder Git is asked in.
const NAMED_ELSEWHERE: [&str; 3] = ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR"];

/// What makes a folder part of a repository, as it stands on the disk: while it is the same, so is
/// Git's answer about that repository.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Marks {
    /// The folder asked about, resolved.
    dir: PathBuf,
    /// The nearest entry above it that names a repository, and what it says when it is a link file.
    entry: PathBuf,
    link: Option<String>,
    /// The repository's own state: whether it has a head, and when its settings last changed.
    head: bool,
    shared: Option<String>,
    settings: Option<(u64, Option<std::time::SystemTime>)>,
}

impl Marks {
    /// The marks of the repository that holds `dir`; `None` when nothing above it names one.
    fn of(dir: &Path) -> Option<Self> {
        let dir = crate::system::fs::resolved(dir).ok()?;
        let entry = dir
            .ancestors()
            .find(|above| holds_repository(above))?
            .join(GIT_FOLDER);
        let link = crate::system::fs::read_to_string(&entry).ok();
        let own = own_folder(&entry, link.as_deref());
        let shared = shared_from(&own);
        let common = shared
            .as_deref()
            .map_or_else(|| own.clone(), |to| own.join(to.trim_end()));
        Some(Self {
            dir,
            head: own.join("HEAD").is_there(),
            settings: crate::system::fs::metadata(common.join("config"))
                .ok()
                .map(|m| (m.len(), m.modified().ok())),
            entry,
            link,
            shared,
        })
    }
}

/// Git's answer to `place` for the repository that holds `dir`. Starting a program is slow, on
/// Windows above all, and one command asks this about the same few folders again and again: an
/// answer serves until what it was read from changes. "In no repository" is asked anew, except where no
/// folder above names one.
fn located(dir: &Path, place: Place) -> Option<String> {
    type Answers = std::collections::HashMap<(PathBuf, Place), (Marks, String)>;
    static ANSWERS: std::sync::LazyLock<std::sync::Mutex<Answers>> =
        std::sync::LazyLock::new(std::sync::Mutex::default);
    let answers = || {
        ANSWERS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if NAMED_ELSEWHERE
        .iter()
        .any(|n| crate::system::env::var_os(n).is_some())
    {
        return ask_place(dir, place);
    }
    let Some(marks) = Marks::of(dir) else {
        // A bare repository has a Git folder and no top folder.
        return (place == Place::Shared)
            .then(|| ask_place(dir, place))
            .flatten();
    };
    let key = (dir.to_path_buf(), place);
    if let Some((then, said)) = answers().get(&key) {
        if *then == marks {
            return Some(said.clone());
        }
    }
    let said = ask_place(dir, place)?;
    answers().insert(key, (marks, said.clone()));
    Some(said)
}

/// `git -C <dir> <args>` with nothing on its standard input. Every Git command the program runs is
/// made here.
#[must_use]
pub fn command(dir: &Path, args: &[&str]) -> Command {
    let mut git = Command::new("git");
    git.arg("-C").arg(dir).args(args).stdin(Stdio::null());
    git
}

fn ask_place(dir: &Path, place: Place) -> Option<String> {
    let out = command(dir, place.args())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let said = text.trim_end_matches(['\n', '\r']);
    (!said.is_empty()).then(|| said.to_owned())
}

/// Why Git does not work in the repository that holds `dir`, in Git's words: its files belong to
/// another user, or Git cannot be started. `None` when it works there, and for a folder in no
/// repository.
#[must_use]
pub fn refused(dir: &Path) -> Option<String> {
    Marks::of(dir).filter(|marks| marks.head)?;
    let asked = command(dir, &["rev-parse", "--git-dir"]).output();
    match asked {
        Ok(out) if out.status.success() => None,
        Ok(out) => {
            let said = String::from_utf8_lossy(&out.stderr);
            Some(said.split_whitespace().collect::<Vec<_>>().join(" "))
        }
        Err(e) => Some(format!("git could not be started: {e}")),
    }
}

/// The Git command that was begun in the checkout `dir` and is not finished, such as a merge with
/// conflicts or an `am` with patches still to come.
///
/// # Errors
/// Git cannot say where it keeps the checkout's state.
pub fn unfinished(dir: &Path) -> Result<Option<&'static str>, String> {
    let (_, said) = exchange(dir, &["rev-parse", "--absolute-git-dir"], b"", |c| c == 0)?;
    let own = PathBuf::from(String::from_utf8_lossy(&said).trim_end_matches(['\n', '\r']));
    let has = |name: &str| own.join(name).is_named();
    // Each may leave a head of its own while it runs, so the one that drives the others is first.
    let picking = || {
        crate::system::fs::read_to_string(own.join("sequencer/todo"))
            .is_ok_and(|todo| !todo.starts_with("revert"))
    };
    Ok(if has("rebase-apply/applying") {
        Some("am")
    } else if has("rebase-apply") || has("rebase-merge") {
        Some("rebase")
    } else if has("MERGE_HEAD") {
        Some("merge")
    } else if has("CHERRY_PICK_HEAD") || picking() {
        Some("cherry-pick")
    } else if has("REVERT_HEAD") || has("sequencer") {
        Some("revert")
    } else if has("BISECT_LOG") {
        Some("bisect")
    } else {
        None
    })
}

/// The branch checked out in `dir`; `None` when it is on none.
#[must_use]
pub fn branch(dir: &Path) -> Option<String> {
    asked(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .ok()
        .filter(|b| !b.is_empty())
}

/// The commit checked out in `dir`; `None` when it has none or cannot be read.
#[must_use]
pub fn head(dir: &Path) -> Option<String> {
    asked(dir, &["rev-parse", "--verify", "HEAD"]).ok()
}

/// Whether the commit, branch or tag `of` is part of the history of `into` in the repository `dir`.
///
/// # Errors
/// Git does not know one of the two, or cannot answer.
pub fn contains(dir: &Path, into: &str, of: &str) -> Result<bool, String> {
    exchange(dir, &["merge-base", "--is-ancestor", of, into], b"", |c| {
        matches!(c, 0 | 1)
    })
    .map(|(code, _)| code == 0)
}

/// The local branches of `dir`, then its remote-tracking branches, each by the short name Git
/// prints. `origin/HEAD` and the like are left out.
///
/// # Errors
/// Git cannot list the refs.
pub fn heads_and_remotes(dir: &Path) -> Result<Vec<String>, String> {
    let said = asked(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    Ok(said
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != "HEAD" && !name.ends_with("/HEAD"))
        .map(str::to_owned)
        .collect())
}

/// How many commits of `branch` sit on no other local branch, no remote-tracking branch and no
/// tag.
///
/// # Errors
/// Git cannot count, or does not print a number.
pub fn commits_only_on(dir: &Path, branch: &str) -> Result<usize, String> {
    let exclude = format!("--exclude={branch}");
    let said = asked(
        dir,
        &[
            "rev-list",
            "--count",
            branch,
            "--not",
            &exclude,
            "--branches",
            "--remotes",
            "--tags",
        ],
    )?;
    said.parse().map_err(|_| {
        format!("Git did not say how many commits of {branch} sit on no other branch or tag")
    })
}

/// Whether `git -C <dir> <args>` succeeds, its output discarded.
#[must_use]
pub fn succeeds(dir: &Path, args: &[&str]) -> bool {
    command(dir, args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// What `git -C <dir> <args>` printed; `None` when it failed or could not start.
#[must_use]
pub fn printed(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = command(dir, &PLAIN)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// What `git -C <dir> <args>` printed, as text without its last line break; `None` when it failed.
#[must_use]
pub fn said(dir: &Path, args: &[&str]) -> Option<String> {
    let out = printed(dir, args)?;
    let text = String::from_utf8_lossy(&out);
    Some(text.trim_end_matches(['\n', '\r']).to_owned())
}

/// Runs `git -C <dir> <args>` to tidy up, whatever comes of it: the caller looks at what is left.
pub fn attempt(dir: &Path, args: &[&str]) {
    let _tidied = succeeds(dir, args);
}

/// How long fetching every remote may take before it is stopped.
const FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);
/// How much of a fetch's answer is kept.
const FETCH_SAID: usize = 64 * 1024;
/// How much of a remote's tag list is kept.
const TAGS_SAID: usize = 16 * 1024 * 1024;

/// The remotes of the repository that holds `dir`.
#[must_use]
pub fn remotes(dir: &Path) -> Vec<String> {
    said(dir, &["remote"]).map_or_default(|said| {
        said.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

/// Bring every remote of `dir` up to date, with its branches and tags. Nobody is asked for a
/// password. Stops when a remote cannot be reached.
///
/// # Errors
/// Git cannot start, a remote cannot be reached, or the fetch runs past its time.
pub fn fetch_every_remote(dir: &Path) -> Result<Vec<String>, String> {
    let remotes = remotes(dir);
    if remotes.is_empty() {
        return Ok(remotes);
    }
    let mut cmd = command(dir, &["fetch", "--all", "--tags", "--prune", "--quiet"]);
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    let done = crate::system::process::run_bounded(cmd, FETCH_TIMEOUT, FETCH_SAID)
        .map_err(|e| format!("git fetch could not start in {}: {e}", dir.display()))?;
    if done.timed_out {
        return Err(format!(
            "git fetch ran past {}s in {}: the remote as it is now could not be read",
            FETCH_TIMEOUT.as_secs(),
            dir.display()
        ));
    }
    if done.code != Some(0) {
        return Err(format!(
            "a remote could not be reached from {}: {}",
            dir.display(),
            String::from_utf8_lossy(&done.stderr).trim()
        ));
    }
    Ok(remotes)
}

/// Write a bundle of every ref of the repository that holds `dir` to `dest`.
///
/// # Errors
/// Git cannot write the bundle; the message names Git's own words.
pub fn bundle_all(dir: &Path, dest: &Path) -> Result<(), String> {
    let dest = dest
        .to_str()
        .ok_or_else(|| format!("the copy's path {} is not text", dest.display()))?;
    exchange(dir, &["bundle", "create", dest, "--all"], b"", |code| {
        code == 0
    })?;
    Ok(())
}

/// The tags `remote` holds now, as `git ls-remote --tags` prints them. Nobody is asked for a
/// password. Stops when the remote cannot be reached.
///
/// # Errors
/// Git cannot start, the remote cannot be reached, the ask runs past its time, or the tag list
/// was cut short.
pub fn ls_remote_tags(dir: &Path, remote: &str) -> Result<String, String> {
    let mut cmd = command(dir, &["ls-remote", "--tags", remote]);
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    let done = crate::system::process::run_bounded(cmd, FETCH_TIMEOUT, TAGS_SAID).map_err(|e| {
        format!(
            "git ls-remote --tags {remote} could not start in {}: {e}",
            dir.display()
        )
    })?;
    if done.timed_out {
        return Err(format!(
            "the remote {remote} did not answer in {}s: its tags as they are now could not be read",
            FETCH_TIMEOUT.as_secs()
        ));
    }
    if done.cut {
        return Err(format!(
            "the remote {remote} has more tags than could be read: whether a commit that holds the files was pushed cannot be told"
        ));
    }
    if done.code != Some(0) {
        return Err(format!(
            "the remote {remote} could not be reached for its tags: {}",
            String::from_utf8_lossy(&done.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
}

/// The Git user name of the work target, else of the workspace; empty when Git has none.
#[must_use]
pub fn user_name(site: &crate::project::site::Site) -> String {
    let target = crate::checkout::work_target::work_target(site)
        .unwrap_or_else(|_| site.workspace().to_path_buf());
    user_name_in(&target)
}

/// The Git user name in the folder `dir`; empty when Git has none. Line breaks are dropped so it
/// fits on one record line.
#[must_use]
pub fn user_name_in(dir: &Path) -> String {
    said(dir, &["config", "user.name"])
        .map_or_default(|name| name.chars().filter(|c| !matches!(c, '\r' | '\n')).collect())
}

/// The email Git puts on a commit made in `dir` now; `None` when it has none to put.
#[must_use]
pub fn committer_email(dir: &Path) -> Option<String> {
    let (_, ident) = exchange(dir, &["var", "GIT_COMMITTER_IDENT"], b"", |code| code == 0).ok()?;
    let ident = String::from_utf8_lossy(&ident);
    let (_, rest) = ident.split_once('<')?;
    rest.split_once('>').map(|(email, _)| email.to_owned())
}

/// What Git is told first when its answer is read, whatever the person set for themselves: no
/// colours, no signature checks among the commits, their messages in UTF-8, and file names in their
/// own letters and from the top folder on.
pub const PLAIN: [&str; 12] = [
    "-c",
    "color.ui=false",
    "-c",
    "color.diff=false",
    "-c",
    "log.showSignature=false",
    "-c",
    "core.quotePath=false",
    "-c",
    "diff.relative=false",
    "-c",
    "i18n.logOutputEncoding=UTF-8",
];

/// The arguments of a `git diff` whose patch is read, after [`PLAIN`]: Git's own text with `a/` and
/// `b/` before the paths, whatever diff tool or prefixes the person set.
pub const PLAIN_DIFF: [&str; 4] = [
    "diff",
    "--no-ext-diff",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// How long one read-only Git command may take before it is stopped.
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// The output of the read-only `git -C <dir> <args>`, at most `limit` bytes, and whether it was
/// cut there.
///
/// # Errors
/// Git cannot start, runs past its time, or fails; the message names the command, the folder and
/// Git's own words.
pub fn read(dir: &Path, args: &[&str], limit: usize) -> Result<(String, bool), String> {
    let mut cmd = command(dir, &PLAIN);
    cmd.args(args);
    let shown = format!("git {}", args.join(" "));
    let done = crate::system::process::run_bounded(cmd, READ_TIMEOUT, limit)
        .map_err(|e| format!("{shown} could not start in {}: {e}", dir.display()))?;
    if done.timed_out {
        return Err(format!(
            "{shown} ran past {}s in {}",
            READ_TIMEOUT.as_secs(),
            dir.display()
        ));
    }
    if done.code != Some(0) && !done.cut {
        let code = done
            .code
            .map_or_else(|| "signal".to_owned(), |c| c.to_string());
        return Err(format!(
            "{shown} failed in {} (exit {code}): {}",
            dir.display(),
            String::from_utf8_lossy(&done.stderr).trim()
        ));
    }
    Ok((String::from_utf8_lossy(&done.stdout).into_owned(), done.cut))
}

/// A path Git ignores, and the rule that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ignored {
    pub path: String,
    /// The file the rule is in, as Git names it.
    pub file: String,
    pub rule: String,
}

/// Those of `paths`, named from `dir`, that Git ignores there, tracked or not, with each setting of
/// `config` in force. A path that is let in again by a rule such as `!shared.md` is none of them,
/// also with a Git older than 2.26, which names it with the ignored ones.
///
/// # Errors
/// Git cannot answer.
pub fn ignored(dir: &Path, config: &[String], paths: &[String]) -> Result<Vec<Ignored>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut args: Vec<&str> = Vec::new();
    for setting in config {
        args.extend(["-c", setting]);
    }
    args.extend(["check-ignore", "--no-index", "-v", "-z", "--stdin"]);
    let asked = paths.join("\0") + "\0";
    // It exits 1 when no rule speaks of any of them.
    let (_, out) = exchange(dir, &args, asked.as_bytes(), |code| code == 0 || code == 1)?;
    let said = String::from_utf8_lossy(&out);
    // Each answer is the file, the rule's line number, the rule and the path asked about.
    let fields: Vec<&str> = said.split_terminator('\0').collect();
    let (answers, _) = fields.as_chunks::<4>();
    Ok(answers
        .iter()
        .filter(|[_, _, rule, _]| !rule.starts_with('!'))
        .map(|[file, _, rule, path]| Ignored {
            path: (*path).to_owned(),
            file: (*file).to_owned(),
            rule: (*rule).to_owned(),
        })
        .collect())
}

/// What `git -C <dir> <args>` printed, as text.
///
/// # Errors
/// Git cannot start or refuses; the message names the command, the folder and what Git said.
pub fn text(dir: &Path, args: &[&str]) -> Result<String, String> {
    exchange(dir, args, b"", |code| code == 0)
        .map(|(_, out)| String::from_utf8_lossy(&out).into_owned())
}

/// As [`text`], without the spaces around it.
///
/// # Errors
/// As [`text`].
pub fn asked(dir: &Path, args: &[&str]) -> Result<String, String> {
    text(dir, args).map(|said| said.trim().to_owned())
}

/// What `git -C <dir> <args>` printed in full, with `input` on its standard input, and its exit
/// code; Git's own words when it could not answer.
///
/// # Errors
/// Git cannot start, or exits with a code `accept` refuses; the message names the command, the
/// folder and what Git said.
pub fn exchange(
    dir: &Path,
    args: &[&str],
    input: &[u8],
    accept: impl Fn(i32) -> bool,
) -> Result<(i32, Vec<u8>), String> {
    use std::io::Write as _;
    let shown = format!("git {}", args.join(" "));
    let mut child = command(dir, &PLAIN)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{shown} could not start in {}: {e}", dir.display()))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| format!("{shown} took no input in {}", dir.display()))?;
    let bytes = input.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&bytes));
    let out = child
        .wait_with_output()
        .map_err(|e| format!("{shown} did not finish in {}: {e}", dir.display()))?;
    writer
        .join()
        .map_err(|_| format!("{shown} input writer stopped in {}", dir.display()))?
        .map_err(|e| format!("{shown} did not take its input in {}: {e}", dir.display()))?;
    let code = out.status.code().unwrap_or(-1);
    if !accept(code) {
        return Err(format!(
            "{shown} failed in {} (exit {code}): {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok((code, out.stdout))
}

/// A commit's name as a person reads it: its first seven characters.
#[must_use]
pub fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

#[cfg(test)]
mod tests {
    use super::{common_dir, read, toplevel};
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) {
        let ran = Command::new("git").arg("-C").arg(dir).args(args).output();
        let ran = ran.expect("git runs");
        assert!(ran.status.success(), "git {args:?}: {ran:?}");
    }

    #[test]
    fn a_commit_is_named_in_its_own_letters_whatever_encoding_git_prints() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let dir = scratch.path();
        git(dir, &["init", "-q"]);
        git(dir, &["config", "i18n.logOutputEncoding", "ISO-8859-1"]);
        let who = ["-c", "user.name=T", "-c", "user.email=t@example.invalid"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "Add the Café menu"];
        git(dir, &[who.as_slice(), &commit].concat());
        let (title, _) = read(dir, &["log", "-1", "--format=%s"], 1000).expect("Git answers");
        assert_eq!(title.trim_end(), "Add the Café menu");
    }

    #[test]
    fn where_a_repository_is_follows_what_happens_to_it() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let base = crate::system::fs::resolved(scratch.path()).expect("it resolves");
        let same = |said: Option<std::path::PathBuf>, is: &Path| {
            said.and_then(|s| crate::system::fs::resolved(s).ok())
                == crate::system::fs::resolved(is).ok()
        };
        let (outer, inner) = (base.join("outer"), base.join("outer/inner"));
        fs::create_dir_all(&inner).expect("the folders");
        assert_eq!(toplevel(&inner), None);
        git(&outer, &["init", "-q"]);
        assert!(same(toplevel(&inner), &outer));
        assert!(same(common_dir(&inner), &outer.join(".git")));

        // A repository made closer by is the one from then on, and the outer one once it is gone.
        git(&inner, &["init", "-q"]);
        assert!(same(toplevel(&inner), &inner));
        assert!(same(common_dir(&inner), &inner.join(".git")));
        fs::remove_dir_all(inner.join(".git")).expect("it goes");
        assert!(same(toplevel(&inner), &outer));

        // A linked worktree shares the Git folder, and is none once the repository forgets it.
        let who = ["-c", "user.name=T", "-c", "user.email=t@example.invalid"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "one"];
        git(&outer, &[who.as_slice(), &commit].concat());
        let linked = base.join("linked");
        let at = linked.display().to_string();
        git(&outer, &["worktree", "add", "-q", "--detach", &at]);
        assert!(same(toplevel(&linked), &linked));
        assert!(same(common_dir(&linked), &outer.join(".git")));
        fs::remove_dir_all(outer.join(".git/worktrees")).expect("it is forgotten");
        assert_eq!(toplevel(&linked), None);
        assert_eq!(common_dir(&linked), None);
    }
}
