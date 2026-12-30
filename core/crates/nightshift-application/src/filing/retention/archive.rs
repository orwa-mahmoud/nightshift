//! Exporting history to a verified archive, and restoring one: the tar written, read back and
//! checked item by item against its manifest before anything counts as kept.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{Command, Run as _, Stdio};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nightshift_domain::retention::{self as rules, LogLine, Logged, MANIFEST_FILE};

use super::apply::{append_log, line};
use super::units::{inside, rel_of, walk, Unit};
use super::{Left, ITEMS_FILE};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::said::{said, Said};
use crate::system::lock::PidLock;

/// What an export wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exported {
    pub archive: String,
    pub files: usize,
    /// The items it holds, by path under the state folder.
    pub items: Vec<String>,
    pub skipped: Vec<Left>,
}

/// The name macOS gives the file that carries another file's attributes in an archive.
const ATTRIBUTES_PREFIX: &str = "._";

/// The `tar` that packs: on Windows the system's own, as the one Git for Windows brings reads the
/// drive of `C:\` as the name of another computer.
fn tar_program() -> PathBuf {
    if let Some(own) = crate::system::env::var_os("SystemRoot")
        .filter(|_| cfg!(windows))
        .map(|root| Path::new(&root).join("System32").join("tar.exe"))
        .filter(|own| own.holds_file())
    {
        return own;
    }
    PathBuf::from("tar")
}

