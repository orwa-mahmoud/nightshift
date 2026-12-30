//! Review records on disk: each item's `review.md` in its receipt's own folder, and what a shift
//! is told about the comments that wait for it.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::punch;
use nightshift_domain::review::{self, Comment, Review};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;

/// The review record's file name inside a receipt's folder.
pub const FILE: &str = "review.md";
/// Where a shift notes the comments it was already told about.
const TOLD: &str = "reviews-told";

/// The review record of the item whose receipt is `base`, in the site's shift.
#[must_use]
pub fn file(site: &Site, base: &str) -> PathBuf {
    crate::receipt::receipts::dir(site).join(base).join(FILE)
}

/// The record a file holds; an empty one for a file that is not there.
///
/// # Errors
/// The file is there and cannot be read as text.
pub fn read(file: &Path) -> std::io::Result<Review> {
    crate::system::write::text_to_change(file).map(|text| review::parse(&text))
}

/// The record a file holds, to show: an empty one for a file that is not there or cannot be read.
#[must_use]
pub fn load(file: &Path) -> Review {
    if !is_plain_file(file) {
        return Review::default();
    }
    read(file).unwrap_or_else(|e| {
        eprintln!(
            "nightshift: the review {} cannot be read: {e}",
            file.display()
        );
        Review::default()
    })
}

/// Write the record under the item's label.
///
/// # Errors
/// The folder cannot be made or the file written.
pub fn save(file: &Path, label: &str, record: &Review) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    crate::system::write::replace(file, &review::render(label, record))
}

/// One comment that waits for the agent, with where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub run: String,
    pub label: String,
    pub item: String,
    pub comment: Comment,
}

/// Whether an item of the site's shift has a review record.
fn is_reviewed(site: &Site) -> bool {
    fs::read_dir(crate::receipt::receipts::dir(site)).is_ok_and(|entries| {
        entries
            .filter_map(Result::ok)
            .any(|entry| is_plain_file(&entry.path().join(FILE)))
    })
}

/// Every comment of the workspace's shifts that still waits for the agent: the questions and
/// requests with no reply, on any shift's receipts, since a finished shift's are for the next shift.
#[must_use]
pub fn waiting(site: &Site) -> Vec<Waiting> {
    let mut out = Vec::new();
    for run in site.planned_shifts() {
        let of_run = site.for_shift(&run);
        if !is_reviewed(&of_run) {
            continue;
        }
        let Some(text) = of_run
            .path("punch-list")
            .and_then(|p| crate::shift::punch_file::read(&p).ok())
        else {
            continue;
        };
        for item in punch::items(&text) {
            if item.id.is_empty() {
                continue;
            }
            let base = crate::receipt::receipts::base(&of_run, &item.label, Some(&item.id));
            for comment in load(&file(&of_run, &base)).comments {
                if comment.open() {
                    out.push(Waiting {
                        run: run.clone(),
                        label: item.label.clone(),
                        item: item.id.clone(),
                        comment,
                    });
                }
            }
        }
    }
    out
}

/// What the shift is told about the comments that wait for it, each one once for this shift. The
/// note of what was told sits with the shift's own runtime files.
#[must_use]
pub fn notice(site: &Site) -> String {
    let Some(told_file) = site
        .path("armed")
        .and_then(|armed| armed.parent().map(|dir| dir.join(TOLD)))
    else {
        return String::new();
    };
    let told = fs::read_to_string(&told_file).unwrap_or_default();
    let fresh: Vec<Waiting> = waiting(site)
        .into_iter()
        .filter(|w| !told.lines().any(|id| id == w.comment.id))
        .collect();
    if fresh.is_empty() {
        return String::new();
    }
    let mut next = told;
    for w in &fresh {
        next.push_str(&w.comment.id);
        next.push('\n');
    }
    if let Err(e) = crate::system::write::replace(&told_file, &next) {
        // Said again at the next pulse rather than said and not noted.
        eprintln!(
            "nightshift: the comments told to the shift were not noted in {}: {e}",
            told_file.display()
        );
    }
    fresh
        .iter()
        .map(|w| review::notice(&w.run, &w.label, &w.item, &w.comment))
        .collect::<Vec<_>>()
        .join("\n")
}
