//! The key of an entry: its path below the catalog folder, and what a segment may be.

use std::cmp::Ordering;

use super::{GENERAL, GROUP};

/// Whether one segment of a key is well formed: lowercase letters, digits and single inner
/// hyphens, and not a name the tree keeps for itself.
#[must_use]
pub fn segment_valid(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !segment.starts_with('-')
        && !segment.ends_with('-')
        && !segment.contains("--")
        && segment != GENERAL
        && !is_group_name(segment)
}

/// Whether a file name, without `.md`, is the one that names a folder's group, in any case.
#[must_use]
pub fn is_group_name(stem: &str) -> bool {
    stem.eq_ignore_ascii_case(GROUP)
}

/// Whether a key can name an entry: well-formed segments joined by `/`.
#[must_use]
pub fn key_valid(key: &str) -> bool {
    key.split('/').all(segment_valid)
}

/// Keys in tree order: segment by segment, so a folder's entries follow it and stay together.
#[must_use]
pub fn key_order(a: &str, b: &str) -> Ordering {
    a.split('/').cmp(b.split('/'))
}

/// The last segment of a key.
#[must_use]
pub fn leaf(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
}

/// The key of the folder above `key`; `None` at the top level.
#[must_use]
pub fn parent(key: &str) -> Option<&str> {
    key.rsplit_once('/').map(|(above, _)| above)
}

/// What a catalog holds for a key someone names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Located {
    /// The key in force.
    Key(String),
    /// Several keys end with the name, so none is chosen.
    Among(Vec<String>),
    Missing,
}

/// The key `wanted` names among `keys`: itself, else the one key whose last segments it spells,
/// so `php/laravel` names `languages/php/laravel` and a top-level entry answers to its own name
/// before a deeper one does.
#[must_use]
pub fn locate(keys: &[&str], wanted: &str) -> Located {
    if keys.contains(&wanted) {
        return Located::Key(wanted.to_owned());
    }
    let tail = format!("/{wanted}");
    let mut ending: Vec<String> = keys
        .iter()
        .filter(|k| k.ends_with(&tail))
        .map(|k| (*k).to_owned())
        .collect();
    ending.sort_by(|a, b| key_order(a, b));
    ending.dedup();
    match ending.len() {
        0 => Located::Missing,
        1 => Located::Key(ending.remove(0)),
        _ => Located::Among(ending),
    }
}

/// The key `wanted` names, else the nearest one above it: `php/laravel` falls back to `php`
/// where the catalog holds no `laravel` under it. A name several keys share stops the walk.
#[must_use]
pub fn nearest(keys: &[&str], wanted: &str) -> Located {
    let mut at = wanted;
    loop {
        match locate(keys, at) {
            Located::Missing => match parent(at) {
                Some(above) => at = above,
                None => return Located::Missing,
            },
            found => return found,
        }
    }
}

/// A title as a key segment would spell it: lowercase letters and digits, everything else one
/// hyphen.
#[must_use]
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}
