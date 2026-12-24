//! The guard's rules of a Git write, from the owner's rules file: protected directories, the
//! expected author identity and never-commit patterns. Each call of `git` in a command is followed
//! in order on a throwaway copy of its repository's index, so a commit is judged by what git would
//! write, what the same command stages before it included.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use nightshift_domain::git_calls::{commit_picks, git_calls, GitCall, Picks};
use regex::Regex;

use crate::git::{self, PLAIN, PLAIN_DIFF};
use crate::hardhat_command::{ere_match, Knobs};
use crate::site::Site;

static AUTHOR_SET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new("GIT_(AUTHOR|COMMITTER)_EMAIL=").expect("a fixed pattern compiles")
});

/// The options of an add that pick by hand, so what it stages is unknown before it runs.
const ADD_UNREAD: [&str; 7] = [
    "--patch",
    "-p",
    "--interactive",
    "-i",
    "--edit",
    "-e",
    "--pathspec-from-file",
];

/// Why the owner's rules refuse a Git write of this shell command, or `None`.
pub(crate) fn reason(site: &Site, k: &Knobs, scrubbed: &str, cwd: &str) -> Option<String> {
    if [&k.protected_dirs, &k.expected_email, &k.never_commit]
        .iter()
        .all(|rule| rule.is_empty())
    {
        return None;
    }
    let mut writes = Writes {
        site,
        k,
        scrubbed,
        cwd,
        indexes: Vec::new(),
    };
    git_calls(scrubbed)
        .iter()
        .find_map(|call| writes.call_reason(call))
}

/// The protected directory of `dirs` that holds `path`.
fn under_protected<'d>(path: &str, dirs: &'d str) -> Option<&'d str> {
    let path = path.trim_start_matches("./");
    dirs.split([' ', '|']).filter(|d| !d.is_empty()).find(|d| {
        let d = d.trim_start_matches("./").trim_end_matches('/');
        path == d
            || path.starts_with(&format!("{d}/"))
            || path.ends_with(&format!("/{d}"))
            || path.contains(&format!("/{d}/"))
    })
}

fn protected_refusal(dir: &str) -> String {
    format!("BLOCKED: never git add/commit/tag/remote inside '{dir}' (a protected directory). Do not retry a rephrased form.")
}

/// Following the Git writes of one command.
struct Writes<'a> {
    site: &'a Site,
    k: &'a Knobs,
    scrubbed: &'a str,
    cwd: &'a str,
    /// The index of each repository the command wrote to so far.
    indexes: Vec<Index>,
}

