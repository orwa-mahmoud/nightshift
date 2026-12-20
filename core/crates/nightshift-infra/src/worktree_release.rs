//! Releasing a recorded worktree once its branch is in the owner's checkout. The branch is never
//! deleted; an unmerged branch, or a worktree holding changes that are not committed, stays.
//!
//! [`release`] serves a filed shift. [`remove`] takes one Builder's worktree away once its work is
//! in the shift's branch, and [`decide`] says whether it may go; both read everything again from
//! disk each time, and neither changes a branch, a commit or a record.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::worktree_keep::{is_build_output, Keep, Pending};

use crate::git::{common_dir, exchange, succeeds, toplevel};
use crate::own_work;
use crate::records::{field, set};
use crate::state_dir::is_plain_file;
use crate::work_target::Worktree;
use crate::workspace::{workspace_root, LINK_FILE};

/// What became of one recorded worktree: a line for the report, or one naming why it stays.
#[derive(Debug, PartialEq, Eq)]
pub enum Released {
    /// The worktree is gone and its record cleared.
    Removed(String),
    /// The worktree stays, and why.
    Kept(String),
    /// Nothing to do: no record, a link, or a folder that is not a checkout.
    Untouched,
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn clear(record: &Path) {
    if let Err(e) = fs::remove_file(record) {
        eprintln!(
            "ns: the worktree record {} was not removed: {e}",
            record.display()
        );
    }
}

/// Whether the worktree `path` of `checkout` belongs to `workspace`: it is kept inside it, its
/// repository is, or that repository's link names it. The records of a project that was copied
/// still hold the paths of the one it was copied from, whose worktrees are not the copy's.
fn belongs(workspace: &Path, path: &Path, checkout: &Path) -> bool {
    let own = resolved(workspace);
    let inside = |p: &Path| resolved(p).starts_with(&own);
    inside(path)
        || inside(checkout)
        || fs::symlink_metadata(checkout.join(LINK_FILE)).is_ok()
            && workspace_root(checkout).is_ok_and(|named| resolved(&named) == own)
}

/// Whether a branch, or `checkout`, holds every commit made in the worktree `record` names; else
/// the one that only the worktree's own log still names.
fn on_a_branch(record: &Path, checkout: &Path) -> Result<(), String> {
    let Some(w) = Worktree::read(record)? else {
        return Ok(());
    };
    let lost = own_work::sides(&w, crate::git::head(checkout).as_deref())?
        .into_iter()
        .find(|s| s.branch.is_none() && !s.taken_back);
    lost.map_or(Ok(()), |s| {
        Err(format!("commit {} is on no branch", s.short()))
    })
}

/// Release the worktree `record` names, when it belongs to `workspace`. `kind` (shift, agent or
/// reviewer) is how the line names it. A folder or branch already gone clears the record.
#[must_use]
pub fn release(workspace: &Path, record: &Path, kind: &str) -> Released {
    if !is_plain_file(record) {
        return Released::Untouched;
    }
    let Some(path) = field(record, "path") else {
        return Released::Untouched;
    };
    let wt = Path::new(&path);
    if is_link(wt) {
        return Released::Untouched;
    }
    let gone = format!("the {kind} worktree {path} was already removed");
    if !wt.is_dir() {
        clear(record);
        return Released::Removed(gone);
    }
    let branch = field(record, "branch").unwrap_or_default();
    let checkout = field(record, "checkout").unwrap_or_default();
    let co = Path::new(&checkout);
    if !branch.is_empty()
        && co.is_dir()
        && succeeds(co, &["rev-parse", "--is-inside-work-tree"])
        && !succeeds(
            co,
            &[
                "show-ref",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        )
    {
        clear(record);
        return Released::Removed(gone);
    }
    if toplevel(wt).is_none() {
        return Released::Untouched;
    }
    if !succeeds(co, &["merge-base", "--is-ancestor", &branch, "HEAD"]) {
        return Released::Kept(format!(
            "kept the {kind} worktree {path}: branch {branch} is not merged into {checkout}"
        ));
    }
    if !belongs(workspace, wt, co) {
        return Released::Kept(format!(
            "kept the {kind} worktree {path}: it belongs to a project outside {}",
            workspace.display()
        ));
    }
    if let Err(why) = on_a_branch(record, co) {
        return Released::Kept(format!("kept the {kind} worktree {path}: {why}"));
    }
    // Git deletes ignored files with the worktree without a word, a private one included.
    let removed = files(wt, co, &copied(record))
        .map_err(|why| why.to_string())
        .and_then(|held| {
            remove_folder(co, wt, &path, &held.copies).map_err(|why| match why {
                Refused::Keep(why) => why.to_string(),
                Refused::Failed(why) => why,
            })
        });
    match removed {
        Ok(()) => {
            clear(record);
            Released::Removed(format!(
                "removed the {kind} worktree {path}; branch {branch} is merged and kept"
            ))
        }
        Err(why) => Released::Kept(format!("kept the {kind} worktree {path}: {why}")),
    }
}

/// The field of a worktree's record that lists the files Nightshift copied in, as JSON.
const COPIED: &str = "copied";

/// Note in the worktree record `record` that Nightshift copied `files` in from the owner's
/// checkout.
///
/// # Errors
/// The record could not be written.
pub fn note_copied(record: &Path, files: &[String]) -> std::io::Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    set(record, COPIED, &serde_json::to_string(files)?)
}

fn copied(record: &Path) -> Vec<String> {
    field(record, COPIED)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Whether two plain files read the same.
fn reads_same(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| is_plain_file(p).then(|| fs::metadata(p).ok().map(|m| m.len()))?;
    size(a).is_some()
        && size(a) == size(b)
        && matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

/// Whether the worktree at `folder` has nothing Git calls changed but files Nightshift copied in
/// that still read as they do in the owner's checkout.
///
/// # Errors
/// Git cannot answer.
fn only_copies_changed(w: &Worktree) -> Result<bool, String> {
    let copies = copied(w.record());
    if copies.is_empty() {
        return Ok(false);
    }
    let (changed, _) = status(&w.path)?;
    Ok(changed.iter().all(|(new, path)| {
        *new && copies.contains(path) && reads_same(&w.path.join(path), &w.checkout.join(path))
    }))
}

/// Whether the worktree of `w` holds changes that are not committed. A file Nightshift copied in is
/// one only once it was changed there.
///
/// # Errors
/// Git cannot answer.
pub fn dirty(w: &Worktree) -> Result<bool, String> {
    Ok(crate::revision::dirty(&w.path)? && !only_copies_changed(w)?)
}

/// What the worktree of `w` holds that Git does not call a change: ignored files that are neither
/// build output nor copies as Nightshift made them, and files Git was told not to check.
///
/// # Errors
/// Git cannot answer.
pub fn private_files(w: &Worktree) -> Result<Vec<String>, String> {
    let (_, ignored) = status(&w.path)?;
    let (held, mut own) = sorted(&w.path, &copied(w.record()), ignored);
    own.extend(
        held.copies
            .into_iter()
            .filter(|file| !reads_same(&w.path.join(file), &w.checkout.join(file))),
    );
    own.extend(unchecked(&w.path)?);
    Ok(own)
}

/// Why a folder that was free to go is still there.
enum Refused {
    Keep(Keep),
    Failed(String),
}

/// Have Git remove the worktree `folder`, which it lists as `listed`, without force. The copies in
/// it go first, each looked at once more, so Git finds only its own files; they come back when the
/// worktree stays.
fn remove_folder(
    repository: &Path,
    folder: &Path,
    listed: &str,
    copies: &[String],
) -> Result<(), Refused> {
    let mut taken: Vec<&String> = Vec::new();
    let mut refused = None;
    for file in copies {
        let here = folder.join(file);
        if !reads_same(&here, &repository.join(file)) {
            refused = Some(Refused::Keep(Keep::CopyChanged(vec![file.clone()])));
            break;
        }
        if let Err(e) = fs::remove_file(&here) {
            refused = Some(Refused::Failed(format!(
                "{} was not removed: {e}",
                here.display()
            )));
            break;
        }
        taken.push(file);
    }
    let refused = match refused {
        Some(why) => why,
        None => match exchange(repository, &["worktree", "remove", listed], b"", |code| {
            code == 0
        }) {
            Ok(_) => return Ok(()),
            Err(why) => Refused::Failed(why),
        },
    };
    for file in taken {
        let here = folder.join(file);
        if here.parent().is_some_and(Path::is_dir) {
            if let Err(e) = fs::copy(repository.join(file), &here) {
                eprintln!("ns: {} was not put back: {e}", here.display());
            }
        }
    }
    Err(refused)
}

/// One Builder's worktree in one repository, and the merge that would let it go.
#[derive(Debug, Clone, Copy)]
pub struct BuilderWorktree<'a> {
    /// The workspace the command runs in; a worktree of any other is left alone.
    pub workspace: &'a Path,
    /// The record its start wrote: the worktree's `path`, its `branch` and the repository's
    /// `checkout`.
    pub record: &'a Path,
    /// The commit that was reviewed and merged.
    pub commit: &'a str,
    /// The shift's branch in this repository.
    pub shift_branch: &'a str,
}

/// What the shift's records say of the assignment at the moment they are asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Standing {
    /// Whether the record belongs to a Builder, a competition's included.
    pub builder: bool,
    /// Every agent or person working in the worktree or reading it, by name.
    pub in_use_by: Vec<String>,
    /// What still needs the worktree.
    pub pending: Vec<Pending>,
}

/// What may be done with a worktree now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// It may go, with these ignored entries a build makes again.
    Remove {
        build_output: Vec<String>,
    },
    /// Its folder and Git's entry for it are both gone.
    AlreadyRemoved,
    Keep(Keep),
}

