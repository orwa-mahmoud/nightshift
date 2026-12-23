//! Moving a record folder whole from one place among the records to another: one rename when
//! both sit on the same filesystem, otherwise a journaled copy that is verified before the source
//! is retired, so an interruption at any point recovers to one visible folder.

use std::fs;
use std::io::{self, BufRead as _, BufReader};
use std::path::{Path, PathBuf};

use crate::state_dir::{is_plain_file, is_plain_folder};

/// The suffix of a move's journal file, inside the journal folder.
const JOURNAL_SUFFIX: &str = ".move";
/// The prefix of a copy that is still being made, beside its destination. Hidden, so no reader
/// takes it for a record.
const COPY_PREFIX: &str = ".moving-";

/// How a folder reached its destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// One rename.
    Renamed,
    /// A journaled copy, verified, then the source retired.
    Copied,
}

/// What a copy does with a symbolic link in the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InnerLinks {
    /// The folder holds only files and folders, so a link is a mistake and stops the move.
    Refused,
    /// A link is made again as it is written.
    Kept,
}

/// What recovering an interrupted move did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recovered {
    /// The copy was complete: the source is retired, the destination stays.
    Finished(PathBuf),
    /// The copy was not complete: it is removed, and the source stays where it was.
    RolledBack(PathBuf),
    /// Both folders hold different content; both are kept and named.
    Conflict { from: PathBuf, to: PathBuf },
}

/// The hidden folder a copy is made in before it takes the destination's name.
fn copy_of(to: &Path) -> Option<PathBuf> {
    let name = to.file_name()?.to_string_lossy().into_owned();
    Some(to.with_file_name(format!("{COPY_PREFIX}{name}")))
}

/// Move the folder `from` to `to`, which must not exist yet, journaling in `journals` when the
/// move cannot be one rename.
///
/// # Errors
/// The destination exists, the source is not a plain folder, or a step failed; a failed copy
/// leaves the source in place and its journal for [`recover`].
pub fn move_folder(from: &Path, to: &Path, journals: &Path) -> io::Result<Moved> {
    move_folder_with(from, to, journals, InnerLinks::Refused, patient_rename)
}

/// [`move_folder`], for a folder that may hold anything, such as a project's checkout: the links in
/// it move as they are written.
///
/// # Errors
/// As [`move_folder`].
pub fn move_whole(from: &Path, to: &Path, journals: &Path) -> io::Result<Moved> {
    move_folder_with(from, to, journals, InnerLinks::Kept, patient_rename)
}

fn patient_rename(from: &Path, to: &Path) -> io::Result<()> {
    crate::open_files::patiently(|| fs::rename(from, to))
}

/// [`move_folder`] with what it does with links and the rename it tries first, so a test can stand
/// in for another filesystem.
///
/// # Errors
/// As [`move_folder`].
pub fn move_folder_with(
    from: &Path,
    to: &Path,
    journals: &Path,
    links: InnerLinks,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<Moved> {
    if !is_plain_folder(from) {
        return Err(io::Error::other(format!(
            "{} is not a plain folder",
            from.display()
        )));
    }
    if fs::symlink_metadata(to).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists", to.display()),
        ));
    }
    if let Some(up) = to.parent() {
        fs::create_dir_all(up)?;
    }
    match rename(from, to) {
        Ok(()) => return Ok(Moved::Renamed),
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {}
        Err(e) => return Err(e),
    }
    let copy = copy_of(to).ok_or_else(|| io::Error::other("the destination has no name"))?;
    let journal = journal_file(journals, to)?;
    fs::create_dir_all(journals)?;
    crate::write::replace(
        &journal,
        &format!("from={}\nto={}\n", from.display(), to.display()),
    )?;
    if fs::symlink_metadata(&copy).is_ok() {
        fs::remove_dir_all(&copy)?;
    }
    copy_tree(from, &copy, links)?;
    if !same_tree(from, &copy)? {
        return Err(io::Error::other(format!(
            "the copy of {} at {} does not match it",
            from.display(),
            copy.display()
        )));
    }
    fs::rename(&copy, to)?;
    fs::remove_dir_all(from)?;
    fs::remove_file(&journal)?;
    Ok(Moved::Copied)
}

/// The journal file of the move into `to`.
fn journal_file(journals: &Path, to: &Path) -> io::Result<PathBuf> {
    let name = to
        .file_name()
        .ok_or_else(|| io::Error::other("the destination has no name"))?;
    Ok(journals.join(format!("{}{JOURNAL_SUFFIX}", name.to_string_lossy())))
}

