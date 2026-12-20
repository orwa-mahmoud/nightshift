//! The copies an archive folder holds of a shift that is still live. A shift filed before its end
//! keeps its records, and works on: what was copied is an earlier state of the same record, not
//! another one. Each copy is noted with its digest as it was written, so a later filing puts the
//! record as it is now in its place, and still keeps a file somebody changed in the archive.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use nightshift_domain::retention::sha256_hex;

use crate::filing_links::place;

/// The digest of the file at `path`; `None` when it cannot be read.
fn digest(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|bytes| sha256_hex(&bytes))
}

/// The notes of one shift's copies.
#[derive(Debug, Clone, Default)]
pub struct Copies {
    /// Where they are kept; `None` in a layout with no place for them.
    file: Option<PathBuf>,
    /// The state folder, which every copy is named from.
    root: PathBuf,
    /// The digests each copy was ever written with: a write that was cut short left the one before.
    noted: BTreeMap<String, BTreeSet<String>>,
}

impl Copies {
    /// The notes kept in `file`, of copies below the state folder `root`.
    ///
    /// # Errors
    /// The notes are there and cannot be read.
    pub fn read(file: Option<PathBuf>, root: &Path) -> io::Result<Self> {
        let text = match file.as_ref().map(fs::read_to_string) {
            None => String::new(),
            Some(Err(e)) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Some(read) => read?,
        };
        let mut noted: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (digest, path) in text.lines().filter_map(|line| line.split_once('\t')) {
            noted
                .entry(path.to_owned())
                .or_default()
                .insert(digest.to_owned());
        }
        Ok(Self {
            file,
            root: root.to_path_buf(),
            noted,
        })
    }

    fn name(&self, path: &Path) -> Option<String> {
        path.strip_prefix(&self.root).ok().map(place)
    }

    /// Whether the file at `path` still is the copy Nightshift wrote there.
    #[must_use]
    pub fn holds(&self, path: &Path) -> bool {
        self.name(path)
            .and_then(|name| self.noted.get(&name))
            .is_some_and(|noted| digest(path).is_some_and(|now| noted.contains(&now)))
    }

    /// Note that `path` is written with `bytes`, before it is.
    ///
    /// # Errors
    /// The notes cannot be written.
    pub fn note(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let digest = sha256_hex(bytes);
        let (Some(file), Some(name)) = (&self.file, self.name(path)) else {
            return Ok(());
        };
        let all = self.noted.entry(name.clone()).or_default();
        if !all.insert(digest.clone()) {
            return Ok(());
        }
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)?
            .write_all(format!("{digest}\t{name}\n").as_bytes())
    }

    /// Every copy that is as it was written.
    #[must_use]
    pub fn standing(&self) -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = self.noted.keys().map(|name| self.root.join(name)).collect();
        all.retain(|path| self.holds(path));
        all
    }

    /// Note `paths` as they read now, after the filing that wrote them changed their links.
    ///
    /// # Errors
    /// One cannot be read, or the notes cannot be written.
    pub fn renew(&mut self, paths: &[PathBuf]) -> io::Result<()> {
        for path in paths {
            self.note(path, &fs::read(path)?)?;
        }
        Ok(())
    }
}
