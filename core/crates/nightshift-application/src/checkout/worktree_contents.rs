//! What a worktree holds beside its commits: changes, files Git ignores or was told not to check,
//! copies of the owner's files, and what is at work in it. It decides whether a folder may go, so
//! whatever cannot be read counts as a reason to keep it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::Run as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use nightshift_domain::made_again::is_named_so;
use nightshift_domain::worktree_keep::Keep;

use crate::checkout::git;
use crate::checkout::ignored::{self, is_a_tools, reads_same, Ignored, Known};
use crate::checkout::made_again;
use crate::checkout::work_target::Worktree;
use crate::crew::agent_edits;
use crate::project::workspace::LINK_FILE;
use crate::record::records::{field, set};
use crate::shift::keep_folder;
use crate::system::process;
use crate::system::process::Inside;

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

/// The files Nightshift copied into the worktree `record` names.
#[must_use]
pub fn copied(record: &Path) -> Vec<String> {
    field(record, COPIED)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// What is on record of the worktree `record` names beside what Git says of it.
#[must_use]
pub fn known(record: &Path) -> Known {
    Known {
        copies: copied(record),
        edits: agent_edits::of(record),
        again: made_again::of(record),
        whole: keep_folder::is_told(record),
    }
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
    Ok(crate::checkout::revision::dirty(&w.path)? && !only_copies_changed(w)?)
}

/// How far the ignored folders with the name of build output are looked into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Into {
    /// Their names are taken at their word: quick, for a line that only informs.
    Names,
    /// Everything in them is read.
    Files,
}

/// What the worktree of `w` holds that Git does not call a change and that may exist nowhere else:
/// ignored files no tool is known to make again, changed copies, and files Git was told not to
/// check.
///
/// # Errors
/// Git cannot answer, or a folder cannot be read.
pub fn private_files(w: &Worktree, into: Into) -> Result<Vec<String>, String> {
    let known = known(w.record());
    let (_, ignored) = status(&w.path)?;
    let (held, mut own) = sorted(&w.path, &known, ignored);
    if into == Into::Files {
        own.extend(kept_in(
            &w.path,
            &w.checkout,
            &known,
            &held.build,
            ignored::TIME,
        )?);
    } else {
        let folders = held.build.into_iter().filter(|e| e.ends_with('/'));
        own.extend(folders.filter(|e| !is_a_tools(&w.path, e)));
    }
    own.extend(
        held.copies
            .into_iter()
            .filter(|file| !reads_same(&w.path.join(file), &w.checkout.join(file))),
    );
    own.extend(unchecked(&w.path)?);
    Ok(own)
}

/// What a read-only Git command printed.
fn ask(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut all = vec!["--no-optional-locks"];
    all.extend(args);
    git::exchange(dir, &all, b"", |code| code == 0)
        .map(|(_, out)| String::from_utf8_lossy(&out).into_owned())
}

/// Whether the ignored `entry` of `folder` has the name of build output. A link to a build folder
/// elsewhere has too: only the link goes.
fn made_by_a_build(folder: &Path, entry: &str) -> bool {
    is_named_so(entry) || (folder.join(entry).is_link() && is_named_so(&format!("{entry}/")))
}

/// A changed file: whether it is new to Git, and its path.
type Changed = (bool, String);

/// Has a Git command read the files itself, so that it starts no watcher in a folder that may go.
pub const UNWATCHED: [&str; 2] = ["-c", "core.fsmonitor=false"];

/// What Git says when it leaves out a folder it may not read, and still ends well.
const UNREAD: &str = "could not open directory";

/// What `git status` says of `folder`: the files that changed, and the ignored entries.
fn status(folder: &Path) -> Result<(Vec<Changed>, Vec<String>), String> {
    let out = crate::checkout::git::command(folder, &UNWATCHED)
        .args([
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignored=matching",
            "--ignore-submodules=none",
        ])
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("git could not start in {}: {e}", folder.display()))?;
    let words = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() || words.contains(UNREAD) {
        return Err(format!(
            "git status in {}: {}",
            folder.display(),
            words.trim().replace('\n', "; ")
        ));
    }
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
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
#[derive(Debug, Default)]
pub struct Held {
    /// Ignored entries the project lists as made again.
    pub again: Vec<String>,
    /// Ignored entries a tool makes again.
    pub build: Vec<String>,
    /// Files Nightshift copied in that read as they do in the owner's checkout.
    pub copies: Vec<String>,
}

/// What the ignored folder `entry` of `folder` holds, when every file in it was copied in or is made
/// again.
fn all_known(folder: &Path, entry: &str, known: &Known) -> Option<Held> {
    let named = |all: &[String]| all.iter().any(|file| file.starts_with(entry));
    if !named(&known.copies) && !named(&known.again) {
        return None;
    }
    let mut found = Held::default();
    for item in fs::read_dir(folder.join(entry)).ok()? {
        let item = item.ok()?;
        let path = format!("{entry}{}", item.file_name().to_string_lossy());
        if known.makes_again(&path) {
            found.again.push(path);
        } else if item.file_type().ok()?.is_dir() {
            let inner = all_known(folder, &format!("{path}/"), known)?;
            found.again.extend(inner.again);
            found.copies.extend(inner.copies);
        } else if known.copies.contains(&path) {
            found.copies.push(path);
        } else {
            return None;
        }
    }
    Some(found)
}

