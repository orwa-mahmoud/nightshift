//! Fresh item and decision ids: a letter then three letters or digits that no list, archive or
//! receipt already uses, so an id means one thing for as long as the history is kept.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::HashSet;
use std::path::Path;

use nightshift_domain::punch::id_from_bytes;

use crate::project::site::Site;
use crate::project::state_dir::files_below;
use crate::system;

/// Eight bytes from the operating system's random source, through a freshly keyed hasher: the one
/// source every id, tag and shift id is drawn from.
#[must_use]
pub fn random_u64() -> u64 {
    system::random::number()
}

/// `n` bytes from the operating system's secure random source, for a secret a person or a process
/// proves itself with.
///
/// # Errors
/// The system's random source cannot be read.
pub fn secret(n: usize) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0_u8; n];
    system::random::secret(&mut bytes)?;
    Ok(bytes)
}

/// The digits of lowercase hexadecimal.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// A random version 4 UUID, `xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`, from the system's secure source.
///
/// # Errors
/// The system's random source cannot be read.
pub fn uuid() -> Result<String, String> {
    let mut b = secret(16)?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b
        .iter()
        .flat_map(|x| {
            [
                HEX_DIGITS[usize::from(x >> 4)],
                HEX_DIGITS[usize::from(x & 0x0f)],
            ]
        })
        .map(char::from)
        .collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    ))
}

/// `digits` random lowercase hex digits, at most sixteen.
#[must_use]
pub fn random_hex(digits: usize) -> String {
    format!("{:016x}", random_u64())
        .chars()
        .take(digits)
        .collect()
}

/// A random record id: a letter and three letters or digits, taken by no record yet checked.
#[must_use]
pub fn random_id() -> String {
    id_from_bytes(random_bytes())
}

fn random_bytes() -> [u8; 4] {
    let b = random_u64().to_le_bytes();
    [b[0], b[1], b[2], b[3]]
}

/// Takes out of `ids` those that a file under `dir` is named by, or says as `id: x `.
fn drop_mentioned(dir: &Path, ids: &mut HashSet<String>) {
    for entry in files_below(dir) {
        if ids.is_empty() {
            return;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix(".md") {
            ids.remove(stem);
            ids.remove(stem.split('-').next().unwrap_or(stem));
            ids.remove(stem.rsplit('-').next().unwrap_or(stem));
        }
        let Ok(bytes) = fs::read(entry.path()) else {
            continue;
        };
        for at in (0..bytes.len()).filter(|at| bytes[*at..].starts_with(SAID)) {
            let said = &bytes[at + SAID.len()..];
            let end = said.iter().position(|b| *b == b' ').unwrap_or(0);
            if let Ok(id) = std::str::from_utf8(&said[..end]) {
                ids.remove(id);
            }
        }
    }
}

/// What stands before an id in a record.
const SAID: &[u8] = b"id: ";

/// Whether the file at `path` holds `needle`.
fn holds(path: &Path, needle: &[u8]) -> bool {
    fs::read(path).is_ok_and(|bytes| bytes.windows(needle.len()).any(|w| w == needle))
}

/// The ids of `ids` that nothing holds yet: neither `taken`, nor an archived list or a receipt, by
/// its words or its file's name. The history is read once for all of them.
fn unused(site: &Site, mut ids: HashSet<String>, taken: &[String]) -> HashSet<String> {
    for id in taken {
        ids.remove(id);
    }
    for dir in ["archive", "receipts"]
        .iter()
        .filter_map(|key| site.path(key))
    {
        drop_mentioned(&dir, &mut ids);
    }
    ids
}

/// A fresh id, or `None` after 64 tries.
#[must_use]
pub fn fresh(site: &Site, taken: &[String]) -> Option<String> {
    (0..64).find_map(|_| several_fresh(site, taken, 1).pop())
}

/// Up to `count` fresh ids, each a different one; fewer when some that were drawn are taken.
#[must_use]
pub fn several_fresh(site: &Site, taken: &[String], count: usize) -> Vec<String> {
    let drawn = (0..count).map(|_| random_id()).collect();
    unused(site, drawn, taken).into_iter().collect()
}

/// Whether any file under `dir` holds `needle`.
#[must_use]
pub fn found_under(dir: &Path, needle: &str) -> bool {
    files_below(dir).any(|entry| holds(&entry.path(), needle.as_bytes()))
}

/// A fresh shift id: sixteen hex digits no filed shift mentions, or `None` after 8 tries.
#[must_use]
pub fn shift_id(site: &Site) -> Option<String> {
    let archive = site.path("archive").filter(|a| a.holds_folder());
    (0..8)
        .map(|_| random_hex(16))
        .find(|id| archive.as_deref().is_none_or(|a| !found_under(a, id)))
}
