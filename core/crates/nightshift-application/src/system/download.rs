//! Fetching what is published, for an installer that checks it against its SHA-256.

use std::path::Path;

use super::{env, ports};

/// Where a release's address holds its version.
pub const VERSION_SLOT: &str = "{version}";

/// The address of the release `version`: `source`, or the mirror the variable `env` names.
#[must_use]
pub fn release_address(env: &str, source: &str, version: &str) -> String {
    env::var(env)
        .ok()
        .filter(|mirror| !mirror.is_empty())
        .unwrap_or_else(|| source.to_owned())
        .replace(VERSION_SLOT, version)
}

/// Download `url` to the file `to`.
///
/// # Errors
/// It could not be downloaded, in words for the person who asked.
pub fn file(url: &str, to: &Path) -> Result<(), String> {
    ports().network.download(url, to)
}