/// Finish or roll back every move a journal in `journals` records, so each folder is visible in
/// one place; a journal whose move is settled goes.
///
/// # Errors
/// A journal or folder could not be read or removed.
pub fn recover(journals: &Path) -> io::Result<Vec<Recovered>> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(journals) else {
        return Ok(out);
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| is_plain_file(p) && p.to_string_lossy().ends_with(JOURNAL_SUFFIX))
        .collect();
    files.sort();
    for journal in files {
        let text = fs::read_to_string(&journal)?;
        let field = |k: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(&format!("{k}=")))
                .map(PathBuf::from)
        };
        let (Some(from), Some(to)) = (field("from"), field("to")) else {
            return Err(io::Error::other(format!(
                "{} names no source and destination",
                journal.display()
            )));
        };
        if let Some(copy) = copy_of(&to).filter(|c| fs::symlink_metadata(c).is_ok()) {
            if is_plain_folder(&from) {
                fs::remove_dir_all(&copy)?;
                out.push(Recovered::RolledBack(from.clone()));
                fs::remove_file(&journal)?;
                continue;
            }
            if fs::symlink_metadata(&to).is_err() {
                fs::rename(&copy, &to)?;
            }
        }
        match (is_plain_folder(&from), is_plain_folder(&to)) {
            // A verified copy took the destination's name and the source was being removed:
            // whatever of the source is left is in the destination as it was.
            (true, true) if held_in(&from, &to)? => {
                fs::remove_dir_all(&from)?;
                out.push(Recovered::Finished(to.clone()));
            }
            (true, true) => {
                out.push(Recovered::Conflict { from, to });
                continue;
            }
            (false, true) => out.push(Recovered::Finished(to.clone())),
            (true, false) => out.push(Recovered::RolledBack(from.clone())),
            (false, false) => {}
        }
        fs::remove_file(&journal)?;
    }
    Ok(out)
}

/// Copy the folder `from` to `to`, files and folders alike, each file with the time it was changed.
fn copy_tree(from: &Path, to: &Path, links: InnerLinks) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let (path, kind) = (e.path(), e.file_type()?);
        let dest = to.join(e.file_name());
        if kind.is_symlink() {
            if links == InnerLinks::Refused {
                return Err(io::Error::other(format!(
                    "{} is a link; a folder holding one is not moved",
                    path.display()
                )));
            }
            link_again(&path, &dest)?;
        } else if kind.is_dir() {
            copy_tree(&path, &dest, links)?;
        } else if kind.is_file() {
            copy_file(&path, &dest)?;
        } else {
            return Err(io::Error::other(format!(
                "{} is no file, folder or link, and cannot be copied",
                path.display()
            )));
        }
    }
    Ok(())
}

/// Copy one file with the time it was changed, which says what is newer than what. One that may not
/// be written, as an object Git keeps is, has the time of its copy.
fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to)?;
    let about = fs::metadata(from)?;
    if about.permissions().readonly() {
        return Ok(());
    }
    fs::File::options()
        .write(true)
        .open(to)?
        .set_modified(about.modified()?)
}

/// Make at `to` the symbolic link that is at `from`, leading where it says.
#[cfg(unix)]
fn link_again(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(from)?, to)
}

/// Make at `to` the symbolic link that is at `from`, leading where it says.
#[cfg(windows)]
fn link_again(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::fs::{symlink_dir, symlink_file, FileTypeExt as _};
    let target = fs::read_link(from)?;
    if fs::symlink_metadata(from)?.file_type().is_symlink_dir() {
        symlink_dir(target, to)
    } else {
        symlink_file(target, to)
    }
}

/// Every file under `dir`, relative to it, in path order.
fn files_under(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for e in fs::read_dir(dir.join(&rel))? {
            let e = e?;
            let r = rel.join(e.file_name());
            if e.file_type()?.is_dir() {
                stack.push(r.clone());
            }
            out.push(r);
        }
    }
    out.sort();
    Ok(out)
}