/// What became of a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Removed,
    AlreadyRemoved,
    Kept(Keep),
    /// It was free to go and could not be removed, in the words of what refused.
    Failed(String),
}

/// The report of one worktree, for the records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    /// The recorded folder, branch and repository; empty when the record cannot be read.
    pub path: String,
    pub branch: String,
    pub repository: String,
    pub commit: String,
    /// The build output deleted, whatever came after.
    pub cleared: Vec<String>,
    pub outcome: Outcome,
}

/// The `path`, `branch` and `checkout` of a worktree record.
struct Recorded {
    path: String,
    branch: String,
    repository: String,
}

impl Recorded {
    fn read(record: &Path) -> Option<Self> {
        Some(Self {
            path: field(record, "path")?,
            branch: field(record, "branch")?,
            repository: field(record, "checkout")?,
        })
    }
}

/// One worktree as `git worktree list` gives it.
#[derive(Debug, Default)]
struct Listed {
    path: String,
    head: String,
    branch: Option<String>,
    /// The lock's reason, empty when it has none.
    locked: Option<String>,
}

/// The worktrees of the repository at `checkout`; Git names its own checkout first.
fn listed(checkout: &Path) -> Result<Vec<Listed>, String> {
    let text = git(checkout, &["worktree", "list", "--porcelain"])?;
    let mut all: Vec<Listed> = Vec::new();
    for line in text.lines() {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        if word == "worktree" {
            all.push(Listed {
                path: rest.to_owned(),
                ..Listed::default()
            });
            continue;
        }
        let Some(entry) = all.last_mut() else {
            continue;
        };
        match word {
            "HEAD" => rest.clone_into(&mut entry.head),
            "branch" => {
                entry.branch = Some(rest.strip_prefix("refs/heads/").unwrap_or(rest).to_owned());
            }
            "locked" => entry.locked = Some(rest.to_owned()),
            _ => {}
        }
    }
    Ok(all)
}