fn tar(args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let out = Command::new(tar_program())
        .args(args)
        // On macOS, an archive with only the files: another system reads attributes as files.
        .env("COPYFILE_DISABLE", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("tar could not start: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "tar failed (exit {}): {}",
            out.status
                .code()
                .map_or_else(|| "signal".to_owned(), |c| c.to_string()),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// The plain files under `dir`, by path relative to it; an error names anything else found there.
fn plain_files(dir: &Path) -> Result<Vec<String>, String> {
    let (mut files, mut links) = (Vec::new(), Vec::new());
    walk(dir, dir, &mut files, &mut links);
    if let Some(l) = links.first() {
        return Err(format!("it holds {l}, which is not a plain file"));
    }
    Ok(files.into_iter().map(|f| f.0).collect())
}

/// Check an extracted export at `dir` against its own manifest: every file listed, each digest
/// the same, nothing else there but attributes macOS adds to an archive by itself. Answers the
/// manifest's `(digest, path)` pairs.
fn check_extracted(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let text = fs::read_to_string(dir.join(MANIFEST_FILE))
        .map_err(|e| format!("it holds no readable {MANIFEST_FILE}: {e}"))?;
    let listed = rules::read_manifest(&text)?;
    let mut present: BTreeSet<String> = plain_files(dir)?.into_iter().collect();
    present.remove(MANIFEST_FILE);
    present.remove(ITEMS_FILE);
    for (digest, rel) in &listed {
        if !present.remove(rel) {
            return Err(format!(
                "{rel} is listed in its manifest and missing from it"
            ));
        }
        let bytes = fs::read(dir.join(rel)).map_err(|e| format!("{rel} cannot be read: {e}"))?;
        if nightshift_domain::digest::sha256_hex(&bytes) != *digest {
            return Err(format!("{rel} does not match its digest"));
        }
    }
    let is_attributes = |rel: &str| {
        rel.rsplit('/')
            .next()
            .is_some_and(|name| name.starts_with(ATTRIBUTES_PREFIX))
    };
    if let Some(extra) = present.iter().find(|rel| !is_attributes(rel)) {
        return Err(format!("{extra} is in it and not in its manifest"));
    }
    Ok(listed)
}

fn fresh_dir(base: &Path, name: &str) -> Result<PathBuf, String> {
    let dir = base.join(name);
    crate::system::write::drop_path(&dir)
        .map_err(|e| format!("{} was not cleared: {e}", dir.display()))?;
    fs::create_dir_all(&dir).map_err(|e| format!("{} was not created: {e}", dir.display()))?;
    Ok(dir)
}

fn cleanup(dir: &Path) {
    if let Err(e) = crate::system::write::drop_path(dir) {
        eprintln!(
            "retain-history: the working folder {} was not removed: {e}",
            dir.display()
        );
    }
}

/// Write the archive at `partial` from `entries` under the state folder `ns`: each file is staged
/// in `staging` beside the manifest and item list (linked where the file system allows, copied
/// otherwise), packed, then read back and checked against the manifest.
fn pack(
    staging: &Path,
    partial: &Path,
    ns: &Path,
    entries: &[(String, String)],
    items_text: &str,
) -> Result<(), String> {
    let content = staging.join("content");
    fs::create_dir_all(&content)
        .map_err(|e| format!("{} was not created: {e}", content.display()))?;
    fs::write(content.join(MANIFEST_FILE), rules::manifest(entries)).map_err(|e| e.to_string())?;
    fs::write(content.join(ITEMS_FILE), items_text).map_err(|e| e.to_string())?;
    for (_, rel) in entries {
        let (from, to) = (ns.join(rel), content.join(rel));
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("{} was not created: {e}", parent.display()))?;
        }
        if fs::hard_link(&from, &to).is_err() {
            fs::copy(&from, &to).map_err(|e| format!("{rel} was not staged: {e}"))?;
        }
    }
    tar(&[
        "-czf".as_ref(),
        partial.as_os_str(),
        "-C".as_ref(),
        content.as_os_str(),
        ".".as_ref(),
    ])?;
    let check = staging.join("check");
    fs::create_dir_all(&check).map_err(|e| e.to_string())?;
    tar(&[
        "-xzf".as_ref(),
        partial.as_os_str(),
        "-C".as_ref(),
        check.as_os_str(),
    ])?;
    let read_back = check_extracted(&check)?;
    if read_back.len() != entries.len() {
        return Err("the archive read back lists other files than were written".into());
    }
    Ok(())
}

/// Write `units` to a compressed archive in `dir` with a manifest of SHA-256 digests, read it back
/// and check every file against the manifest, and only then give it its name and record it. An
/// archive cut short keeps its `.partial` name and is never trusted. An item holding a link is
/// not exported.
///
/// # Errors
/// The folder is inside the state folder or cannot be written, or the archive did not verify.
pub fn export(site: &Site, _held: &PidLock, units: &[&Unit], dir: &Path) -> Result<Exported, Said> {
    let ns = site.state().root();
    let dir = fs::create_dir_all(dir)
        .and_then(|()| crate::system::fs::resolved(dir))
        .map_err(|e| {
            said!(
                "exportFolder",
                "the folder {folder} cannot hold an export: {why}",
                folder = dir.display(),
                why = e
            )
        })?;
    if crate::system::fs::resolved(ns).is_ok_and(|n| dir.starts_with(n)) {
        return Err(said!(
            "exportInside",
            "an export inside {records}/ could be removed with what it keeps",
            records = site.records_name()
        ));
    }
    let archive_rel = crate::filing::archive::root(site)
        .and_then(|r| rel_of(ns, &r))
        .ok_or_else(|| {
            said!(
                "exportNoArchive",
                "the archive root does not resolve, so the export could not be recorded"
            )
        })?;
    written(site, units, &dir, &archive_rel).map_err(|why| {
        said!(
            "exportFailed",
            "the export did not finish, so nothing counts as exported: {why}",
            why = why
        )
    })
}

/// The archive of `units` written in `dir`, checked, named, and recorded in the log under the
/// archive root `archive_rel`.
fn written(
    site: &Site,
    units: &[&Unit],
    dir: &Path,
    archive_rel: &str,
) -> Result<Exported, String> {
    let ns = site.state().root();
    let mut done = Exported::default();
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut items_text = String::new();
    for u in units {
        if let Some(l) = u.links.first() {
            done.skipped.push((
                u.rel.clone(),
                said!(
                    "leftHoldsLink",
                    "it holds the link {link}, which an export never carries",
                    link = l
                ),
            ));
            continue;
        }
        let mut digests = Vec::new();
        for (rel, _, _) in &u.files {
            let bytes = fs::read(ns.join(rel)).map_err(|e| format!("{rel} cannot be read: {e}"))?;
            digests.push((nightshift_domain::digest::sha256_hex(&bytes), rel.clone()));
        }
        entries.extend(digests);
        nightshift_domain::put!(
            items_text,
            "{}\t{}\t{}\n",
            u.rel,
            u.category.word(),
            u.fingerprint
        );
        done.items.push(u.rel.clone());
    }
    if done.items.is_empty() {
        return Ok(done);
    }
    let mut name = format!("nightshift-retention-{}", crate::system::clock::utc_stamp());
    let mut n = 2;
    while fs::symlink_metadata(dir.join(format!("{name}.tar.gz"))).is_ok() {
        name = format!(
            "nightshift-retention-{}-{n}",
            crate::system::clock::utc_stamp()
        );
        n += 1;
    }
    let staging = fresh_dir(dir, &format!(".{name}.staging"))?;
    let partial = dir.join(format!("{name}.tar.gz.partial"));
    let finished = pack(&staging, &partial, ns, &entries, &items_text);
    cleanup(&staging);
    if let Err(e) = finished {
        cleanup(&partial);
        return Err(e);
    }
    let archive = dir.join(format!("{name}.tar.gz"));
    fs::rename(&partial, &archive)
        .map_err(|e| format!("{} was not named: {e}", archive.display()))?;
    let bytes =
        fs::read(&archive).map_err(|e| format!("{} cannot be read: {e}", archive.display()))?;
    let digest = nightshift_domain::digest::sha256_hex(&bytes);
    done.archive = archive.display().to_string();
    done.files = entries.len();
    let log: Vec<LogLine> = units
        .iter()
        .filter(|u| done.items.contains(&u.rel))
        .map(|u| {
            line(
                Logged::Exported,
                &u.rel,
                rules::export_detail(&u.fingerprint, bytes.len() as u64, &digest, &done.archive),
            )
        })
        .collect();
    append_log(site, archive_rel, &log)?;
    Ok(done)
}

/// What a restore put back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restored {
    pub archive: String,
    pub files: usize,
    pub restored: Vec<String>,
    pub skipped: Vec<Left>,
}