impl Writes<'_> {
    fn call_reason(&mut self, call: &GitCall) -> Option<String> {
        let protects = !self.k.protected_dirs.is_empty();
        match call.verb.as_str() {
            "commit" => self.commit_reason(call),
            "add" | "stage" => self.add_reason(call),
            "tag" | "remote" | "mv" if protects => self.named_reason(&call.args),
            "rm" | "reset" | "restore" => {
                if let Ok((at, folder)) = self.index_of(call, "") {
                    self.indexes[at].take_back(&folder, call);
                }
                None
            }
            _ => None,
        }
    }

    /// The refusal of a call that names a protected directory in its own words.
    fn named_reason(&self, args: &[String]) -> Option<String> {
        args.iter()
            .map(|arg| arg.rsplit_once('=').map_or(arg.as_str(), |(_, path)| path))
            .find_map(|path| under_protected(path, &self.k.protected_dirs))
            .map(protected_refusal)
    }

    fn add_reason(&mut self, call: &GitCall) -> Option<String> {
        const GUARD: &str = "protected-directory guard";
        let protects = !self.k.protected_dirs.is_empty();
        if !protects && self.k.never_commit.is_empty() {
            return None;
        }
        // What an add stages matters to the other rules only once a commit writes it.
        let refused = |why: String| protects.then_some(why);
        if call.moves_git_folder() {
            return refused(elsewhere("add", GUARD));
        }
        let (at, folder) = match self.index_of(call, GUARD) {
            Ok(found) => found,
            Err(why) => return refused(why),
        };
        let index = &mut self.indexes[at];
        let before = index.entries();
        let named = index.stage(&folder, &call.args);
        let staged = index.changed_since(&before);
        if !protects {
            return None;
        }
        if let Some(why) = named.unknown {
            return Some(format!("BLOCKED: this add stages {why}, so the {GUARD} cannot tell which files it takes. Name the files."));
        }
        staged
            .iter()
            .chain(&named.missing)
            .find_map(|p| under_protected(p, &self.k.protected_dirs))
            .map(protected_refusal)
    }

    fn commit_reason(&mut self, call: &GitCall) -> Option<String> {
        let guard = if self.k.protected_dirs.is_empty() {
            "configured commit guards"
        } else {
            "protected-directory guard"
        };
        if call.moves_git_folder() {
            return Some(elsewhere("commit", guard));
        }
        let email = &self.k.expected_email;
        if !email.is_empty() && (call.sets_author() || AUTHOR_SET.is_match(self.scrubbed)) {
            return Some("BLOCKED: this commit overrides the author identity on the command line, which the expected-identity guard cannot verify. Commit with the repository's configured identity.".into());
        }
        let (at, folder) = match self.index_of(call, guard) {
            Ok(found) => found,
            Err(why) => return Some(why),
        };
        self.written_reason(at, &folder, call).or_else(|| {
            let own = git::said(&folder, &["config", "user.email"]).unwrap_or_default();
            (!email.is_empty() && own != *email).then(|| format!("BLOCKED: committer identity ('{own}') is not the expected '{email}'. Fix git config user.email, then retry."))
        })
    }

    /// The refusal of what the commit `call` would write.
    fn written_reason(&mut self, at: usize, folder: &Path, call: &GitCall) -> Option<String> {
        let (protected, never) = (&self.k.protected_dirs, &self.k.never_commit);
        if protected.is_empty() && never.is_empty() {
            return None;
        }
        let index = &mut self.indexes[at];
        let (picks, paths) = match commit_picks(&call.args) {
            Ok(read) => read,
            Err(word) => return Some(format!("BLOCKED: this commit uses {word}, so the guard cannot read what it would write. Stage the files by name, then make a new commit.")),
        };
        let named = index.pick(folder, picks, &paths);
        let dir = index
            .committed()
            .iter()
            .chain(&named.missing)
            .find_map(|p| under_protected(p, protected));
        if let Some(dir) = dir.filter(|_| !protected.is_empty()) {
            return Some(protected_refusal(dir));
        }
        let open = named.unknown.or_else(|| index.unread.clone());
        if let Some(why) = open.filter(|why| !never.is_empty() || !why.is_not_there()) {
            return Some(format!("BLOCKED: this command stages {why}, so the guard cannot read what the commit would write. Stage the files first, then commit in the next command."));
        }
        (!never.is_empty() && ere_match(never, &index.diff(), true)).then(|| "BLOCKED: the diff this commit would write matches a never-commit pattern. Remove it, restage, retry. Do not weaken the pattern list.".into())
    }

    /// The followed index of the repository `call` works in, and the folder it runs in; or the
    /// refusal that says why it cannot be told.
    fn index_of(&mut self, call: &GitCall, guard: &str) -> Result<(usize, PathBuf), String> {
        let cannot = || {
            let (this, run) = if call.verb == "commit" {
                ("commit", "the commit")
            } else {
                ("add", "it")
            };
            format!("BLOCKED: cannot tell which Git repository this {this} targets, so the {guard} cannot run. Run {run} from inside the repository.")
        };
        let folder = self.folder_of(call).ok_or_else(cannot)?;
        let top = git_top(&folder).ok_or_else(cannot)?;
        if let Some(at) = self.indexes.iter().position(|i| i.top == top) {
            return Ok((at, folder));
        }
        self.indexes.push(Index::copy(top).map_err(|e| {
            format!("BLOCKED: the Git index could not be copied ({e}), so the {guard} cannot run.")
        })?);
        Ok((self.indexes.len() - 1, folder))
    }

    /// The folder `call` runs in: the one the command moved to, else the payload's, else the one
    /// repository the project's work lands in.
    fn folder_of(&self, call: &GitCall) -> Option<PathBuf> {
        let workspace = self.site.workspace();
        let base = if self.cwd.is_empty() {
            workspace
        } else {
            Path::new(self.cwd)
        };
        if !call.folders.is_empty() {
            return moved(base, &call.folders);
        }
        if git_top(base).is_some() {
            return Some(base.to_path_buf());
        }
        repo_root(workspace).or_else(|| {
            let target = crate::work_target::work_target(self.site).ok()?;
            git::toplevel(&target).map(|_| target)
        })
    }
}

/// The refusal of a `verb` that names its Git folder or work tree itself.
fn elsewhere(verb: &str, guard: &str) -> String {
    format!("BLOCKED: --git-dir/--work-tree point this {verb} somewhere the {guard} cannot verify. Run it from inside the repository instead.")
}

fn git_top(dir: &Path) -> Option<PathBuf> {
    git::said(dir, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// Where moving through `folders` from `base` ends. A folder that is not inside the one before it
/// is read from `base`: the move before it was a subshell's own.
fn moved(base: &Path, folders: &[String]) -> Option<PathBuf> {
    folders.iter().try_fold(base.to_path_buf(), |at, folder| {
        let folder = match folder.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                crate::paths::home()?.join(rest.trim_start_matches('/'))
            }
            _ => PathBuf::from(folder),
        };
        [at.join(&folder), base.join(&folder)]
            .into_iter()
            .find(|there| there.is_dir())
    })
}

