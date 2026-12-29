//! Skill packages on disk: finding every `SKILL.md` package in a library folder, reading one,
//! and writing the person's own. A library is only ever read: nothing here writes inside it, runs
//! anything in it or installs from it. The person's own skills are packages in the app folder.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use nightshift_domain::skill::{Package, SKILL_FILE};

/// The folder of the app folder that holds the person's own skills, one package each.
pub const PERSONAL_FOLDER: &str = "skills";

/// How deep under a library's folder a package is looked for: deep enough for a plugin
/// marketplace's `plugins/<plugin>/skills/<skill>/SKILL.md`.
const DEPTH: usize = 4;
/// How deep under a folder a skill to import is looked for: an agent's plugin cache keeps
/// `<marketplace>/<plugin>/<version>/skills/<skill>/SKILL.md`, and some plugins nest one more.
const IMPORT_DEPTH: usize = 6;

/// Folders a package is never looked for in: hidden ones, and build and dependency output.
fn passed_over(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "node_modules" | "target")
}

/// One package found in a library: its folder, and what reading its `SKILL.md` gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub folder: PathBuf,
    pub package: Result<Package, String>,
}

/// Why a library could not be looked through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreadable {
    /// Its folder is not there.
    Missing,
    /// It is there and cannot be read, or is not a folder: what failed, where.
    Failed(String),
}

/// The person's own skills' folder in `app_folder`.
#[must_use]
pub fn personal_folder(app_folder: &Path) -> PathBuf {
    app_folder.join(PERSONAL_FOLDER)
}

/// The package in `folder`, read.
///
/// # Errors
/// Its `SKILL.md` cannot be read or holds no skill, with the file named.
pub fn read(folder: &Path) -> Result<Package, String> {
    let file = folder.join(SKILL_FILE);
    let text =
        fs::read_to_string(&file).map_err(|e| format!("reading {} failed: {e}", file.display()))?;
    Package::read(&text).map_err(|e| format!("{}: {e}", file.display()))
}

/// Every package under `root`, by folder in name order: `root` itself when it holds a
/// `SKILL.md`, else each folder below it that does, a few levels down at most. A package's own
/// folders are not looked into. A linked folder that is itself a package counts, as installers
/// that link skills into place leave them; a link to any other folder is not followed.
///
/// # Errors
/// `root` is not there, or it or a folder in it cannot be read.
pub fn scan(root: &Path) -> Result<Vec<Found>, Unreadable> {
    scan_to(root, DEPTH)
}

/// [`scan`], as deep as the skills an agent keeps are, for one to import.
///
/// # Errors
/// As [`scan`].
pub fn scan_deep(root: &Path) -> Result<Vec<Found>, Unreadable> {
    scan_to(root, IMPORT_DEPTH)
}

fn scan_to(root: &Path, depth: usize) -> Result<Vec<Found>, Unreadable> {
    match fs::metadata(root) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => {
            return Err(Unreadable::Failed(format!(
                "{} is not a folder",
                root.display()
            )))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Err(Unreadable::Missing),
        Err(e) => {
            return Err(Unreadable::Failed(format!(
                "reading {} failed: {e}",
                root.display()
            )))
        }
    }
    let mut found = Vec::new();
    walk(root, depth, &mut found).map_err(Unreadable::Failed)?;
    Ok(found)
}

/// Looks for packages in `folder`, and in the folders under it `depth` levels down.
fn walk(folder: &Path, depth: usize, found: &mut Vec<Found>) -> Result<(), String> {
    if folder.join(SKILL_FILE).holds_file() {
        found.push(Found {
            folder: folder.to_path_buf(),
            package: read(folder),
        });
        return Ok(());
    }
    if depth == 0 {
        return Ok(());
    }
    let listing = |e: std::io::Error| format!("listing {} failed: {e}", folder.display());
    let mut below: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(folder).map_err(listing)? {
        let entry = entry.map_err(listing)?;
        let kind = entry.file_type().map_err(listing)?;
        let name = entry.file_name();
        let linked_package = kind.is_symlink() && entry.path().join(SKILL_FILE).holds_file();
        if (kind.is_dir() || linked_package) && !passed_over(&name.to_string_lossy()) {
            below.push(entry.path());
        }
    }
    below.sort();
    for next in below {
        walk(&next, depth - 1, found)?;
    }
    Ok(())
}