/// Put an export back into this workspace's state folder: the whole archive is read and checked
/// against its manifest first, and nothing is written unless it matches. A file already there
/// unchanged is left; a different one there is never overwritten. Each file written is read back
/// against its digest, and each item restored is recorded.
///
/// # Errors
/// The archive cannot be read or does not match its manifest, or a file could not be written.
pub fn restore(site: &Site, _held: &PidLock, archive: &Path) -> Result<Restored, Said> {
    let ns = site.state().root();
    if !is_plain_file(archive) {
        return Err(said!(
            "restoreNotAFile",
            "{archive} is not an export file",
            archive = archive.display()
        ));
    }
    let failed = |why: String| {
        said!(
            "restoreFailed",
            "the restore did not finish: {why}",
            why = why
        )
    };
    let base = crate::system::env::temp_dir();
    let work = fresh_dir(
        &base,
        &format!(
            "nightshift-restore-{}-{}",
            crate::system::env::process_id(),
            crate::system::clock::utc_stamp()
        ),
    )
    .map_err(failed)?;
    let listed = tar(&[
        "-xzf".as_ref(),
        archive.as_os_str(),
        "-C".as_ref(),
        work.as_os_str(),
    ])
    .and_then(|()| check_extracted(&work))
    .map_err(|e| {
        said!(
            "restoreMismatch",
            "{archive} does not match its manifest, so nothing was restored: {why}",
            archive = archive.display(),
            why = e
        )
    });
    let listed = match listed {
        Ok(l) => l,
        Err(e) => {
            cleanup(&work);
            return Err(e);
        }
    };
    let items: Vec<String> = fs::read_to_string(work.join(ITEMS_FILE))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split('\t').next().map(str::to_owned))
        .filter(|r| rules::safe_member(r))
        .collect();
    let mut done = Restored {
        archive: archive.display().to_string(),
        files: listed.len(),
        ..Restored::default()
    };
    let result = listed
        .iter()
        .try_for_each(|(digest, rel)| restore_file(site, &work, (digest, rel), &mut done));
    cleanup(&work);
    result.map_err(failed)?;
    let archive_rel = crate::filing::archive::root(site)
        .and_then(|r| rel_of(ns, &r))
        .ok_or_else(|| {
            failed("the archive root does not resolve, so the restore could not be recorded".into())
        })?;
    let log: Vec<LogLine> = items
        .iter()
        .filter(|i| done.restored.iter().any(|r| inside(i, r)))
        .map(|i| line(Logged::Restored, i, format!("from {}", done.archive)))
        .collect();
    if !log.is_empty() {
        append_log(site, &archive_rel, &log).map_err(failed)?;
    }
    Ok(done)
}