/// What a read-only Git command printed.
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut all = vec!["--no-optional-locks"];
    all.extend(args);
    exchange(dir, &all, b"", |code| code == 0)
        .map(|(_, out)| String::from_utf8_lossy(&out).into_owned())
}

/// The folder `path` really is, also when it is gone and only its parent can be asked.
fn resolved(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| {
        match (path.parent().map(fs::canonicalize), path.file_name()) {
            (Some(Ok(parent)), Some(name)) => parent.join(name),
            _ => path.to_path_buf(),
        }
    })
}

fn same(a: &Path, b: &Path) -> bool {
    resolved(a) == resolved(b)
}

/// Whether `folder` is the top of a checkout of the repository at `checkout`. A folder that lost
/// its link file would otherwise answer for the repository above it.
fn checkout_of(folder: &Path, checkout: &Path) -> bool {
    toplevel(folder).is_some_and(|top| same(&top, folder))
        && match (common_dir(folder), common_dir(checkout)) {
            (Some(a), Some(b)) => same(&a, &b),
            _ => false,
        }
}

/// Whether `commit` is in the shift's branch.
fn merged(checkout: &Path, commit: &str, shift_branch: &str) -> Result<bool, String> {
    let commit = format!("{commit}^{{commit}}");
    let into = format!("refs/heads/{shift_branch}");
    exchange(
        checkout,
        &["merge-base", "--is-ancestor", &commit, &into],
        b"",
        |code| matches!(code, 0 | 1),
    )
    .map(|(code, _)| code == 0)
}

/// Whether the ignored `entry` of `folder` is build output. A link to a build folder elsewhere is
/// too: only the link goes.
fn made_by_a_build(folder: &Path, entry: &str) -> bool {
    is_build_output(entry)
        || (is_link(&folder.join(entry)) && is_build_output(&format!("{entry}/")))
}

/// A changed file: whether it is new to Git, and its path.
type Changed = (bool, String);

/// What `git status` says of `folder`: the files that changed, and the ignored entries.
fn status(folder: &Path) -> Result<(Vec<Changed>, Vec<String>), String> {
    let said = git(
        folder,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignored=matching",
            "--ignore-submodules=none",
        ],
    )?;
    let (mut changed, mut ignored) = (Vec::new(), Vec::new());
    let mut entries = said.split_terminator('\0');
    while let Some(entry) = entries.next() {
        let Some((code, path)) = entry.split_at_checked(3) else {
            return Err(format!("git status said {entry:?}"));
        };
        if code == "!! " {
            ignored.push(path.to_owned());
            continue;
        }
        changed.push((code == "?? ", path.to_owned()));
        if code.contains(['R', 'C']) {
            // The name it had before follows as an entry of its own.
            entries.next();
        }
    }
    Ok((changed, ignored))
}

/// What a worktree that may go holds beside its commits.
struct Held {
    /// Ignored entries a build makes again.
    build: Vec<String>,
    /// Files Nightshift copied in that read as they do in the owner's checkout.
    copies: Vec<String>,
}

/// The files below the ignored folder `entry` of `folder`, when every one is in `copies`.
fn all_copies(folder: &Path, entry: &str, copies: &[String]) -> Option<Vec<String>> {
    if !copies.iter().any(|file| file.starts_with(entry)) {
        return None;
    }
    let mut found = Vec::new();
    for item in fs::read_dir(folder.join(entry)).ok()? {
        let item = item.ok()?;
        let path = format!("{entry}{}", item.file_name().to_string_lossy());
        if item.file_type().ok()?.is_dir() {
            found.extend(all_copies(folder, &format!("{path}/"), copies)?);
        } else if copies.contains(&path) {
            found.push(path);
        } else {
            return None;
        }
    }
    Some(found)
}

/// The `ignored` entries of `folder`: those that may go with it, and those nobody makes again.
/// Nightshift writes its link to the workspace anew, as a build does its output.
fn sorted(folder: &Path, copies: &[String], ignored: Vec<String>) -> (Held, Vec<String>) {
    let mut held = Held {
        build: Vec::new(),
        copies: Vec::new(),
    };
    let mut own = Vec::new();
    for entry in ignored {
        if entry == LINK_FILE || made_by_a_build(folder, &entry) {
            held.build.push(entry);
        } else if copies.contains(&entry) {
            held.copies.push(entry);
        } else if let Some(all) = entry
            .ends_with('/')
            .then(|| all_copies(folder, &entry, copies))
            .flatten()
        {
            held.copies.extend(all);
        } else {
            own.push(entry);
        }
    }
    (held, own)
}

/// What `folder`, a worktree of `repository`, holds beside its commits, or why that keeps it.
/// `copies` are the files Nightshift copied in.
fn files(folder: &Path, repository: &Path, copies: &[String]) -> Result<Held, Keep> {
    let (changed, ignored) = status(folder).map_err(Keep::Unreadable)?;
    let (mut held, own) = sorted(folder, copies, ignored);
    let mut edited = Vec::new();
    for (new, path) in changed {
        if new && copies.contains(&path) {
            held.copies.push(path);
        } else {
            edited.push(path);
        }
    }
    if !edited.is_empty() {
        return Err(Keep::Changed(edited));
    }
    let unchecked = unchecked(folder).map_err(Keep::Unreadable)?;
    if !unchecked.is_empty() {
        return Err(Keep::Unchecked(unchecked));
    }
    if !own.is_empty() {
        return Err(Keep::Ignored(own));
    }
    let differ: Vec<String> = held
        .copies
        .iter()
        .filter(|file| !reads_same(&folder.join(file), &repository.join(file)))
        .cloned()
        .collect();
    if !differ.is_empty() {
        return Err(Keep::CopyChanged(differ));
    }
    let submodules = submodules(folder).map_err(Keep::Unreadable)?;
    if !submodules.is_empty() {
        return Err(Keep::Submodules(submodules));
    }
    Ok(held)
}