/// `found` with one of each skill that is there in several versions, the one written last: packages
/// of one name whose folders differ in a single folder's name, as a plugin cache keeps them.
#[must_use]
pub fn newest(found: Vec<Found>) -> Vec<Found> {
    let written = |f: &Found| {
        fs::metadata(f.folder.join(SKILL_FILE))
            .and_then(|m| m.modified())
            .ok()
    };
    let key = |f: &Found| f.package.as_ref().ok().map(|p| p.key.clone());
    let mut out: Vec<Found> = Vec::new();
    for f in found {
        let same = out.iter().position(|o| {
            key(o).is_some() && key(o) == key(&f) && is_version_of(&o.folder, &f.folder)
        });
        match same {
            Some(at) if written(&f) > written(&out[at]) => out[at] = f,
            Some(_) => {}
            None => out.push(f),
        }
    }
    out
}

/// Whether two folders of one skill differ in exactly one folder above the skill's own.
fn is_version_of(one: &Path, other: &Path) -> bool {
    let (a, b): (Vec<_>, Vec<_>) = (one.components().collect(), other.components().collect());
    a.len() == b.len()
        && a.last() == b.last()
        && a.iter().zip(&b).filter(|(x, y)| x != y).count() == 1
}

/// A copy of the package in `from` as a new skill of the person's own in `personal` under `key`,
/// with its `SKILL.md` naming that key. `from` is only read. Returns what is left out, by its path
/// in the package: a link that leads out of it, and a folder no package is looked for in.
///
/// # Errors
/// `from` holds no skill, a skill of that key is already there, or a file cannot be read or written.
pub fn import(from: &Path, personal: &Path, key: &str) -> Result<Vec<String>, String> {
    readable(from)?;
    let mut package = read(from)?;
    let folder = new_folder(personal, key)?;
    let done = copy_for_reading(from, &folder).and_then(|left_out| {
        key.clone_into(&mut package.key);
        write(&folder, &package).map(|()| left_out)
    });
    done.map_err(|e| undone(&folder, e))
}

/// Keep `package` as a new skill of the person's own in `personal`, in a folder named by its key.
///
/// # Errors
/// A skill of that key is already there, or the package cannot be written.
pub fn create(personal: &Path, package: &Package) -> Result<PathBuf, String> {
    let folder = new_folder(personal, &package.key)?;
    write(&folder, package).map_err(|e| undone(&folder, e))?;
    Ok(folder)
}

/// Write `package` as the `SKILL.md` of `folder`, replacing what it held.
///
/// # Errors
/// The file cannot be written.
pub fn write(folder: &Path, package: &Package) -> Result<(), String> {
    let file = folder.join(SKILL_FILE);
    crate::system::write::replace(&file, &package.write())
        .map_err(|e| format!("writing {} failed: {e}", file.display()))
}

/// A copy of the package in `from`, every file of it, as a new skill of the person's own in
/// `personal` under `key`, with its `SKILL.md` naming that key. `from` is only read.
///
/// # Errors
/// A skill of that key is already there, the package holds a link, or a file cannot be read or
/// written.
pub fn copy(from: &Path, personal: &Path, key: &str) -> Result<PathBuf, String> {
    let mut package = read(from)?;
    let folder = new_folder(personal, key)?;
    let done = copy_tree(from, &folder).and_then(|()| {
        key.clone_into(&mut package.key);
        write(&folder, &package)
    });
    done.map_err(|e| undone(&folder, e))?;
    Ok(folder)
}

/// A copy of the package in `from`, in the folder `to`, for an agent to read. A link to another file
/// of the package is copied as that file. Any other link, and a folder no package is looked for in,
/// is left out and returned by its path in the package.
///
/// # Errors
/// A file cannot be read or written.
pub fn copy_for_reading(from: &Path, to: &Path) -> Result<Vec<String>, String> {
    own_files(from, &mut |source, inside, is_folder| {
        let target = to.join(inside);
        if is_folder {
            return fs::create_dir(&target)
                .map_err(|e| format!("making {} failed: {e}", target.display()));
        }
        fs::copy(source, &target).map(drop).map_err(|e| {
            format!(
                "copying {} to {} failed: {e}",
                source.display(),
                target.display()
            )
        })
    })
}

