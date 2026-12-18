//! A punch list on disk: its text, and its boxes counted the way the gate counts it.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use nightshift_domain::punch;

use crate::site::Site;

/// The boxes in `state` (`' '` open, `'x'` ticked, `'-'` stopped) under the file's `## Items`
/// heading: zero for a file that is not there, `None` for one that cannot be read. A count that
/// failed is never zero.
#[must_use]
pub fn count(path: &Path, state: char) -> Option<usize> {
    match fs::read_to_string(path) {
        Ok(text) => Some(punch::count_boxes(&text, state)),
        Err(e) if e.kind() == ErrorKind::NotFound => Some(0),
        Err(_) => None,
    }
}

/// The site's punch list as text; empty when the site has none or it cannot be read.
#[must_use]
pub fn text(site: &Site) -> String {
    site.path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default()
}