/// The submodules `folder` names. Git refuses to remove such a worktree, set up or not.
fn submodules(folder: &Path) -> Result<Vec<String>, String> {
    const LINK: &str = "160000 ";
    Ok(git(folder, &["ls-files", "--stage", "-z"])?
        .split_terminator('\0')
        .filter(|entry| entry.starts_with(LINK))
        .filter_map(|entry| entry.split_once('\t'))
        .map(|(_, path)| path.to_owned())
        .collect())
}

/// The files in `folder` marked assume-unchanged or skip-worktree, whose changes `git status`
/// leaves out.
fn unchecked(folder: &Path) -> Result<Vec<String>, String> {
    Ok(git(folder, &["ls-files", "-v", "-z"])?
        .split_terminator('\0')
        .filter_map(|entry| entry.split_once(' '))
        .filter(|(tag, _)| *tag == "S" || tag.starts_with(|c: char| c.is_ascii_lowercase()))
        .map(|(_, path)| path)
        .filter(|path| fs::symlink_metadata(folder.join(path)).is_ok())
        .map(str::to_owned)
        .collect())
}

/// Everything but the files: whose worktree it is, whether it is free, and whether its work is in
/// the shift's branch. `None` when the worktree is already gone.
fn settled(w: &BuilderWorktree, r: &Recorded, now: &Standing) -> Result<Option<Listed>, Keep> {
    if !now.builder {
        return Err(Keep::NotABuilders);
    }
    let checkout = Path::new(&r.repository);
    let folder = Path::new(&r.path);
    if !belongs(w.workspace, folder, checkout) {
        return Err(Keep::Elsewhere);
    }
    if is_link(folder) {
        return Err(Keep::NotAWorktree);
    }
    let mut all = listed(checkout).map_err(Keep::Unreadable)?;
    let Some(at) = all.iter().position(|l| same(Path::new(&l.path), folder)) else {
        return match fs::symlink_metadata(folder) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Keep::Unreadable(format!("{}: {e}", folder.display()))),
            Ok(_) => Err(Keep::NotAWorktree),
        };
    };
    if at == 0 {
        return Err(Keep::OwnCheckout);
    }
    let found = all.swap_remove(at);
    if r.branch == w.shift_branch || found.branch.as_deref() == Some(w.shift_branch) {
        return Err(Keep::ShiftBranch(w.shift_branch.to_owned()));
    }
    if found.branch.as_ref() != Some(&r.branch) {
        return Err(Keep::OtherBranch {
            recorded: r.branch.clone(),
            found: found.branch,
        });
    }
    if let Some(why) = found.locked {
        return Err(Keep::Locked((!why.is_empty()).then_some(why)));
    }
    if !now.in_use_by.is_empty() {
        return Err(Keep::InUse(now.in_use_by.clone()));
    }
    if let Some(pending) = now.pending.first() {
        return Err(Keep::Waiting(pending.clone()));
    }
    // The branch may have moved on since the recorded commit was merged.
    for commit in [w.commit, &found.head] {
        if !merged(checkout, commit, w.shift_branch).map_err(Keep::Unreadable)? {
            return Err(Keep::NotMerged {
                commit: commit.to_owned(),
                into: w.shift_branch.to_owned(),
            });
        }
    }
    Ok(Some(found))
}

/// The worktree Git may take away and what it holds; `None` when it is already gone.
fn look(w: &BuilderWorktree, r: &Recorded, now: &Standing) -> Result<Option<(Listed, Held)>, Keep> {
    let Some(found) = settled(w, r, now)? else {
        return Ok(None);
    };
    let folder = Path::new(&r.path);
    let repository = Path::new(&r.repository);
    let held = match fs::symlink_metadata(folder) {
        // An interrupted removal took the folder and left Git's entry for it.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Held {
            build: Vec::new(),
            copies: Vec::new(),
        },
        _ if checkout_of(folder, repository) => files(folder, repository, &copied(w.record))?,
        _ => return Err(Keep::NotAWorktree),
    };
    Ok(Some((found, held)))
}

/// Whether the worktree may go now. Changes nothing.
#[must_use]
pub fn decide(w: &BuilderWorktree, standing: &Standing) -> Decision {
    let Some(r) = Recorded::read(w.record) else {
        return Decision::Keep(Keep::NotRecorded);
    };
    match look(w, &r, standing) {
        Ok(Some((_, held))) => Decision::Remove {
            build_output: held.build,
        },
        Ok(None) => Decision::AlreadyRemoved,
        Err(keep) => Decision::Keep(keep),
    }
}

/// Delete one build entry of `folder`. A link goes as a link, and a path that leads out of the
/// worktree is refused.
fn clear_entry(folder: &Path, entry: &str) -> std::io::Result<()> {
    let path = folder.join(entry.trim_end_matches('/'));
    let meta = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        meta => meta?,
    };
    let parent = path.parent().unwrap_or(folder);
    if !fs::canonicalize(parent)?.starts_with(fs::canonicalize(folder)?) {
        return Err(std::io::Error::other("it is outside the worktree"));
    }
    if meta.is_dir() {
        fs::remove_dir_all(&path)
    } else if meta.is_symlink() {
        // Windows removes a link to a folder as a folder.
        fs::remove_file(&path).or_else(|e| fs::remove_dir(&path).map_err(|_| e))
    } else {
        fs::remove_file(&path)
    }
}

/// What the records say now, and what that and the disk make of the worktree.
fn look_now(
    w: &BuilderWorktree,
    r: &Recorded,
    standing: Asked,
) -> Result<Option<(Listed, Held)>, Keep> {
    look(w, r, &standing().map_err(Keep::Unreadable)?)
}

