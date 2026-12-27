//! The page of one review of an item: who reviews, which revisions, and what was found. It sits
//! beside the item's receipt, outside the checkout that is read, and each review has its own.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use nightshift_domain::reading::Read;
use nightshift_domain::review_page::{self, Page, FINDINGS};

use crate::site::Site;

/// The folder inside a receipt's folder that holds the pages of its item's reviews.
pub const FOLDER: &str = "reviews";
/// What a page's name opens with, before its number.
const PAGE: &str = "review-";

/// The page of review `number` of the item whose receipt is `base`.
#[must_use]
pub fn file(site: &Site, base: &str, number: u32) -> PathBuf {
    crate::receipts::dir(site)
        .join(base)
        .join(FOLDER)
        .join(format!("{PAGE}{number}.md"))
}

/// Write the page of a review that starts now. One already there, of a review that goes on, stays
/// as it is.
///
/// # Errors
/// The page could not be written.
pub fn open(
    site: &Site,
    (base, label): (&str, &str),
    number: u32,
    reviewer: &str,
    reads: &[Read],
) -> std::io::Result<PathBuf> {
    let page = file(site, base, number);
    if fs::symlink_metadata(&page).is_ok() {
        return Ok(page);
    }
    if let Some(dir) = page.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut text = format!("# Review {number}: {label}\n\n- Reviewer: {reviewer}\n");
    for r in reads {
        let place = if r.repository.is_empty() {
            "Reads"
        } else {
            r.repository.as_str()
        };
        let branch = if r.branch.is_empty() {
            String::new()
        } else {
            format!(", branch {}", r.branch)
        };
        put!(
            text,
            "- {place}: the work of {}, commit {}{branch}\n",
            r.owner,
            r.revision.short()
        );
    }
    put!(text, "\n{FINDINGS}\n");
    crate::write::replace(&page, &text)?;
    Ok(page)
}

/// The pages of the reviews of the item whose receipt is `base`, oldest first.
#[must_use]
pub fn pages(site: &Site, base: &str) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir(crate::receipts::dir(site).join(base).join(FOLDER))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|page| number(page).is_some())
        .collect();
    all.sort_by_key(|page| number(page));
    all
}

/// What the page of review `number` says; nothing when there is none.
#[must_use]
pub fn page(site: &Site, base: &str, number: u32) -> Page {
    let file = file(site, base, number);
    if !crate::state_dir::is_plain_file(&file) {
        return Page::default();
    }
    fs::read_to_string(file).map_or_default(|text| review_page::parse(&text))
}

/// Rewrite the page of review `number` as `change` says, unless that answers `None`. The caller
/// holds the site lock.
///
/// # Errors
/// There is no such page, or it could not be read or written.
pub fn edit<T>(
    site: &Site,
    base: &str,
    number: u32,
    change: impl FnOnce(&str) -> Option<(String, T)>,
) -> std::io::Result<Option<T>> {
    let file = file(site, base, number);
    let text = fs::read_to_string(&file)?;
    let Some((next, answer)) = change(&text) else {
        return Ok(None);
    };
    crate::write::replace(&file, &next)?;
    Ok(Some(answer))
}

/// The number of a review's page, from its file name.
#[must_use]
pub fn number(page: &std::path::Path) -> Option<u32> {
    let name = page.file_stem()?.to_string_lossy().into_owned();
    name.strip_prefix(PAGE)?.parse().ok()
}