/// Whether [`copy_for_reading`] can give an agent the package in `folder`.
///
/// # Errors
/// Its `SKILL.md` leads out of it or holds no skill, or a file cannot be read.
pub fn readable(folder: &Path) -> Result<(), String> {
    let left_out = own_files(folder, &mut |source, _, is_folder| {
        if is_folder {
            return Ok(());
        }
        fs::File::open(source)
            .map(drop)
            .map_err(|e| format!("reading {} failed: {e}", source.display()))
    })?;
    if left_out.iter().any(|f| f == SKILL_FILE) {
        return Err(format!(
            "{} is a link to a file outside the skill's own folder",
            folder.join(SKILL_FILE).display()
        ));
    }
    read(folder).map(drop)
}

/// What [`own_files`] does with one file or folder: where it is, its path in the package, and
/// whether it is a folder.
type Each<'a> = dyn FnMut(&Path, &Path, bool) -> Result<(), String> + 'a;

/// Hand `each` the package's own folders and files, a folder before what is in it. Returns what is
/// left out, by its path in the package.
fn own_files(folder: &Path, each: &mut Each<'_>) -> Result<Vec<String>, String> {
    let root =
        fs::resolved(folder).map_err(|e| format!("opening {} failed: {e}", folder.display()))?;
    let mut left_out = Vec::new();
    walk_own(&root, &root, each, &mut left_out)?;
    Ok(left_out)
}

fn walk_own(
    root: &Path,
    from: &Path,
    each: &mut Each<'_>,
    left_out: &mut Vec<String>,
) -> Result<(), String> {
    let listing = |e: std::io::Error| format!("listing {} failed: {e}", from.display());
    for entry in fs::read_dir(from).map_err(listing)? {
        let entry = entry.map_err(listing)?;
        let kind = entry.file_type().map_err(listing)?;
        let source = entry.path();
        let inside = source.strip_prefix(root).unwrap_or(&source);
        let is_own_file =
            || fs::resolved(&source).is_ok_and(|real| real.starts_with(root) && real.holds_file());
        if kind.is_dir() && !passed_over(&entry.file_name().to_string_lossy()) {
            each(&source, inside, true)?;
            walk_own(root, &source, each, left_out)?;
        } else if kind.is_file() || kind.is_symlink() && is_own_file() {
            each(&source, inside, false)?;
        } else {
            left_out.push(inside.display().to_string());
        }
    }
    Ok(())
}

/// `why` a new package's folder could not be filled, after removing that folder, which was made
/// for it alone; a folder that cannot be removed is named too.
fn undone(folder: &Path, why: String) -> String {
    match fs::remove_dir_all(folder) {
        Ok(()) => why,
        Err(e) => format!(
            "{why}; removing the unfinished {} failed too: {e}",
            folder.display()
        ),
    }
}

fn new_folder(personal: &Path, key: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(personal)
        .map_err(|e| format!("making {} failed: {e}", personal.display()))?;
    let folder = personal.join(key);
    match fs::create_dir(&folder) {
        Ok(()) => Ok(folder),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Err(format!(
            "you already have a skill called {key}: choose another key"
        )),
        Err(e) => Err(format!("making {} failed: {e}", folder.display())),
    }
}