/// The `ignored` entries of `folder`: those that may go with it as far as their names tell, and
/// those nobody makes again.
/// Nightshift writes its link to the workspace anew, as a build does its output.
fn sorted(folder: &Path, known: &Known, ignored: Vec<String>) -> (Held, Vec<String>) {
    let mut held = Held::default();
    let mut own = Vec::new();
    for entry in ignored {
        if known.makes_again(&entry) {
            held.again.push(entry);
        } else if entry == LINK_FILE || made_by_a_build(folder, &entry) {
            held.build.push(entry);
        } else if known.copies.contains(&entry) {
            held.copies.push(entry);
        } else if let Some(all) = entry
            .ends_with('/')
            .then(|| all_known(folder, &entry, known))
            .flatten()
        {
            held.again.extend(all.again);
            held.copies.extend(all.copies);
        } else {
            own.push(entry);
        }
    }
    (held, own)
}

/// The ignored folders of the worktree `folder` that a tool fills. A link to one elsewhere is not one.
///
/// # Errors
/// Git cannot answer.
pub fn tools_folders(folder: &Path, known: &Known) -> Result<Vec<String>, String> {
    let (_, ignored) = status(folder)?;
    let (held, _) = sorted(folder, known, ignored);
    Ok(held
        .build
        .iter()
        .filter_map(|entry| entry.strip_suffix('/'))
        .filter(|entry| !folder.join(entry).is_link() && is_a_tools(folder, entry))
        .map(str::to_owned)
        .collect())
}

/// What somebody may keep in the folders `build` of the worktree `folder`.
fn kept_in(
    folder: &Path,
    checkout: &Path,
    known: &Known,
    build: &[String],
    time: Duration,
) -> Result<Vec<String>, String> {
    let within = Ignored::new(folder, checkout, known, time);
    let mut out = Vec::new();
    for entry in build.iter().filter(|e| e.ends_with('/')) {
        out.extend(within.kept_in(entry)?);
    }
    out.retain(|path| !known.makes_again(path));
    Ok(out)
}