fn take(w: &BuilderWorktree, r: &Recorded, standing: Asked, cleared: &mut Vec<String>) -> Outcome {
    let build = match look_now(w, r, standing) {
        Ok(Some((_, held))) => held.build,
        Ok(None) => return Outcome::AlreadyRemoved,
        Err(keep) => return Outcome::Kept(keep),
    };
    // Git deletes ignored files without a word. Clearing the build output first leaves it only
    // tracked files, and makes the time between the last look and the removal short.
    let folder = Path::new(&r.path);
    for entry in build {
        if let Err(e) = clear_entry(folder, &entry) {
            let path = folder.join(&entry);
            return Outcome::Failed(format!("{} was not removed: {e}", path.display()));
        }
        cleared.push(entry);
    }
    let (found, copies) = match look_now(w, r, standing) {
        Ok(Some((found, held))) if held.build.is_empty() => (found, held.copies),
        Ok(Some((_, held))) => {
            return Outcome::Failed(format!(
                "a build is still writing {}",
                held.build.join(", ")
            ))
        }
        Ok(None) => return Outcome::AlreadyRemoved,
        Err(keep) => return Outcome::Kept(keep),
    };
    match remove_folder(Path::new(&r.repository), folder, &found.path, &copies) {
        Ok(()) => Outcome::Removed,
        Err(Refused::Keep(keep)) => Outcome::Kept(keep),
        // Another cleanup may have finished first.
        Err(Refused::Failed(why)) => match look_now(w, r, standing) {
            Ok(None) => Outcome::AlreadyRemoved,
            _ => Outcome::Failed(why),
        },
    }
}

/// Reads the shift's records for how the assignment stands now.
pub type Asked<'a> = &'a dyn Fn() -> Result<Standing, String>;

