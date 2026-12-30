//! Writes that never leave a half-written file: each goes to a sibling file first and is renamed
//! into place.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use nightshift_domain::unfinished_write::part_for;

use crate::open_files::patiently;

/// The file beside `path` that one write goes to first. The app answers several requests at once, so
/// two writes of one process never share it.
fn sibling(path: &Path) -> io::Result<PathBuf> {
    static WRITES: AtomicU32 = AtomicU32::new(0);
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a file name is required"))?;
    Ok(path.with_file_name(part_for(
        &name.to_string_lossy(),
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed),
    )))
}

/// A link at `path` refused: Nightshift writes no file through a link.
fn refuse_link(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is a link; Nightshift writes no file through a link",
                path.display()
            ),
        ));
    }
    Ok(())
}

/// Replace `path` with `bytes`, atomically, whatever they hold. A link at `path` is refused.
///
/// # Errors
/// A link at `path`, or the write or rename failing.
pub fn replace_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    refuse_link(path)?;
    place(path, bytes, false)
}

/// Copy the file `from` to `to` with its permissions, so a copy cut short never stands under that
/// name. A link at `to` is refused.
///
/// # Errors
/// A link at `to`, or the copy or rename failing.
pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
    refuse_link(to)?;
    let tmp = sibling(to)?;
    let copied = fs::copy(from, &tmp).and_then(|_| patiently(|| fs::rename(&tmp, to)));
    landed(&tmp, copied)
}

pub(crate) fn replace_private_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    refuse_link(path)?;
    place(path, bytes, true)
}

/// Open the new file readable by its owner alone.
#[cfg(unix)]
fn owner_only(options: &mut fs::OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt as _;
    options.mode(0o600);
}

/// Windows sets access after the file exists: see [`restrict`].
#[cfg(not(unix))]
fn owner_only(_options: &mut fs::OpenOptions) {}

/// Make `path` readable by its owner alone, whatever mode a file already there had.
#[cfg(unix)]
fn restrict(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

/// On Windows, give `path` an access list of its own, inheriting nothing: its user and Local
/// System, full control, and no one else. A volume that cannot hold one fails the write.
#[cfg(windows)]
fn restrict(path: &Path) -> io::Result<()> {
    let user = std::env::var("USERNAME").map_err(|_| io::Error::other("USERNAME is not set"))?;
    // Windows finds some accounts only under their domain: a work account, or one named as the
    // computer is.
    let in_domain = std::env::var("USERDOMAIN").map(|domain| format!("{domain}\\{user}"));
    let mut refused = String::new();
    for account in std::iter::once(user).chain(in_domain) {
        let out = std::process::Command::new("icacls.exe")
            .arg(path)
            .args(["/inheritance:r", "/grant:r"])
            .arg(format!("{account}:F"))
            .arg("*S-1-5-18:F")
            .stdin(std::process::Stdio::null())
            .output()?;
        if out.status.success() {
            return Ok(());
        }
        String::from_utf8_lossy(&out.stderr)
            .trim()
            .clone_into(&mut refused);
    }
    Err(io::Error::other(format!(
        "{} cannot be made private: {refused}",
        path.display()
    )))
}

fn create(tmp: &Path, private: bool) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    if private {
        owner_only(&mut options);
    }
    options.open(tmp)
}

fn place(path: &Path, bytes: &[u8], private: bool) -> io::Result<()> {
    use std::io::Write as _;
    let tmp = sibling(path)?;
    let written = create(&tmp, private)
        .and_then(|mut f| f.write_all(bytes))
        .and_then(|()| if private { restrict(&tmp) } else { Ok(()) })
        .and_then(|()| patiently(|| fs::rename(&tmp, path)));
    landed(&tmp, written)
}

/// What became of the write that went through `tmp`, which does not stay when it failed.
fn landed(tmp: &Path, written: io::Result<()>) -> io::Result<()> {
    if let Err(error) = written {
        if let Err(cleanup) = fs::remove_file(tmp) {
            if cleanup.kind() != io::ErrorKind::NotFound {
                eprintln!(
                    "ns: the partial file {} was not removed: {cleanup}",
                    tmp.display()
                );
            }
        }
        return Err(error);
    }
    Ok(())
}

/// Remove a file, link or folder without following a link. One already gone is fine.
///
/// # Errors
/// It could not be removed.
pub fn drop_path(path: &Path) -> std::io::Result<()> {
    let result =
        if path.is_dir() && !fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use nightshift_domain::unfinished_write::part_of;

    use super::*;

    #[test]
    fn records_written_at_once_by_one_process_each_stand_whole() {
        let dir = std::env::temp_dir().join(format!("ns-write-at-once-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let record = dir.join("record.md");
        let texts: Vec<String> = ('a'..='h')
            .zip(1..)
            .map(|(c, n)| c.to_string().repeat(n * 20_000))
            .collect();
        std::thread::scope(|scope| {
            for text in &texts {
                let record = &record;
                scope.spawn(move || {
                    for _ in 0..40 {
                        replace_bytes(record, text.as_bytes()).expect("the record is written");
                    }
                });
            }
        });
        assert!(texts.contains(&fs::read_to_string(&record).unwrap()));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "nothing is left");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_on_its_way_names_its_record_and_its_process() {
        let made = sibling(Path::new("a-b.2024.md")).unwrap();
        let me = std::process::id().to_string();
        let name = made.to_str().unwrap();
        assert_eq!(part_of(name), Some(("a-b.2024.md", me.as_str())));
        assert_eq!(part_of(".a-b.md.42.part"), Some(("a-b.md", "42")));
        assert_eq!(part_of(".env-1.part"), None);
    }
}