/// One extracted file at `rel` in `work` written back into the records of `site` and checked
/// against its `digest`; skipped, with the reason, when anything is already there.
///
/// # Errors
/// The file would be written through a link or outside the state folder, or could not be read,
/// written or verified.
fn restore_file(
    site: &Site,
    work: &Path,
    (digest, rel): (&str, &str),
    done: &mut Restored,
) -> Result<(), String> {
    let ns = site.state().root();
    let dest = ns.join(rel);
    if let Ok(have) = fs::read(&dest) {
        let why = if nightshift_domain::digest::sha256_hex(&have) == digest {
            said!("leftSame", "already there, unchanged")
        } else {
            said!(
                "leftDifferent",
                "a different file is there; restore never overwrites one"
            )
        };
        done.skipped.push((rel.to_owned(), why));
        return Ok(());
    }
    if dest.is_named() {
        done.skipped.push((
            rel.to_owned(),
            said!("leftNotFile", "something other than a file is there"),
        ));
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        crate::filing::archive::state_path(ns, &rel_of(ns, parent).unwrap_or_default())
            .or_else(|| (parent == ns).then(|| ns.to_path_buf()))
            .ok_or_else(|| {
                format!(
                    "{rel} would be written through a link or outside {}/",
                    site.records_name()
                )
            })?;
        fs::create_dir_all(parent)
            .map_err(|e| format!("{} was not created: {e}", parent.display()))?;
    }
    let bytes = fs::read(work.join(rel)).map_err(|e| format!("{rel} cannot be read: {e}"))?;
    crate::system::write::replace_bytes(&dest, &bytes)
        .map_err(|e| format!("{rel} was not written: {e}"))?;
    let back = fs::read(&dest).map_err(|e| format!("{rel} cannot be read back: {e}"))?;
    if nightshift_domain::digest::sha256_hex(&back) != digest {
        return Err(format!("{rel} does not match its digest once written"));
    }
    done.restored.push(rel.to_owned());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_export_made_on_macos_matches_its_manifest_on_another_system() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let dir = scratch.path();
        fs::create_dir_all(dir.join("archive")).expect("the folder of the record");
        fs::write(dir.join("archive/a.md"), "a\n").expect("the record");
        fs::write(dir.join("archive/._a.md"), "attributes").expect("its attributes");
        let entries = [(
            nightshift_domain::digest::sha256_hex(b"a\n"),
            "archive/a.md".to_owned(),
        )];
        fs::write(dir.join(MANIFEST_FILE), rules::manifest(&entries)).expect("the manifest");
        assert_eq!(check_extracted(dir), Ok(entries.to_vec()));
        fs::write(dir.join("archive/b.md"), "b\n").expect("a file nobody listed");
        assert!(check_extracted(dir).is_err());
    }
}