/// Take the worktree away when nothing holds it. `standing` is asked again right before Git is, so
/// it reads the records each time. Asking for a worktree that is gone says so and does nothing.
#[must_use]
pub fn remove(w: &BuilderWorktree, standing: Asked) -> Removal {
    let recorded = Recorded::read(w.record);
    let mut cleared = Vec::new();
    let outcome = recorded
        .as_ref()
        .map_or(Outcome::Kept(Keep::NotRecorded), |r| {
            take(w, r, standing, &mut cleared)
        });
    let (path, branch, repository) = recorded.map_or_default(|r| (r.path, r.branch, r.repository));
    Removal {
        path,
        branch,
        repository,
        commit: w.commit.to_owned(),
        cleared,
        outcome,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nightshift_domain::layout::STATE_FOLDER;
    use std::cell::Cell;

    const IGNORES: &str = "target/\nnode_modules\n.env\nnotes.txt\n";

    /// A repository on the shift's branch, with one Builder's worktree of it, in a folder of its
    /// own that goes when the test ends.
    struct Bench {
        root: PathBuf,
        commit: String,
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            if let Err(e) = fs::remove_dir_all(&self.root) {
                eprintln!("{} was not removed: {e}", self.root.display());
            }
        }
    }

    fn run(dir: &Path, args: &[&str]) -> String {
        let mut all = vec![
            "-c",
            "user.name=Builder",
            "-c",
            "user.email=builder@example.com",
            "-c",
            "commit.gpgsign=false",
        ];
        all.extend(args);
        git(dir, &all).expect("git answers").trim().to_owned()
    }

    impl Bench {
        /// The Builder committed its work and nothing is merged yet.
        fn unmerged(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("ns-wt-release-{name}-{}", std::process::id()));
            fs::create_dir_all(root.join("repo")).expect("made");
            let mut bench = Self {
                root,
                commit: String::new(),
            };
            let repo = bench.repo();
            run(&repo, &["init", "-q", "-b", "shift"]);
            fs::write(repo.join(".gitignore"), IGNORES).expect("written");
            fs::write(repo.join("a.txt"), "a\n").expect("written");
            run(&repo, &["add", "."]);
            run(&repo, &["commit", "-qm", "start"]);
            let wt = bench.wt();
            let path = wt.display().to_string();
            run(&repo, &["worktree", "add", "-q", "-b", "shift-ab12", &path]);
            fs::write(wt.join("b.txt"), "b\n").expect("written");
            run(&wt, &["add", "."]);
            run(&wt, &["commit", "-qm", "work"]);
            bench.commit = run(&wt, &["rev-parse", "HEAD"]);
            bench.record(&wt, "shift-ab12");
            bench
        }

        fn merged(name: &str) -> Self {
            let bench = Self::unmerged(name);
            let merge = ["merge", "-q", "--no-ff", "-m", "merge", "shift-ab12"];
            run(&bench.repo(), &merge);
            bench
        }

        fn repo(&self) -> PathBuf {
            self.root.join("repo")
        }

        fn wt(&self) -> PathBuf {
            self.root.join("wt")
        }

        fn record(&self, path: &Path, branch: &str) {
            let text = format!(
                "path={}\nbranch={branch}\ncheckout={}\n",
                path.display(),
                self.repo().display()
            );
            fs::write(self.root.join("record"), text).expect("written");
        }

        fn remove_when(&self, standing: &dyn Fn() -> Standing) -> Removal {
            let record = self.root.join("record");
            let w = BuilderWorktree {
                workspace: &self.root,
                record: &record,
                commit: &self.commit,
                shift_branch: "shift",
            };
            remove(&w, &|| Ok(standing()))
        }

        fn remove(&self) -> Removal {
            self.remove_when(&builder)
        }

        /// It stayed, with its work in place, and this is why.
        fn kept(&self) -> Keep {
            self.kept_when(&builder)
        }

        fn kept_when(&self, standing: &dyn Fn() -> Standing) -> Keep {
            let done = self.remove_when(standing);
            assert!(self.wt().join("b.txt").is_file(), "{done:?}");
            assert!(done.cleared.is_empty(), "{done:?}");
            match done.outcome {
                Outcome::Kept(keep) => keep,
                other => panic!("it was not kept: {other:?}"),
            }
        }
    }

    fn builder() -> Standing {
        Standing {
            builder: true,
            ..Standing::default()
        }
    }

    #[test]
    fn a_merged_clean_worktree_goes_and_its_branch_and_commit_stay() {
        let bench = Bench::merged("clean");
        let done = bench.remove();
        assert_eq!(done.outcome, Outcome::Removed);
        assert_eq!(done.branch, "shift-ab12");
        assert!(!bench.wt().exists());
        let repo = bench.repo();
        assert_eq!(run(&repo, &["rev-parse", "shift-ab12"]), bench.commit);
        assert_eq!(run(&repo, &["show", "shift:b.txt"]), "b");
        assert!(bench.root.join("record").is_file());

        assert_eq!(bench.remove().outcome, Outcome::AlreadyRemoved);
    }

    #[test]
    fn changed_and_untracked_files_keep_it() {
        let bench = Bench::merged("dirty");
        fs::write(bench.wt().join("a.txt"), "changed\n").expect("written");
        fs::write(bench.wt().join("new file.txt"), "new\n").expect("written");
        let files = vec!["a.txt".to_owned(), "new file.txt".to_owned()];
        assert_eq!(bench.kept(), Keep::Changed(files));
    }

    #[test]
    fn a_renamed_file_is_named_once() {
        let bench = Bench::merged("renamed");
        run(&bench.wt(), &["mv", "a.txt", "c.txt"]);
        assert_eq!(bench.kept(), Keep::Changed(vec!["c.txt".to_owned()]));
    }

    #[test]
    fn an_edit_git_was_told_to_overlook_keeps_it() {
        let bench = Bench::merged("overlooked");
        run(
            &bench.wt(),
            &["update-index", "--skip-worktree", "--", "a.txt"],
        );
        fs::write(bench.wt().join("a.txt"), "mine\n").expect("written");
        assert_eq!(bench.kept(), Keep::Unchecked(vec!["a.txt".to_owned()]));
    }

    #[test]
    fn a_private_ignored_file_keeps_it_and_its_build_output() {
        let bench = Bench::merged("private");
        fs::create_dir(bench.wt().join("target")).expect("made");
        fs::write(bench.wt().join("target/app"), "built").expect("written");
        fs::write(bench.wt().join(".env"), "TOKEN=x").expect("written");
        fs::write(bench.wt().join("notes.txt"), "mine").expect("written");
        let files = vec![".env".to_owned(), "notes.txt".to_owned()];
        assert_eq!(bench.kept(), Keep::Ignored(files));
        assert!(bench.wt().join("target/app").is_file());
    }

    #[test]
    fn filing_a_shift_keeps_a_merged_worktree_that_holds_a_private_file() {
        let bench = Bench::merged("filed-private");
        fs::write(bench.wt().join(".env"), "KEY=1\n").expect("written");
        let record = bench.root.join("record");
        match release(&bench.root, &record, "shift") {
            Released::Kept(why) => assert!(why.contains(".env"), "{why}"),
            other => panic!("it was not kept: {other:?}"),
        }
        assert!(bench.wt().join(".env").is_file() && record.is_file());
        fs::remove_file(bench.wt().join(".env")).expect("removed");
        assert!(matches!(
            release(&bench.root, &record, "shift"),
            Released::Removed(_)
        ));
        assert!(!bench.wt().exists());
    }

    #[test]
    fn filing_keeps_a_worktree_whose_commit_no_branch_holds() {
        let bench = Bench::merged("detached");
        let wt = bench.wt();
        run(&wt, &["checkout", "-q", "--detach"]);
        run(
            &wt,
            &["commit", "-q", "--allow-empty", "-m", "on no branch"],
        );
        let lost = run(&wt, &["rev-parse", "--short=7", "HEAD"]);
        run(&wt, &["checkout", "-q", "shift-ab12"]);
        let said = release(&bench.root, &bench.root.join("record"), "agent");
        assert!(
            matches!(&said, Released::Kept(why) if why.ends_with(&format!("commit {lost} is on no branch"))),
            "{said:?}"
        );
        run(&wt, &["branch", "kept", &lost]);
        let said = release(&bench.root, &bench.root.join("record"), "agent");
        assert!(matches!(said, Released::Removed(_)), "{said:?}");
    }

    #[test]
    fn filing_in_a_copy_of_a_project_leaves_the_worktrees_of_the_original() {
        let bench = Bench::merged("copied");
        let copy = std::env::temp_dir().join(format!("ns-wt-copy-{}", std::process::id()));
        fs::create_dir_all(&copy).expect("made");
        let record = copy.join("record");
        fs::copy(bench.root.join("record"), &record).expect("copied");
        let done = release(&copy, &record, "shift");
        assert!(matches!(&done, Released::Kept(_)), "{done:?}");
        assert!(bench.wt().join("b.txt").is_file());
        // A repository outside the workspace that links to it is the workspace's own.
        fs::create_dir_all(copy.join(STATE_FOLDER)).expect("made");
        let link = format!("{}\n", resolved(&copy).display());
        fs::write(bench.repo().join(LINK_FILE), link).expect("linked");
        let done = release(&copy, &record, "shift");
        assert!(matches!(&done, Released::Removed(_)), "{done:?}");
        fs::remove_dir_all(&copy).expect("removed");
    }

    #[test]
    fn build_output_alone_goes_with_it() {
        let bench = Bench::merged("build");
        fs::create_dir_all(bench.wt().join("target/debug")).expect("made");
        fs::write(bench.wt().join("target/debug/app"), "built").expect("written");
        fs::create_dir_all(bench.wt().join("web/node_modules/x")).expect("made");
        fs::write(bench.wt().join("web/node_modules/x/i.js"), "x").expect("written");
        let done = bench.remove();
        assert_eq!(done.outcome, Outcome::Removed);
        assert_eq!(done.cleared, ["target/", "web/node_modules/"]);
        assert!(!bench.wt().exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_to_outside_go_and_what_they_lead_to_stays() {
        use std::os::unix::fs::symlink;
        let bench = Bench::merged("links");
        let outside = bench.root.join("shared");
        fs::create_dir(&outside).expect("made");
        fs::write(outside.join("kept"), "x").expect("written");
        symlink(&outside, bench.wt().join("node_modules")).expect("linked");
        fs::create_dir(bench.wt().join("target")).expect("made");
        symlink(&outside, bench.wt().join("target/shared")).expect("linked");
        assert_eq!(bench.remove().outcome, Outcome::Removed);
        assert!(!bench.wt().exists());
        assert!(outside.join("kept").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_record_that_names_a_link_removes_nothing() {
        let bench = Bench::merged("linked");
        let link = bench.root.join("link");
        std::os::unix::fs::symlink(bench.wt(), &link).expect("linked");
        bench.record(&link, "shift-ab12");
        assert_eq!(bench.kept(), Keep::NotAWorktree);
    }

    #[test]
    fn a_locked_worktree_stays_with_the_reason_it_was_locked_for() {
        let bench = Bench::merged("locked");
        let path = bench.wt().display().to_string();
        let lock = ["worktree", "lock", "--reason", "on loan", &path];
        run(&bench.repo(), &lock);
        assert_eq!(bench.kept(), Keep::Locked(Some("on loan".to_owned())));
    }

    #[test]
    fn unmerged_work_stays() {
        let bench = Bench::unmerged("unmerged");
        let keep = Keep::NotMerged {
            commit: bench.commit.clone(),
            into: "shift".to_owned(),
        };
        assert_eq!(bench.kept(), keep);
    }

    #[test]
    fn a_commit_added_after_the_merge_keeps_it() {
        let bench = Bench::merged("later");
        fs::write(bench.wt().join("c.txt"), "c\n").expect("written");
        run(&bench.wt(), &["add", "."]);
        run(&bench.wt(), &["commit", "-qm", "more"]);
        let keep = Keep::NotMerged {
            commit: run(&bench.wt(), &["rev-parse", "HEAD"]),
            into: "shift".to_owned(),
        };
        assert_eq!(bench.kept(), keep);
    }

    #[test]
    fn another_branch_or_none_keeps_it() {
        let bench = Bench::merged("branch");
        let other = |found: Option<&str>| Keep::OtherBranch {
            recorded: "shift-ab12".to_owned(),
            found: found.map(str::to_owned),
        };
        run(&bench.wt(), &["switch", "-q", "-c", "mine"]);
        assert_eq!(bench.kept(), other(Some("mine")));
        run(&bench.wt(), &["switch", "-q", "--detach"]);
        assert_eq!(bench.kept(), other(None));
    }

    #[test]
    fn only_a_recorded_builders_worktree_goes() {
        let bench = Bench::merged("others");
        assert_eq!(bench.kept_when(&Standing::default), Keep::NotABuilders);
        bench.record(&bench.repo(), "shift");
        assert_eq!(bench.kept(), Keep::OwnCheckout);
        let own = bench.root.join("coordinator");
        let path = own.display().to_string();
        run(&bench.repo(), &["switch", "-q", "--detach"]);
        run(&bench.repo(), &["worktree", "add", "-q", &path, "shift"]);
        bench.record(&own, "shift");
        assert_eq!(bench.kept(), Keep::ShiftBranch("shift".to_owned()));
        assert!(own.join("b.txt").is_file());
        bench.record(&bench.root, "shift-ab12");
        assert_eq!(bench.kept(), Keep::NotAWorktree);
        fs::remove_file(bench.root.join("record")).expect("removed");
        assert_eq!(bench.kept(), Keep::NotRecorded);
    }

    #[test]
    fn a_reader_keeps_it_until_its_process_ends() {
        use crate::process::{recorded, start_time, Alive};
        let bench = Bench::merged("reader");
        // It reads its input until that closes.
        let mut reader = std::process::Command::new("git")
            .args(["hash-object", "--stdin"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("started");
        let pid = reader.id().to_string();
        let start = start_time(&pid);
        let standing = || Standing {
            in_use_by: (recorded(&pid, &start) == Alive::Yes)
                .then(|| "the Reviewer of item ab12".to_owned())
                .into_iter()
                .collect(),
            ..builder()
        };
        let keep = Keep::InUse(vec!["the Reviewer of item ab12".to_owned()]);
        assert_eq!(bench.kept_when(&standing), keep);
        drop(reader.stdin.take());
        reader.wait().expect("ended");
        assert_eq!(bench.remove_when(&standing).outcome, Outcome::Removed);
    }

    #[test]
    fn work_still_pending_elsewhere_keeps_it() {
        let bench = Bench::merged("pending");
        let pending = Pending::Merge("api".to_owned());
        let standing = || Standing {
            pending: vec![pending.clone()],
            ..builder()
        };
        assert_eq!(bench.kept_when(&standing), Keep::Waiting(pending.clone()));
    }

    #[test]
    fn a_private_file_written_while_the_build_output_goes_is_kept() {
        let bench = Bench::merged("race");
        fs::create_dir(bench.wt().join("target")).expect("made");
        let asked = Cell::new(0);
        let standing = || {
            asked.set(asked.get() + 1);
            if asked.get() == 2 {
                fs::write(bench.wt().join(".env"), "TOKEN=x").expect("written");
            }
            builder()
        };
        let done = bench.remove_when(&standing);
        let keep = Keep::Ignored(vec![".env".to_owned()]);
        assert_eq!(done.outcome, Outcome::Kept(keep));
        assert_eq!(done.cleared, ["target/"]);
        assert!(bench.wt().join(".env").is_file());
    }

    #[test]
    fn an_interrupted_removal_is_finished_by_the_next() {
        let bench = Bench::merged("interrupted");
        fs::remove_dir_all(bench.wt()).expect("the folder went first");
        assert_eq!(bench.remove().outcome, Outcome::Removed);
        assert!(!run(&bench.repo(), &["worktree", "list"]).contains("shift-ab12"));
        assert_eq!(bench.remove().outcome, Outcome::AlreadyRemoved);
    }

    #[test]
    fn a_folder_that_lost_its_link_to_the_repository_stays() {
        let bench = Bench::merged("cut");
        fs::remove_file(bench.wt().join(crate::git::GIT_FOLDER)).expect("removed");
        assert_eq!(bench.kept(), Keep::NotAWorktree);
    }

    #[test]
    fn a_worktree_with_submodules_stays_whole_and_names_them() {
        let bench = Bench::merged("submodules");
        let repo = bench.repo();
        let sub = bench.root.join("sub");
        fs::create_dir(&sub).expect("made");
        run(&sub, &["init", "-q", "-b", "main"]);
        run(&sub, &["commit", "-q", "--allow-empty", "-m", "sub"]);
        let from = sub.display().to_string();
        let add = [
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            &from,
            "sub",
        ];
        run(&bench.wt(), &add);
        run(&bench.wt(), &["commit", "-qm", "sub"]);
        run(&repo, &["merge", "-q", "-m", "merge", "shift-ab12"]);
        assert_eq!(bench.kept(), Keep::Submodules(vec!["sub".to_owned()]));
        // A commit made only in the submodule is a change of the worktree.
        run(
            &bench.wt().join("sub"),
            &["commit", "-q", "--allow-empty", "-m", "mine"],
        );
        assert_eq!(bench.kept(), Keep::Changed(vec!["sub".to_owned()]));
    }

    /// The owner's files, ignored and not, copied into the worktree and noted as copies.
    fn with_copies(name: &str) -> Bench {
        let bench = Bench::merged(name);
        fs::write(bench.repo().join(".git/info/exclude"), "config/\n").expect("written");
        let files = [".env", "local.txt", "config/keys/dev.pem"];
        for file in files {
            for top in [bench.repo(), bench.wt()] {
                fs::create_dir_all(top.join(file).parent().expect("a folder")).expect("made");
                fs::write(top.join(file), format!("{file}\n")).expect("written");
            }
        }
        let files: Vec<String> = files.iter().map(|f| (*f).to_owned()).collect();
        note_copied(&bench.root.join("record"), &files).expect("noted");
        bench
    }

    #[test]
    fn unchanged_copies_of_the_owners_files_go_with_it() {
        let bench = with_copies("copies");
        assert_eq!(bench.remove().outcome, Outcome::Removed);
        assert!(!bench.wt().exists());
        for file in [".env", "local.txt", "config/keys/dev.pem"] {
            let text = fs::read_to_string(bench.repo().join(file)).expect("the owner's own");
            assert_eq!(text, format!("{file}\n"));
        }
        let filed = with_copies("copies-filed");
        let done = release(&filed.root, &filed.root.join("record"), "shift");
        assert!(matches!(&done, Released::Removed(_)), "{done:?}");
        assert!(!filed.wt().exists());
    }

    #[test]
    fn a_copy_that_was_changed_or_joined_by_another_file_keeps_it() {
        let bench = with_copies("copy-changed");
        let copy = bench.wt().join(".env");
        fs::write(&copy, "mine\n").expect("written");
        assert_eq!(bench.kept(), Keep::CopyChanged(vec![".env".to_owned()]));
        fs::write(&copy, ".env\n").expect("written");
        let more = bench.wt().join("config/keys/mine.pem");
        fs::write(&more, "x").expect("written");
        assert_eq!(bench.kept(), Keep::Ignored(vec!["config/".to_owned()]));
        fs::remove_file(more).expect("removed");
        fs::remove_file(bench.repo().join("local.txt")).expect("the owner removed his");
        let keep = Keep::CopyChanged(vec!["local.txt".to_owned()]);
        assert_eq!(bench.kept(), keep);
    }

    #[test]
    fn a_removal_git_refuses_is_reported_and_leaves_the_work_and_the_copies() {
        let bench = with_copies("refused");
        // Git takes what a submodule left in its own folder for one that is there.
        let modules = run(&bench.wt(), &["rev-parse", "--git-path", "modules"]);
        fs::create_dir_all(Path::new(&modules).join("old")).expect("made");
        let done = bench.remove();
        assert!(matches!(done.outcome, Outcome::Failed(_)), "{done:?}");
        for file in ["b.txt", ".env", "local.txt", "config/keys/dev.pem"] {
            assert!(bench.wt().join(file).is_file(), "{file}");
        }
        assert_eq!(run(&bench.repo(), &["show", "shift:b.txt"]), "b");
    }

    #[test]
    fn a_copy_of_a_project_never_removes_a_worktree_of_the_original() {
        let bench = Bench::merged("builder-copied");
        let copy = std::env::temp_dir().join(format!("ns-wt-builder-{}", std::process::id()));
        fs::create_dir_all(&copy).expect("made");
        let record = copy.join("record");
        fs::copy(bench.root.join("record"), &record).expect("copied");
        let w = BuilderWorktree {
            workspace: &copy,
            record: &record,
            commit: &bench.commit,
            shift_branch: "shift",
        };
        let done = remove(&w, &|| Ok(builder()));
        assert_eq!(done.outcome, Outcome::Kept(Keep::Elsewhere));
        assert!(bench.wt().join("b.txt").is_file());
        fs::remove_dir_all(&copy).expect("removed");
    }

    #[test]
    fn records_that_cannot_be_read_again_keep_it() {
        let bench = Bench::merged("unread");
        let record = bench.root.join("record");
        let w = BuilderWorktree {
            workspace: &bench.root,
            record: &record,
            commit: &bench.commit,
            shift_branch: "shift",
        };
        let done = remove(&w, &|| Err("the list is gone".to_owned()));
        let keep = Keep::Unreadable("the list is gone".to_owned());
        assert_eq!(done.outcome, Outcome::Kept(keep));
        assert!(bench.wt().join("b.txt").is_file());
    }
}