/// What `folder`, a worktree of `repository`, holds beside its commits, or why that keeps it.
///
/// # Errors
/// Why the worktree has to stay.
pub fn read(folder: &Path, repository: &Path, known: &Known) -> Result<Held, Keep> {
    let copies = &known.copies;
    let (changed, ignored) = status(folder).map_err(Keep::Unreadable)?;
    let (mut held, own) = if known.whole {
        let all = Held {
            build: ignored,
            ..Held::default()
        };
        (all, Vec::new())
    } else {
        let (held, mut own) = sorted(folder, known, ignored);
        let inside = kept_in(folder, repository, known, &held.build, ignored::TIME);
        own.extend(inside.map_err(Keep::Unreadable)?);
        (held, own)
    };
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

/// Every file that would be lost with `folder`, a worktree of `repository`: what is not committed,
/// what Git was told not to check, what only it holds, and copies that were changed there.
///
/// # Errors
/// It cannot be said in full.
pub fn lost(folder: &Path, repository: &Path, known: &Known) -> Result<Vec<String>, Keep> {
    let (changed, ignored) = status(folder).map_err(Keep::Unreadable)?;
    let (held, mut out) = sorted(folder, known, ignored);
    out.extend(
        kept_in(folder, repository, known, &held.build, ignored::TIME).map_err(Keep::Unreadable)?,
    );
    let mut copies = held.copies;
    for (new, path) in changed {
        if new && known.copies.contains(&path) {
            copies.push(path);
        } else {
            out.push(path);
        }
    }
    out.extend(
        copies
            .into_iter()
            .filter(|file| !reads_same(&folder.join(file), &repository.join(file))),
    );
    out.extend(unchecked(folder).map_err(Keep::Unreadable)?);
    let submodules = submodules(folder).map_err(Keep::Unreadable)?;
    if !submodules.is_empty() {
        return Err(Keep::Submodules(submodules));
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// How Git's own file watcher shows on its command line. It runs for one worktree until that is told
/// to end, and nobody works in it.
pub(crate) const WATCHER: &str = "fsmonitor--daemon";
/// How long Git's file watcher is given to end.
const WATCHER_ENDS: Duration = Duration::from_secs(3);

/// The processes inside a folder, Git's own file watcher apart from the others.
type Inhabitants = (Vec<Inside>, Vec<Inside>);

/// The [`Inhabitants`] of each of `folders`, whose links are followed already, at the cost of one.
fn inside_each(folders: &[PathBuf]) -> Result<Vec<Inhabitants>, String> {
    let all = process::inside_each(folders)?;
    if all.iter().all(Vec::is_empty) {
        return Ok(all.into_iter().map(|none| (Vec::new(), none)).collect());
    }
    let commands = process::commands().unwrap_or_default();
    let watches = |one: &Inside| {
        commands
            .iter()
            .any(|(pid, command)| *pid == one.pid && command.contains(WATCHER))
    };
    Ok(all
        .into_iter()
        .map(|inside| inside.into_iter().partition(watches))
        .collect())
}

/// `folder` with its links followed.
fn real(folder: &Path) -> Result<PathBuf, Keep> {
    fs::resolved(folder)
        .map_err(|e| Keep::Unreadable(format!("{} cannot be opened: {e}", folder.display())))
}

/// The [`Inhabitants`] of `folder`.
fn inside(folder: &Path) -> Result<Inhabitants, Keep> {
    let found = inside_each(&[real(folder)?]).map_err(Keep::Unreadable)?;
    Ok(found.into_iter().next().unwrap_or_default())
}

/// Who works in each of several folders, read once for all of them, for a look that changes nothing.
/// What takes a folder away asks at that moment instead: the default one knows no folder, so it asks
/// about each by itself.
#[derive(Default)]
pub struct Occupants {
    folders: Vec<PathBuf>,
    read: OnceLock<Result<Vec<Inhabitants>, String>>,
}

impl Occupants {
    /// Of `folders`; one that cannot be opened is asked about when its turn comes.
    #[must_use]
    pub fn of<'a>(folders: impl Iterator<Item = &'a Path>) -> Self {
        Self {
            folders: folders.filter_map(|folder| real(folder).ok()).collect(),
            read: OnceLock::new(),
        }
    }

    /// Read them, when that is still to do.
    pub fn read(&self) -> &Result<Vec<Inhabitants>, String> {
        self.read.get_or_init(|| inside_each(&self.folders))
    }

    /// As [`vacant`], for one of the folders this is of; any other is asked about by itself.
    ///
    /// # Errors
    /// As [`vacant`].
    pub fn vacant(&self, folder: &Path) -> Result<(), Keep> {
        let at = real(folder)?;
        let Some(place) = self.folders.iter().position(|known| *known == at) else {
            return vacant(folder);
        };
        let all = self.read().as_ref();
        only_the_watcher(&all.map_err(|why| Keep::Unreadable(why.clone()))?[place])
    }
}

/// End the file watcher Git runs for `folder`, and no other one, so that the folder can go.
///
/// # Errors
/// The system cannot say what is in the folder.
pub fn end_watcher(folder: &Path) -> Result<(), Keep> {
    // Windows does not tell what is in a folder, so Git is asked in any case.
    if !cfg!(windows) && inside(folder)?.0.is_empty() {
        return Ok(());
    }
    // Git finds a watcher by its socket, and says that none runs once that is gone.
    git::attempt(folder, &[WATCHER, "stop"]);
    for one in inside(folder)?.0.iter().filter(|one| one.name == "git") {
        if !process::signal(one.pid, process::Signal::Term) {
            eprintln!("ns: {one} was not told to end");
        }
    }
    let end = crate::system::clock::instant() + WATCHER_ENDS;
    while !inside(folder)?.0.is_empty() && crate::system::clock::instant() < end {
        crate::system::clock::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// Whether no process works inside `folder`, Git's own file watcher left out.
///
/// # Errors
/// The ones that do, or that the system cannot say.
pub fn vacant(folder: &Path) -> Result<(), Keep> {
    only_the_watcher(&inside(folder)?)
}

/// Whether nobody but Git's own file watcher is among them.
fn only_the_watcher((_, inside): &Inhabitants) -> Result<(), Keep> {
    if inside.is_empty() {
        return Ok(());
    }
    Err(Keep::Occupied(
        inside.iter().map(ToString::to_string).collect(),
    ))
}

/// The submodules `folder` names. Git refuses to remove such a worktree, set up or not.
fn submodules(folder: &Path) -> Result<Vec<String>, String> {
    const LINK: &str = "160000 ";
    Ok(ask(folder, &["ls-files", "--stage", "-z"])?
        .split_terminator('\0')
        .filter(|entry| entry.starts_with(LINK))
        .filter_map(|entry| entry.split_once('\t'))
        .map(|(_, path)| path.to_owned())
        .collect())
}

/// The files in `folder` marked assume-unchanged or skip-worktree, whose changes `git status`
/// leaves out.
fn unchecked(folder: &Path) -> Result<Vec<String>, String> {
    Ok(ask(folder, &["ls-files", "-v", "-z"])?
        .split_terminator('\0')
        .filter_map(|entry| entry.split_once(' '))
        .filter(|(tag, _)| *tag == "S" || tag.starts_with(|c: char| c.is_ascii_lowercase()))
        .map(|(_, path)| path)
        .filter(|path| folder.join(path).is_named())
        .map(str::to_owned)
        .collect())
}