/// The workspace's own repository, else the one repository among its folders.
fn repo_root(workspace: &Path) -> Option<PathBuf> {
    if let Some(top) = git_top(workspace) {
        return Some(top);
    }
    let mut found: Option<PathBuf> = None;
    for entry in fs::read_dir(workspace).ok()?.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !entry.path().is_dir() {
            continue;
        }
        let Some(top) = git_top(&entry.path()) else {
            continue;
        };
        match &found {
            Some(f) if *f != top => return None,
            _ => found = Some(top),
        }
    }
    found
}

/// Why what a call stages is unknown before it runs.
#[derive(Debug, Clone)]
enum Unknown {
    /// It picks by hand, with this option.
    ByHand(String),
    /// The shell works this word out.
    WorkedOut(String),
    /// Nothing is at this path yet.
    NotThere(String),
}

impl Unknown {
    /// Whether the path at least is known, so a rule about paths can be followed.
    fn is_not_there(&self) -> bool {
        matches!(self, Self::NotThere(_))
    }
}

impl fmt::Display for Unknown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ByHand(option) => write!(f, "with {option}"),
            Self::WorkedOut(word) => write!(f, "a name the shell works out ({word})"),
            Self::NotThere(path) => write!(f, "{path}, which is not there yet"),
        }
    }
}

/// What the words of a staging call left open.
#[derive(Default)]
struct Named {
    /// Why its files cannot be told.
    unknown: Option<Unknown>,
    /// The paths with nothing at them yet, from the top of the repository.
    missing: Vec<String>,
}

/// A throwaway copy of one repository's index, removed when dropped.
struct Index {
    dir: PathBuf,
    top: PathBuf,
    /// Why something staged so far could not be read.
    unread: Option<Unknown>,
}

impl Drop for Index {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.dir) {
            eprintln!("nightshift: {} was not removed: {e}", self.dir.display());
        }
    }
}

impl Index {
    fn copy(top: PathBuf) -> std::io::Result<Self> {
        let name = format!(
            "ns-git.{}.{}",
            std::process::id(),
            crate::ids::random_hex(8)
        );
        let dir = std::env::temp_dir().join(name);
        fs::create_dir_all(&dir)?;
        let copy = Self {
            dir,
            top,
            unread: None,
        };
        let git_dir = git::said(&copy.top, &["rev-parse", "--absolute-git-dir"])
            .ok_or_else(|| std::io::Error::other("git names no folder for it"))?;
        let index = Path::new(&git_dir).join("index");
        if index.is_file() {
            fs::copy(&index, copy.dir.join("index"))?;
        }
        Ok(copy)
    }

    /// What `git` printed in `folder` with this index, `None` when it failed.
    fn git(&self, folder: &Path, args: &[&str]) -> Option<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(PLAIN)
            .args(args)
            .env("GIT_INDEX_FILE", self.dir.join("index"))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn records(&self, args: &[&str]) -> Option<Vec<String>> {
        let said = self.git(&self.top, args)?;
        let records = said.split('\0').filter(|r| !r.is_empty());
        Some(records.map(str::to_owned).collect())
    }

    fn entries(&self) -> Vec<String> {
        self.records(&["ls-files", "--stage", "-z"])
            .unwrap_or_default()
    }

    /// The paths whose entry is another than in `before`.
    fn changed_since(&self, before: &[String]) -> Vec<String> {
        let after = self.entries();
        let path_of = |entry: &String| {
            entry
                .split_once('\t')
                .map_or_else(|| entry.clone(), |(_, path)| path.to_owned())
        };
        let new = after.iter().filter(|e| !before.contains(e));
        let gone = before.iter().filter(|e| !after.contains(e));
        new.chain(gone).map(path_of).collect()
    }

    /// Stages what an add with `args` in `folder` stages.
    fn stage(&mut self, folder: &Path, args: &[String]) -> Named {
        let by_hand = |a: &&String| {
            let name = a.split_once('=').map_or(a.as_str(), |(name, _)| name);
            ADD_UNREAD.contains(&name)
        };
        if let Some(option) = args.iter().take_while(|a| *a != "--").find(by_hand) {
            return self.left_open(Unknown::ByHand(option.clone()));
        }
        let paths_at = args.iter().position(|a| a == "--").unwrap_or(args.len());
        let (mut words, mut paths) = (vec!["add"], Vec::new());
        for (at, arg) in args.iter().enumerate() {
            if at < paths_at && arg.starts_with('-') {
                words.push(arg);
            } else if at != paths_at {
                paths.push(arg.clone());
            }
        }
        self.stage_paths(folder, words, &paths)
    }