/// Whether every file still under `part` is under `whole` at the same place with the same bytes,
/// as a source part way through its removal is in the copy that replaced it.
fn held_in(part: &Path, whole: &Path) -> io::Result<bool> {
    for rel in files_under(part)? {
        if !alike(&part.join(&rel), &whole.join(&rel))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether two folders hold the same files, folders and links with the same content.
fn same_tree(a: &Path, b: &Path) -> io::Result<bool> {
    let (left, right) = (files_under(a)?, files_under(b)?);
    if left != right {
        return Ok(false);
    }
    for rel in left {
        if !alike(&a.join(&rel), &b.join(&rel))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether what is at `x` is at `y` too: a folder, a link that says the same, or a file with the
/// same bytes.
fn alike(x: &Path, y: &Path) -> io::Result<bool> {
    let one = fs::symlink_metadata(x)?.file_type();
    let other = match fs::symlink_metadata(y) {
        Ok(about) => about.file_type(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if one.is_symlink() || other.is_symlink() {
        return Ok(one.is_symlink()
            && other.is_symlink()
            && fs::read_link(x)? == fs::read_link(y)?);
    }
    if one.is_dir() || other.is_dir() {
        return Ok(one.is_dir() && other.is_dir());
    }
    same_bytes(x, y)
}

/// Whether two files hold the same bytes, read a piece at a time.
fn same_bytes(x: &Path, y: &Path) -> io::Result<bool> {
    if fs::metadata(x)?.len() != fs::metadata(y)?.len() {
        return Ok(false);
    }
    let mut x = BufReader::new(fs::File::open(x)?);
    let mut y = BufReader::new(fs::File::open(y)?);
    loop {
        let (one, other) = (x.fill_buf()?, y.fill_buf()?);
        let read = one.len().min(other.len());
        if one[..read] != other[..read] {
            return Ok(false);
        }
        if read == 0 {
            return Ok(one.len() == other.len());
        }
        x.consume(read);
        y.consume(read);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder of its own for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ns-folder-move-{name}-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tree(root: &Path) -> PathBuf {
        let from = root.join("plans/night-work");
        fs::create_dir_all(from.join("decisions")).unwrap();
        fs::write(from.join("punch-list.md"), "# Punch List — Night Work\n").unwrap();
        fs::write(from.join("decisions/which.md"), "- open\n").unwrap();
        from
    }

    fn other_disk(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::CrossesDevices))
    }

    #[test]
    fn a_folder_on_the_same_filesystem_moves_in_one_rename() {
        let t = scratch("a_folder_on_the_same_filesystem_moves_in");
        let from = tree(t.as_path());
        let to = t.as_path().join("shifts/night-work");
        let moved = move_folder(&from, &to, &t.as_path().join("runtime/moves")).unwrap();
        assert_eq!(moved, Moved::Renamed);
        assert!(!from.exists());
        assert!(to.join("decisions/which.md").is_file());
    }

    #[test]
    fn a_move_across_filesystems_is_copied_verified_and_leaves_no_journal() {
        let t = scratch("a_move_across_filesystems_is_copied_veri");
        let from = tree(t.as_path());
        let to = t.as_path().join("shifts/night-work");
        let journals = t.as_path().join("runtime/moves");
        let moved =
            move_folder_with(&from, &to, &journals, InnerLinks::Refused, other_disk).unwrap();
        assert_eq!(moved, Moved::Copied);
        assert!(!from.exists());
        assert_eq!(
            fs::read_to_string(to.join("punch-list.md")).unwrap(),
            "# Punch List — Night Work\n"
        );
        assert_eq!(fs::read_dir(&journals).unwrap().count(), 0);
    }

    #[test]
    #[cfg(unix)]
    fn a_link_in_the_folder_stops_a_copy_or_moves_as_it_is_written() {
        let t = scratch("a_link_in_the_folder");
        let from = tree(t.as_path());
        for (target, link) in [("punch-list.md", "inside"), ("/gone/away", "broken")] {
            std::os::unix::fs::symlink(target, from.join(link)).unwrap();
        }
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let list = fs::File::options()
            .write(true)
            .open(from.join("punch-list.md"))
            .unwrap();
        list.set_modified(old).unwrap();
        let to = t.as_path().join("kept/night-work");
        let journals = t.as_path().join("moves");
        let refused = move_folder_with(&from, &to, &journals, InnerLinks::Refused, other_disk);
        assert!(refused.is_err() && !to.exists());
        assert_eq!(
            recover(&journals).unwrap(),
            [Recovered::RolledBack(from.clone())]
        );
        let kept = move_folder_with(&from, &to, &journals, InnerLinks::Kept, other_disk);
        assert_eq!(kept.unwrap(), Moved::Copied);
        assert!(!from.exists());
        assert_eq!(
            fs::read_link(to.join("inside")).unwrap(),
            Path::new("punch-list.md")
        );
        assert_eq!(
            fs::read_link(to.join("broken")).unwrap(),
            Path::new("/gone/away")
        );
        let changed = fs::metadata(to.join("punch-list.md")).unwrap().modified();
        assert_eq!(changed.unwrap(), old);
    }

    #[test]
    fn a_taken_destination_is_refused_and_nothing_moves() {
        let t = scratch("a_taken_destination_is_refused_and_nothi");
        let from = tree(t.as_path());
        let to = t.as_path().join("shifts/night-work");
        fs::create_dir_all(&to).unwrap();
        assert!(move_folder(&from, &to, &t.as_path().join("runtime/moves")).is_err());
        assert!(from.join("punch-list.md").is_file());
    }

    fn journal(journals: &Path, from: &Path, to: &Path) {
        fs::create_dir_all(journals).unwrap();
        fs::write(
            journals.join("night-work.move"),
            format!("from={}\nto={}\n", from.display(), to.display()),
        )
        .unwrap();
    }

    #[test]
    fn a_copy_interrupted_before_it_finished_rolls_back_to_the_source() {
        let t = scratch("a_copy_interrupted_before_it_finished_ro");
        let from = tree(t.as_path());
        let to = t.as_path().join("shifts/night-work");
        let journals = t.as_path().join("runtime/moves");
        journal(&journals, &from, &to);
        let partial = t.as_path().join("shifts/.moving-night-work");
        fs::create_dir_all(&partial).unwrap();
        fs::write(partial.join("punch-list.md"), "# Punch").unwrap();
        let done = recover(&journals).unwrap();
        assert_eq!(done, [Recovered::RolledBack(from.clone())]);
        assert!(from.join("decisions/which.md").is_file());
        assert!(!partial.exists() && !to.exists());
        assert_eq!(recover(&journals).unwrap(), []);
    }

    #[test]
    fn a_copy_interrupted_after_it_was_verified_finishes_at_the_destination() {
        let t = scratch("a_copy_interrupted_after_it_was_verified");
        let from = tree(t.as_path());
        let to = t.as_path().join("shifts/night-work");
        let journals = t.as_path().join("runtime/moves");
        journal(&journals, &from, &to);
        copy_tree(&from, &to, InnerLinks::Refused).unwrap();
        let done = recover(&journals).unwrap();
        assert_eq!(done, [Recovered::Finished(to.clone())]);
        assert!(!from.exists());
        assert!(to.join("decisions/which.md").is_file());
        assert_eq!(recover(&journals).unwrap(), []);
    }

    #[test]
    fn a_source_cut_short_while_it_was_removed_finishes_at_the_destination() {
        let t = scratch("a_source_cut_short_while_it_was_removed");
        let from = tree(t.as_path());
        let to = t.as_path().join("shifts/night-work");
        let journals = t.as_path().join("runtime/moves");
        journal(&journals, &from, &to);
        copy_tree(&from, &to, InnerLinks::Refused).unwrap();
        fs::remove_file(from.join("punch-list.md")).unwrap();
        let done = recover(&journals).unwrap();
        assert_eq!(done, [Recovered::Finished(to.clone())]);
        assert!(!from.exists());
        assert!(to.join("punch-list.md").is_file() && to.join("decisions/which.md").is_file());
        assert_eq!(recover(&journals).unwrap(), []);
    }

    #[test]
    fn a_source_file_the_destination_lacks_is_a_conflict_both_kept() {
        let t = scratch("a_source_file_the_destination_lacks");
        let from = tree(t.as_path());
        let to = t.as_path().join("shifts/night-work");
        let journals = t.as_path().join("runtime/moves");
        journal(&journals, &from, &to);
        copy_tree(&from, &to, InnerLinks::Refused).unwrap();
        fs::remove_file(to.join("decisions/which.md")).unwrap();
        let done = recover(&journals).unwrap();
        assert!(matches!(done.as_slice(), [Recovered::Conflict { .. }]));
        assert!(from.join("decisions/which.md").is_file() && to.is_dir());
    }

    #[test]
    fn two_different_folders_after_an_interruption_are_both_kept() {
        let t = scratch("two_different_folders_after_an_interrupt");
        let from = tree(t.as_path());
        let to = t.as_path().join("shifts/night-work");
        let journals = t.as_path().join("runtime/moves");
        journal(&journals, &from, &to);
        copy_tree(&from, &to, InnerLinks::Refused).unwrap();
        fs::write(to.join("punch-list.md"), "# Edited after\n").unwrap();
        let done = recover(&journals).unwrap();
        assert!(matches!(done.as_slice(), [Recovered::Conflict { .. }]));
        assert!(from.is_dir() && to.is_dir());
        assert!(journals.join("night-work.move").is_file());
    }
}
