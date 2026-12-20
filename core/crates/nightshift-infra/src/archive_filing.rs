//! Copying one shift's records into its archive folder, record by record: each copy is read back
//! before the live one leaves, two different records under one name never overwrite each other,
//! and what stays live is named with the reason.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::archive::evidence_folders;

use crate::archive::{relocate, same};
use crate::archive_files::dest_ok;
use crate::receipt_ledger::{forget_sessions, refresh};
use crate::revise::{revise, Revised};
use crate::shift_folder::one_page;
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
        if base.is_empty() || base.starts_with('.') {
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
        // What is filed is what is read here: the live one leaves only while it still reads so.
        let Ok(seen) = fs::read(f) else {
            return Err((2, format!("archive-receipts: failed to read {base}")));
        };
        if !self.copy_to(f, &to, &base)? {
            return Ok(false);
        }
        self.filed.push(base.clone());
        if self.rotate && self.leaves_live(leaves, &base) {
            self.remove_live(f, &seen, &base, is_receipt);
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
            if !same(f, to, Some((&self.group, &self.ns))) && !self.brought_up_to_date(f, to)? {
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

    /// Whether the filed copy `to` differs from `f` only in what the runtime writes into it: it then
    /// holds what the runtime wrote last.
    ///
    /// # Errors
    /// The filed copy was not written.
    fn brought_up_to_date(&self, f: &Path, to: &Path) -> Result<bool, Fatal> {
        let (Some(live), Ok(filed)) = (
            relocate(f, to, &self.group, &self.ns),
            fs::read_to_string(to),
        ) else {
            return Ok(false);
        };
        let Some(page) = one_page(&live, &filed) else {
            return Ok(false);
        };
        crate::write::replace(to, page).map_err(|e| {
            (
                2,
                format!("archive-receipts: {} was not written: {e}", to.display()),
            )
        })?;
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

    /// A filed record that read `seen` removed from live storage, a receipt's pending sessions with
    /// it.
    fn remove_live(&mut self, f: &Path, seen: &[u8], base: &str, is_receipt: bool) {
        match revise(f, seen, None) {
            Ok(Revised::Done) if fs::symlink_metadata(f).is_err() => {}
            Ok(_) => return self.keep(base, "it changed while it was filed"),
            Err(_) => return self.keep(base, "could not be removed from live storage"),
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