    /// Stages `paths` with the `words` of an add, the ones with nothing at them left out.
    fn stage_paths<'w>(
        &mut self,
        folder: &Path,
        mut words: Vec<&'w str>,
        paths: &'w [String],
    ) -> Named {
        if let Some(word) = paths.iter().find(|p| p.contains(['$', '`'])) {
            return self.left_open(Unknown::WorkedOut(word.clone()));
        }
        let (there, missing): (Vec<&String>, Vec<&String>) =
            paths.iter().partition(|p| self.has(folder, p));
        if let Some(path) = missing.first() {
            self.unread = Some(Unknown::NotThere((*path).clone()));
        }
        if !there.is_empty() || paths.is_empty() {
            words.push("--");
            words.extend(there.iter().map(|p| p.as_str()));
            // An add that fails here fails in the command too, and stages nothing.
            self.git(folder, &words);
        }
        let inside = git::said(folder, &["rev-parse", "--show-prefix"]).unwrap_or_default();
        Named {
            unknown: None,
            missing: missing.iter().map(|p| format!("{inside}{p}")).collect(),
        }
    }

    /// Whether `path` of `folder` is a file or folder, or fits one Git knows.
    fn has(&self, folder: &Path, path: &str) -> bool {
        folder.join(path).symlink_metadata().is_ok()
            || self
                .git(folder, &["ls-files", "--error-unmatch", "--", path])
                .is_some()
    }

    fn left_open(&mut self, why: Unknown) -> Named {
        self.unread = Some(why.clone());
        Named {
            unknown: Some(why),
            missing: Vec::new(),
        }
    }

    /// Brings the index to what a commit that picks `paths` so writes.
    fn pick(&mut self, folder: &Path, picks: Picks, paths: &[String]) -> Named {
        match picks {
            Picks::Staged => return Named::default(),
            Picks::Tracked => {
                self.git(folder, &["add", "-u"]);
                return Named::default();
            }
            Picks::Only => self.clear(),
            Picks::Include => {}
        }
        if paths.is_empty() {
            return Named::default();
        }
        self.stage_paths(folder, vec!["add"], paths)
    }

    /// Back to what the last commit holds.
    fn clear(&mut self) {
        if self.git(&self.top, &["read-tree", "HEAD"]).is_none() {
            self.git(&self.top, &["read-tree", "--empty"]);
        }
    }

    /// Follows a call that takes files out of the index: `rm`, or a `reset` or `restore` of what
    /// is staged. Only the copy changes; another form is left out, and the index stays as it was.
    fn take_back(&mut self, folder: &Path, call: &GitCall) {
        let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
        match call.verb.as_str() {
            "rm" => {
                self.git(
                    folder,
                    &[&["rm", "--cached", "-f", "-q"], &args[..]].concat(),
                );
            }
            "restore" => {
                let staged = args.iter().any(|a| matches!(*a, "--staged" | "-S"));
                let files = args
                    .iter()
                    .any(|a| matches!(*a, "--worktree" | "-W" | "-SW"));
                if staged && !files {
                    self.git(folder, &[&["restore"], &args[..]].concat());
                }
            }
            _ => {
                let quiet = ["-q", "--quiet", "--mixed", "--"];
                let mut paths: Vec<&str> =
                    args.into_iter().filter(|a| !quiet.contains(a)).collect();
                if paths.first() == Some(&"HEAD") {
                    paths.remove(0);
                }
                if paths.is_empty() {
                    self.clear();
                } else if paths.iter().all(|p| !p.starts_with('-')) {
                    let back = |how: &[&str]| self.git(folder, &[how, &paths[..]].concat());
                    // Before the first commit, what is staged goes back to nothing.
                    if back(&["restore", "--staged", "--"]).is_none() {
                        back(&["rm", "--cached", "-r", "-f", "-q", "--"]);
                    }
                }
            }
        }
    }

    /// The paths a commit of this index writes.
    fn committed(&self) -> Vec<String> {
        let names = ["diff", "--cached", "--name-only", "-z", "--no-ext-diff"];
        self.records(&[&names[..], &["HEAD"]].concat())
            .or_else(|| self.records(&names))
            .unwrap_or_default()
    }

    /// The diff a commit of this index writes.
    fn diff(&self) -> String {
        let staged = [PLAIN_DIFF.as_slice(), &["--cached"]].concat();
        self.git(&self.top, &[&staged[..], &["HEAD"]].concat())
            .or_else(|| self.git(&self.top, &staged))
            .unwrap_or_default()
    }
}
