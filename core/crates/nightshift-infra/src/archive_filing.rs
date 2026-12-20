//! Copying one shift's records into its archive folder, record by record: each copy is read back
//! before the live one leaves, two different records under one name never overwrite each other,
//! and what stays live is named with the reason.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::archive::evidence_folders;

use crate::archive::same;
use crate::archive_files::{dest_ok, page_stub};
use crate::receipt_ledger::{forget_sessions, refresh};
use crate::state_dir::is_plain_file;

/// A refusal that ends the filing: the exit status and the message.
pub type Fatal = (u8, String);

/// When a filed record leaves live storage once the shift has ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Leaves {
    /// Never: the record is copied and stays.
    Keep,
    /// When it was named to retire or its item is ticked.
    Closed,
    /// Always: the shift's own record.
    Own,
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

/// The state of one filing run.
pub struct Filing {
    /// The live receipts folder.
    pub src: PathBuf,
    /// The shift's archive folder.
    pub group: PathBuf,
    /// The receipts folder inside it.
    pub dest: PathBuf,
    /// The state folder.
    pub ns: PathBuf,
    /// Whether the shift has ended and is not armed, so filed records may leave.
    pub rotate: bool,
    /// Records named to retire.
    pub retire: Vec<String>,
    /// Receipt names of ticked items.
    pub ticked: Vec<String>,
    /// Names filed by this run, so a retire nothing filed is refused.
    pub filed: Vec<String>,
    /// Records left live, each with its reason.
    pub kept: Vec<String>,
    /// Records copied.
    pub copied: usize,
    /// Records removed from live storage.
    pub removed: usize,
    /// Whether a record of a finished run could not be filed, so its folder stays.
    pub blocked: bool,
    /// The names of hidden files that are records all the same, such as a plan's identity, which
    /// a finished shift's folder files with the rest.
    pub hidden_records: Vec<String>,
}

impl Filing {
    fn keep(&mut self, what: &str, why: &str) {
        self.kept.push(format!("{what} ({why})"));
    }

    fn ensure_dir(dir: &Path) -> Result<(), Fatal> {
        if fs::create_dir_all(dir).is_err() {
            return Err((
                2,
                format!("archive-receipts: cannot create {}", dir.display()),
            ));
        }
        if is_link(dir) {
            return Err((
                2,
                "archive-receipts: refuse to write through a symlink archive path".to_owned(),
            ));
        }
        Ok(())
    }

    /// Copy one record into `dir`, read it back, and retire the source as `leaves` says once the
    /// shift has ended. Returns whether the record now has a verified archived copy.
    ///
    /// # Errors
    /// A receipt's pending sessions could not be drawn, the folder could not be made, or the copy
    /// failed.
    pub fn file_one(&mut self, f: &Path, dir: &Path, leaves: Leaves) -> Result<bool, Fatal> {
        let base = name_of(f);
        let is_receipt = f.parent() == Some(self.src.as_path());
        if is_receipt && refresh(f).is_err() {
            return Err((
                2,
                format!("archive-receipts: receipt redraw failed: {base}"),
            ));
        }
        if base.is_empty() || (base.starts_with('.') && !self.hidden_records.contains(&base)) {
            return Ok(false);
        }
        Self::ensure_dir(dir)?;
        let to = dir.join(&base);
        if !dest_ok(&to) {
            self.keep(
                &base,
                "a link or a directory is in the way of its archived copy",
            );
            return Ok(false);
        }
        if !self.copy_to(f, &to, &base)? {
            return Ok(false);
        }
        self.filed.push(base.clone());
        if self.rotate && self.leaves_live(leaves, &base) {
            self.remove_live(f, &base, is_receipt);
        }
        Ok(true)
    }

    /// Whether the archived copy `to` of `f` holds the same record, copying it there first when
    /// absent; a mismatch keeps `base` live.
    ///
    /// # Errors
    /// The copy failed.
    fn copy_to(&mut self, f: &Path, to: &Path, base: &str) -> Result<bool, Fatal> {
        if to.exists() {
            if !same(f, to, Some((&self.group, &self.ns))) {
                self.keep(base, "a different record is already filed under that name");
                return Ok(false);
            }
            return Ok(true);
        }
        if fs::copy(f, to).is_err() {
            return Err((2, format!("archive-receipts: failed to copy {base}")));
        }
        self.copied += 1;
        if fs::read(f).ok() != fs::read(to).ok() {
            self.keep(base, "the archived copy does not match the source");
            return Ok(false);
        }
        Ok(true)
    }

