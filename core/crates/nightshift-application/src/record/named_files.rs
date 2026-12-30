//! A folder of records, one Markdown file each, named by the record's title and an id no other
//! record has: decisions, and drafts.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::decision::file_id;
use nightshift_domain::naming::short_name;
use nightshift_domain::record;

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::ids;

/// How many names are tried before a new record is given up.
const NAME_TRIES: u8 = 8;

/// The names for the new records of one folder, whose files and history are read once for all of
/// them.
pub struct Names {
    dir: PathBuf,
    taken: Vec<String>,
    /// Fresh ids no record was given yet.
    spare: Vec<String>,
    /// How many ids are looked for at a time.
    several: usize,
}

impl Names {
    /// The names for about `several` new records in `dir`. The caller holds the site lock for as
    /// long as it uses them.
    #[must_use]
    pub fn of(dir: &Path, several: usize) -> Self {
        Self {
            dir: dir.to_path_buf(),
            taken: taken(dir),
            spare: Vec::new(),
            several: several.max(1),
        }
    }

    fn id(&mut self, site: &Site) -> Option<String> {
        if self.spare.is_empty() {
            self.spare = ids::several_fresh(site, &self.taken, self.several);
        }
        let id = self.spare.pop().or_else(|| ids::fresh(site, &self.taken))?;
        self.taken.push(id.clone());
        Some(id)
    }

    /// A path for a new record titled `heading`, named by the title's slug and a fresh id.
    ///
    /// # Errors
    /// No id or no name was free.
    pub fn new_file(&mut self, site: &Site, heading: &str) -> Result<PathBuf, String> {
        for _ in 0..NAME_TRIES {
            let id = self.id(site).ok_or("no fresh id")?;
            let dest = self.dir.join(file_name(heading, &id));
            if !dest.is_named() {
                return Ok(dest);
            }
        }
        Err("no free file name".to_owned())
    }
}

/// The records of `dir`, in name order; a folder that is not there holds none.
#[must_use]
pub fn files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> =
        fs::read_dir(dir).map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    files.retain(|f| f.extension().is_some_and(|e| e == "md") && is_plain_file(f));
    files.sort();
    files
}

/// The ids the records of `dir` have.
fn taken(dir: &Path) -> Vec<String> {
    files(dir)
        .iter()
        .filter_map(|f| {
            let text = fs::read_to_string(f).ok()?;
            let id = record::get(&text, "id");
            if id.is_empty() {
                file_id(&f.file_name()?.to_string_lossy())
            } else {
                Some(id)
            }
        })
        .collect()
}

/// The name of the file of the record titled `heading` whose id is `id`: the title's slug, then the
/// id, or the id alone for a title that gives no slug.
#[must_use]
pub fn file_name(heading: &str, id: &str) -> String {
    let slug = short_name(heading);
    if slug.is_empty() {
        format!("{id}.md")
    } else {
        format!("{slug}-{id}.md")
    }
}

/// A path in `dir` for a new record titled `heading`, named by the title's slug and a fresh id.
/// The caller holds the site lock.
///
/// # Errors
/// No id or no name was free.
pub fn new_file(site: &Site, dir: &Path, heading: &str) -> Result<PathBuf, String> {
    Names::of(dir, 1).new_file(site, heading)
}
