//! The Trash as the desktops of Linux and the BSDs keep it: a folder with what was moved, and beside
//! it a note for each that says where it was.
//! <https://specifications.freedesktop.org/trash-spec/latest/>

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};

use super::top_of_disk;

const NAME: &str = "Trash";
const MOVED: &str = "files";
const NOTES: &str = "info";
const NOTE: &str = ".trashinfo";
/// What a running desktop sets; without one nobody empties a Trash.
const DESKTOP: [&str; 3] = ["XDG_CURRENT_DESKTOP", "WAYLAND_DISPLAY", "DISPLAY"];

/// One Trash, and what the paths in its notes are told from: nothing for the one in the person's own
/// folder, whose notes hold whole paths.
struct Place {
    folder: PathBuf,
    top: Option<PathBuf>,
}

/// The Trash for what is at `path`: the person's own on the disk of their folder, else the one they
/// have at the top of its disk.
fn place(path: &Path) -> Option<Place> {
    let home = std::env::home_dir()?;
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|data| data.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let own = data.join(NAME);
    let top = top_of_disk(path)?;
    let there = own.ancestors().find(|above| above.is_dir())?;
    if top_of_disk(there)? == top {
        let has_desktop = || {
            DESKTOP
                .iter()
                .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
        };
        return (own.is_dir() || has_desktop()).then_some(Place {
            folder: own,
            top: None,
        });
    }
    let user = fs::metadata(&home).ok()?.uid();
    let folder = top.join(format!(".{NAME}-{user}"));
    let is_folder = fs::symlink_metadata(&folder).is_ok_and(|facts| facts.is_dir());
    is_folder.then_some(Place {
        folder,
        top: Some(top),
    })
}

#[cfg_attr(
    target_os = "macos",
    allow(dead_code, reason = "only its tests run there")
)]
pub fn takes(path: &Path) -> bool {
    place(path).is_some()
}

#[cfg_attr(
    target_os = "macos",
    allow(dead_code, reason = "only its tests run there")
)]
pub fn put(sets: &[Vec<PathBuf>]) -> Vec<io::Result<()>> {
    sets.iter().map(|set| put_whole(set, place)).collect()
}

/// Something that was moved, with what it takes to put it back.
struct Moved<'a> {
    from: &'a Path,
    to: PathBuf,
    note: PathBuf,
}

/// Moves `set` to where `place` says, all of it or nothing.
fn put_whole(set: &[PathBuf], place: impl Fn(&Path) -> Option<Place>) -> io::Result<()> {
    let mut moved: Vec<Moved> = Vec::new();
    for path in set {
        let one = place(path)
            .ok_or_else(|| io::Error::other(format!("there is no Trash for {}", path.display())))
            .and_then(|place| put_one(path, &place));
        match one {
            Ok(one) => moved.push(one),
            Err(why) => return Err(put_back(moved, why)),
        }
    }
    Ok(())
}

/// Puts `moved` back where it was, and answers `why` with what could not be.
fn put_back(moved: Vec<Moved>, why: io::Error) -> io::Error {
    let stuck: Vec<String> = moved
        .into_iter()
        .rev()
        .filter_map(|one| {
            let back = fs::rename(&one.to, one.from).and_then(|()| fs::remove_file(&one.note));
            let why = back.err()?;
            Some(format!(
                "{} could not be put back: {why}",
                one.from.display()
            ))
        })
        .collect();
    if stuck.is_empty() {
        return why;
    }
    io::Error::new(why.kind(), format!("{why}; {}", stuck.join("; ")))
}

