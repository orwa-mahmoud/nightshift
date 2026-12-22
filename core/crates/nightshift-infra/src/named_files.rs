//! A folder of records, one Markdown file each, named by the record's title and an id no other
//! record has: decisions, and drafts.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::decision::file_id;
use nightshift_domain::naming::short_name;
use nightshift_domain::record;

use crate::ids;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// How many names are tried before a new record is given up.
const NAME_TRIES: u8 = 8;

/// The records of `dir`, in name order; a folder that is not there holds none.
#[must_use]
pub fn files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> =
        fs::read_dir(dir).map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    files.retain(|f| f.extension().is_some_and(|e| e == "md") && is_plain_file(f));
    files.sort();
    files
}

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

/// A path in `dir` for a new record titled `heading`, named by the title's slug and a fresh id.
/// The caller holds the site lock.
///
/// # Errors
/// No id or no name was free.
pub fn new_file(site: &Site, dir: &Path, heading: &str) -> Result<PathBuf, String> {
    let mut taken = taken(dir);
    for _ in 0..NAME_TRIES {
        let id = ids::fresh(site, &taken).ok_or("no fresh id")?;
        taken.push(id.clone());
        let s = short_name(heading);
        let base = if s.is_empty() {
            format!("{id}.md")
        } else {
            format!("{s}-{id}.md")
        };
        let dest = dir.join(base);
        if fs::symlink_metadata(&dest).is_err() {
            return Ok(dest);
        }
    }
    Err("no free file name".to_owned())
}