/// Copies every file and folder of `from` into the folder `to`, which is there.
///
/// # Errors
/// `from` holds a link, or a file cannot be read or written.
pub(crate) fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    let listing = |e: std::io::Error| format!("listing {} failed: {e}", from.display());
    for entry in fs::read_dir(from).map_err(listing)? {
        let entry = entry.map_err(listing)?;
        let kind = entry.file_type().map_err(listing)?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if kind.is_symlink() {
            return Err(format!(
                "{} is a link, and only files and folders are copied",
                source.display()
            ));
        }
        if kind.is_dir() {
            fs::create_dir(&target)
                .map_err(|e| format!("making {} failed: {e}", target.display()))?;
            copy_tree(&source, &target)?;
        } else {
            fs::copy(&source, &target).map_err(|e| {
                format!(
                    "copying {} to {} failed: {e}",
                    source.display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ns-skills-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("the folder is made");
        dir
    }

    fn package(dir: &Path, key: &str) {
        fs::create_dir_all(dir).expect("made");
        fs::write(
            dir.join(SKILL_FILE),
            format!("---\nname: {key}\ndescription: Does {key}.\nlicense: MIT\n---\nUse ref.md.\n"),
        )
        .expect("written");
    }

    #[test]
    fn a_library_is_looked_through_for_packages_and_a_missing_one_says_so() {
        let lib = folder("scan");
        package(&lib.join("skills/pdf"), "pdf");
        package(&lib.join("plugins/p/skills/docx"), "docx");
        package(&lib.join(".hidden/x"), "x");
        package(&lib.join("node_modules/y"), "y");
        fs::create_dir_all(lib.join("skills/broken")).expect("made");
        fs::write(lib.join("skills/broken").join(SKILL_FILE), "no header").expect("written");
        // A package's own folders are not looked into.
        package(&lib.join("skills/pdf/inner"), "inner");
        let found = scan(&lib).expect("it is read");
        let keys: Vec<Result<String, ()>> = found
            .iter()
            .map(|f| f.package.as_ref().map(|p| p.key.clone()).map_err(drop))
            .collect();
        assert_eq!(keys, [Ok("docx".to_owned()), Err(()), Ok("pdf".to_owned())]);
        assert_eq!(scan(&lib.join("gone")), Err(Unreadable::Missing));
        assert!(matches!(
            scan(&lib.join("skills/pdf/SKILL.md")),
            Err(Unreadable::Failed(_))
        ));
        let single = lib.join("skills/pdf");
        assert_eq!(scan(&single).map(|f| f.len()), Ok(1));
        let _ = fs::remove_dir_all(&lib);
    }

    #[test]
    fn a_copy_takes_every_file_leaves_the_library_alone_and_refuses_a_taken_key() {
        let root = folder("copy");
        let from = root.join("lib/pdf");
        package(&from, "pdf");
        fs::create_dir_all(from.join("scripts")).expect("made");
        fs::write(from.join("scripts/fill.py"), "print(1)\n").expect("written");
        let before = fs::read_to_string(from.join(SKILL_FILE)).expect("read");
        let personal = root.join("app/skills");
        let made = copy(&from, &personal, "my-pdf").expect("it is copied");
        assert_eq!(made, personal.join("my-pdf"));
        let copied = read(&made).expect("it reads");
        assert_eq!(
            (copied.key.as_str(), copied.other.as_slice()),
            ("my-pdf", ["license: MIT".to_owned()].as_slice())
        );
        assert_eq!(
            fs::read_to_string(made.join("scripts/fill.py")).expect("read"),
            "print(1)\n"
        );
        assert_eq!(
            fs::read_to_string(from.join(SKILL_FILE)).expect("read"),
            before
        );
        let again = copy(&from, &personal, "my-pdf").expect_err("the key is taken");
        assert!(
            again.contains("already have a skill called my-pdf"),
            "{again}"
        );
        assert!(create(&personal, &copied).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_package_is_found_and_a_link_to_another_folder_is_not_followed() {
        let root = folder("linked-packages");
        package(&root.join("store/pdf"), "pdf");
        let lib = root.join("lib");
        fs::create_dir_all(&lib).expect("made");
        std::os::unix::fs::symlink(root.join("store/pdf"), lib.join("pdf")).expect("linked");
        // Links back to a folder above would be walked for ever if they were followed.
        std::os::unix::fs::symlink(&root, lib.join("around")).expect("linked");
        let keys: Vec<String> = scan(&lib)
            .expect("it is read")
            .into_iter()
            .map(|f| f.package.expect("it reads").key)
            .collect();
        assert_eq!(keys, ["pdf"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_package_with_a_link_is_not_copied_and_leaves_nothing_behind() {
        let root = folder("link");
        let from = root.join("lib/linked");
        package(&from, "linked");
        std::os::unix::fs::symlink("/etc/hosts", from.join("hosts")).expect("linked");
        let personal = root.join("app/skills");
        let refused = copy(&from, &personal, "linked").expect_err("a link is refused");
        assert!(refused.contains("is a link"), "{refused}");
        assert!(!personal.join("linked").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