/// Moves `path` to the Trash at `place`, under a name that is free there.
fn put_one<'a>(path: &'a Path, place: &Place) -> io::Result<Moved<'a>> {
    let named =
        |at: &Path, e: &io::Error| io::Error::new(e.kind(), format!("{}: {e}", at.display()));
    let (files, notes) = (place.folder.join(MOVED), place.folder.join(NOTES));
    for folder in [&files, &notes] {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)
            .map_err(|e| named(folder, &e))?;
    }
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other(format!("{} has no name", path.display())))?;
    let was = place
        .top
        .as_ref()
        .and_then(|top| path.strip_prefix(top).ok())
        .unwrap_or(path);
    let said = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        escaped(was),
        chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"),
    );
    for copy in 1_u32.. {
        let mut free = name.to_os_string();
        if copy > 1 {
            free.push(format!(".{copy}"));
        }
        let mut note_name: OsString = free.clone();
        note_name.push(NOTE);
        let (to, note) = (files.join(&free), notes.join(note_name));
        // The note is what takes the name, also from another program that moves something now.
        let mut open = match fs::File::create_new(&note) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            opened => opened.map_err(|e| named(&note, &e))?,
        };
        let goes = if fs::symlink_metadata(&to).is_ok() {
            None
        } else {
            Some(
                open.write_all(said.as_bytes())
                    .and_then(|()| fs::rename(path, &to)),
            )
        };
        match goes {
            Some(Ok(())) => {
                return Ok(Moved {
                    from: path,
                    to,
                    note,
                })
            }
            stays => {
                fs::remove_file(&note).map_err(|e| named(&note, &e))?;
                if let Some(Err(e)) = stays {
                    return Err(named(path, &e));
                }
            }
        }
    }
    Err(io::Error::other(format!(
        "no name is free for {}",
        path.display()
    )))
}

/// `path` as a note holds it: every byte that an address cannot have as a `%XX` escape.
fn escaped(path: &Path) -> String {
    path.as_os_str()
        .as_bytes()
        .iter()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~/".contains(byte) {
                char::from(*byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disk with a Trash of its own, removed afterwards.
    struct Disk(PathBuf);

    impl Disk {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("ns-trash-{name}-{}", std::process::id()));
            fs::create_dir_all(&root).expect("the folder is made");
            Self(root)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let file = self.0.join(name);
            fs::create_dir_all(file.parent().expect("a parent")).expect("the folders are made");
            fs::write(&file, text).expect("the file is written");
            file
        }

        fn put(&self, set: &[PathBuf]) -> io::Result<()> {
            put_whole(set, |_| {
                Some(Place {
                    folder: self.0.join(NAME),
                    top: None,
                })
            })
        }

        fn read(&self, name: &str) -> String {
            fs::read_to_string(self.0.join(NAME).join(name)).expect("it is in the Trash")
        }
    }

    impl Drop for Disk {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).expect("the folder is removed");
        }
    }

    #[test]
    fn what_goes_keeps_where_it_was_and_two_of_one_name_both_stay() {
        let disk = Disk::new("names");
        let first = disk.write("one place/a.jsonl", "first");
        let second = disk.write("other/a.jsonl", "second");
        disk.put(&[first.clone(), second]).expect("both go");
        assert!(!first.exists());
        assert_eq!(disk.read("files/a.jsonl"), "first");
        assert_eq!(disk.read("files/a.jsonl.2"), "second");
        let note = disk.read("info/a.jsonl.trashinfo");
        let was = note.lines().find_map(|line| line.strip_prefix("Path="));
        let was = was.and_then(nightshift_domain::url_text::percent_decoded);
        assert_eq!(was.as_deref(), first.to_str());
        assert!(note.contains("one%20place/a.jsonl"), "{note}");
    }

    #[test]
    fn a_set_of_which_one_cannot_go_stays_whole() {
        let disk = Disk::new("whole");
        let first = disk.write("a.jsonl", "first");
        let missing = disk.0.join("missing");
        disk.put(&[first.clone(), missing])
            .expect_err("one is not there");
        assert_eq!(fs::read_to_string(&first).expect("it is back"), "first");
        for folder in [MOVED, NOTES] {
            let left = fs::read_dir(disk.0.join(NAME).join(folder)).expect("the Trash is read");
            assert_eq!(left.count(), 0, "{folder}");
        }
    }
}