    /// Whether a filed record `base` leaves live storage under `leaves`.
    fn leaves_live(&self, leaves: Leaves, base: &str) -> bool {
        match leaves {
            Leaves::Own => true,
            Leaves::Closed => {
                self.retire.iter().any(|r| r == base) || self.ticked.iter().any(|t| t == base)
            }
            Leaves::Keep => false,
        }
    }

    /// A filed record removed from live storage, a receipt's pending sessions with it.
    fn remove_live(&mut self, f: &Path, base: &str, is_receipt: bool) {
        if fs::remove_file(f).is_err() {
            self.keep(base, "could not be removed from live storage");
            return;
        }
        if is_receipt {
            if let Err(e) = forget_sessions(f) {
                eprintln!("archive-receipts: the sessions of {base} were not forgotten: {e}");
                return;
            }
        }
        self.removed += 1;
    }

    /// One folder of readings filed as one record under `name`: only when every record in it was,
    /// and removed from live storage only then.
    ///
    /// # Errors
    /// A record in it could not be copied.
    pub fn file_folder(&mut self, live: &Path, to: &Path, name: &str) -> Result<(), Fatal> {
        let mut whole = true;
        let mut entries: Vec<PathBuf> = fs::read_dir(live)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| !name_of(p).starts_with('.'))
            .collect();
        entries.sort();
        for f in entries {
            if is_plain_file(&f) {
                whole &= self.file_one(&f, to, Leaves::Keep)?;
            } else {
                whole = false;
            }
        }
        if !whole {
            self.keep(name, "not every record in it could be filed");
            return Ok(());
        }
        self.filed.push(name.to_owned());
        if !self.rotate {
            return Ok(());
        }
        self.remove_tree(live, name);
        Ok(())
    }

    fn remove_tree(&mut self, live: &Path, name: &str) {
        if fs::remove_dir_all(live).is_ok() && !live.exists() {
            self.removed += 1;
        } else {
            self.keep(name, "could not be removed from live storage");
        }
    }

    /// An item's evidence folder, filed beside its receipt file by file, and removed from live
    /// storage only once the receipt itself was and every file in it was filed.
    ///
    /// # Errors
    /// A file in it could not be copied.
    pub fn file_evidence(&mut self, live: &Path, to: &Path, receipt: &Path) -> Result<(), Fatal> {
        let name = format!("{}/", name_of(live));
        if is_link(live) {
            self.keep(&name, "a link, not a folder of evidence");
            return Ok(());
        }
        let mut whole = true;
        for rel in evidence_files(live) {
            let f = live.join(&rel);
            let sub = Path::new(&rel)
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(|| to.to_path_buf(), |p| to.join(p));
            if is_plain_file(&f) {
                whole &= self.file_one(&f, &sub, Leaves::Keep)?;
            } else {
                whole = false;
            }
        }
        if !whole {
            self.keep(&name, "not every file in it could be filed");
            return Ok(());
        }
        if !self.rotate || receipt.exists() {
            return Ok(());
        }
        self.remove_tree(live, &name);
        Ok(())
    }

    /// File one live receipt `f` with every evidence folder it owns: the folder named after it,
    /// then each folder beside it that a relative link in its filed copy points into. A folder
    /// named after another receipt still live is that receipt's.
    ///
    /// # Errors
    /// A copy failed.
    pub fn file_receipt(&mut self, f: &Path) -> Result<(), Fatal> {
        let dest = self.dest.clone();
        if !self.file_one(f, &dest, Leaves::Closed)? {
            return Ok(());
        }
        let base = name_of(f);
        let stem = base.strip_suffix(".md").unwrap_or(&base).to_owned();
        let filed_text = fs::read_to_string(dest.join(&base)).unwrap_or_default();
        let mut done: Vec<String> = Vec::new();
        for folder in std::iter::once(stem).chain(evidence_folders(&filed_text)) {
            if folder.is_empty()
                || folder.starts_with('.')
                || folder.contains(['/', '\\'])
                || done.contains(&folder)
            {
                continue;
            }
            let live = self.src.join(&folder);
            if !(live.is_dir() || is_link(&live)) {
                continue;
            }
            let owner = self.src.join(format!("{folder}.md"));
            if owner != f && (owner.exists() || is_link(&owner)) {
                continue;
            }
            done.push(folder.clone());
            self.file_evidence(&live, &dest.join(&folder), f)?;
        }
        Ok(())
    }

    /// Copy what is left in a finished run into the archive at the path it has live. The snag log
    /// and a parking lot with entries stay for the pass that files every remaining entry; a
    /// receipts index is a view and goes; a stub already filed goes.
    ///
    /// # Errors
    /// A copy failed.
    pub fn file_finished_shift(
        &mut self,
        run_dir: &Path,
        snag: Option<&Path>,
        park: Option<&Path>,
    ) -> Result<(), Fatal> {
        for f in ordinary_files(run_dir, &self.hidden_records) {
            if !is_plain_file(&f) {
                continue;
            }
            let has_entries = || {
                fs::read_to_string(&f)
                    .unwrap_or_default()
                    .lines()
                    .any(|l| l.starts_with("- "))
            };
            if snag == Some(f.as_path()) || (park == Some(f.as_path()) && has_entries()) {
                continue;
            }
            let Ok(rel) = f.strip_prefix(&self.ns).map(|r| {
                PathBuf::from(nightshift_domain::layout::filed_rel(
                    &r.to_string_lossy().replace('\\', "/"),
                ))
            }) else {
                continue;
            };
            if rel.ends_with("receipts/README.md") && rel.components().count() > 2 {
                drop_file(&f);
                continue;
            }
            if self.group.join(&rel).exists() && page_stub(&f) {
                drop_file(&f);
                continue;
            }
            let dir = rel
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(|| self.group.clone(), |p| self.group.join(p));
            self.file_one(&f, &dir, Leaves::Own)?;
            if f.exists() {
                self.blocked = true;
            }
        }
        Ok(())
    }

    /// Drop a finished run's stubs, hidden and staging files and links, and remove the folder.
    /// A real file that could not be filed keeps it. Returns the line that reports the folder
    /// filed, when it is gone.
    pub fn clear_finished_shift(&mut self, run_dir: &Path) -> Option<String> {
        if self.blocked {
            return None;
        }
        let shown = |p: &Path| {
            p.strip_prefix(&self.ns)
                .map_or_default(|r| r.display().to_string())
        };
        for f in ordinary_files(run_dir, &self.hidden_records) {
            if page_stub(&f) {
                drop_file(&f);
                continue;
            }
            let what = shown(&f);
            self.keep(&what, "left in the shift's folder");
            return None;
        }
        sweep(run_dir);
        if run_dir.exists() {
            let what = shown(run_dir);
            self.keep(&what, "could not be removed from live storage");
            None
        } else {
            Some(format!(
                "archive-receipts: filed the shift's folder {}",
                shown(run_dir)
            ))
        }
    }
}

