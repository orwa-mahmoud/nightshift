//! Fresh item and decision ids: a letter then three letters or digits that no list, archive or
//! receipt already uses, so an id means one thing for as long as the history is kept.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::BuildHasher as _;
use std::path::Path;

use nightshift_domain::punch::id_from_bytes;

use crate::site::Site;
use crate::state_dir::files_below;

/// Eight bytes from the operating system's random source, through a freshly keyed hasher: the one
/// source every id, tag and shift id is drawn from.
#[must_use]
pub fn random_u64() -> u64 {
    RandomState::new().hash_one(std::process::id())
}

/// `n` bytes from the operating system's secure random source, for a secret a person or a process
/// proves itself with.
///
/// # Errors
/// The system's random source cannot be read.
pub fn secret(n: usize) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0_u8; n];
    getrandom::fill(&mut bytes)
        .map_err(|e| format!("the system's random source cannot be read: {e}"))?;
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

fn mentions(dir: &Path, needle: &[u8], id: &str) -> bool {
    let exact = format!("{id}.md");
    let (head, tail) = (format!("{id}-"), format!("-{id}.md"));
    files_below(dir).any(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let md = Path::new(&name).extension().is_some_and(|e| e == "md");
        name == exact
            || (name.starts_with(&head) && md)
            || name.ends_with(&tail)
            || holds(&entry.path(), needle)
    })
}

/// Whether the file at `path` holds `needle`.
fn holds(path: &Path, needle: &[u8]) -> bool {
    fs::read(path).is_ok_and(|bytes| bytes.windows(needle.len()).any(|w| w == needle))
}

/// Whether an id is taken: listed in `taken`, carried by an archived list or a receipt, or
/// naming a receipt file.
#[must_use]
pub fn used(site: &Site, id: &str, taken: &[String]) -> bool {
    if taken.iter().any(|t| t == id) {
        return true;
    }
    let needle = format!("id: {id} ");
    ["archive", "receipts"]
        .iter()
        .filter_map(|key| site.path(key))
        .any(|dir| mentions(&dir, needle.as_bytes(), id))
}

/// A fresh id, or `None` after 64 tries.
#[must_use]
pub fn fresh(site: &Site, taken: &[String]) -> Option<String> {
    (0..64)
        .map(|_| id_from_bytes(random_bytes()))
        .find(|id| !used(site, id, taken))
}

/// Whether any file under `dir` holds `needle`.
#[must_use]
pub fn found_under(dir: &Path, needle: &str) -> bool {
    files_below(dir).any(|entry| holds(&entry.path(), needle.as_bytes()))
}

/// A fresh shift id: sixteen hex digits no filed shift mentions, or `None` after 8 tries.
#[must_use]
pub fn shift_id(site: &Site) -> Option<String> {
    let archive = site.path("archive").filter(|a| a.is_dir());
    (0..8)
        .map(|_| format!("{:016x}", RandomState::new().hash_one(std::process::id())))
        .find(|id| archive.as_deref().is_none_or(|a| !found_under(a, id)))
}