fn drop_file(f: &Path) {
    if let Err(e) = fs::remove_file(f) {
        eprintln!("archive-receipts: could not remove {}: {e}", f.display());
    }
}

fn hidden_or_staging(name: &str) -> bool {
    name.starts_with('.') || name.contains(".tmp.")
}

/// A run's ordinary files, in path order: hidden files and folders, and `*.tmp.*` staging, are
/// not records, except a hidden file `records` names.
fn ordinary_files(run_dir: &Path, records: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![run_dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            let p = e.path();
            let name = name_of(&p);
            if hidden_or_staging(&name) && !records.contains(&name) {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(p),
                Ok(t) if t.is_file() => out.push(p),
                _ => {}
            }
        }
    }
    out.sort();
    out
}

/// Remove hidden and staging entries and links under `dir`, then every folder left empty,
/// deepest first.
fn sweep(dir: &Path) {
    let mut folders = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        folders.push(d.clone());
        for e in fs::read_dir(&d)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            let p = e.path();
            let link = e.file_type().is_ok_and(|t| t.is_symlink());
            if link || hidden_or_staging(&name_of(&p)) {
                remove_entry(&p, link);
            } else if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(p);
            }
        }
    }
    remove_empty(folders);
}

/// Every folder of `folders` that is empty removed, deepest first.
fn remove_empty(mut folders: Vec<PathBuf>) {
    folders.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
    for f in folders {
        // A folder that still holds a record stays; the caller names it.
        if fs::read_dir(&f).is_ok_and(|mut e| e.next().is_none()) {
            if let Err(e) = fs::remove_dir(&f) {
                eprintln!("archive-receipts: could not remove {}: {e}", f.display());
            }
        }
    }
}

/// One swept entry removed, a folder with all it holds; a failure is reported and the sweep goes
/// on.
fn remove_entry(p: &Path, link: bool) {
    let gone = if !link && p.is_dir() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    };
    if let Err(e) = gone {
        eprintln!("archive-receipts: could not remove {}: {e}", p.display());
    }
}

/// Every file under an evidence folder, relative to it, in byte order; nothing under a hidden
/// name, and links listed so the caller can refuse them.
fn evidence_files(live: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![(live.to_path_buf(), String::new())];
    while let Some((d, rel)) = stack.pop() {
        for e in fs::read_dir(&d)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let r = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push((e.path(), r));
            } else {
                out.push(r);
            }
        }
    }
    out.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    out
}
