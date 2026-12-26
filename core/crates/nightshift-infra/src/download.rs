//! Download a published file with `curl`, for an installer that checks it against its SHA-256.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Stands for the version in a release's address.
pub const VERSION_SLOT: &str = "{version}";
const CONNECT_SECONDS: &str = "10";
const DOWNLOAD_SECONDS: &str = "300";
const CURL_TIMEOUT: Duration = Duration::from_secs(310);
const CURL_SAID: usize = 64 * 1024;

/// The address release `version` is published at: `source`, or the mirror `env` names in its place.
#[must_use]
pub fn release_address(env: &str, source: &str, version: &str) -> String {
    std::env::var(env)
        .ok()
        .filter(|mirror| !mirror.is_empty())
        .unwrap_or_else(|| source.to_owned())
        .replace(VERSION_SLOT, version)
}

/// Download `url` to the file `to`.
///
/// # Errors
/// `curl` cannot start, or the download fails or does not finish in time.
pub fn file(url: &str, to: &Path) -> Result<(), String> {
    let mut curl = Command::new("curl");
    curl.args(["-fsSL", "--connect-timeout", CONNECT_SECONDS])
        .args(["--max-time", DOWNLOAD_SECONDS, "-o"])
        .arg(to)
        .arg(url);
    let done = crate::process::run_bounded(curl, CURL_TIMEOUT, CURL_SAID)
        .map_err(|e| format!("curl could not start, so {url} was not downloaded: {e}"))?;
    if done.code == Some(0) {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr).trim().to_owned();
    Err(if done.timed_out {
        format!("could not download {url}: it did not finish in time")
    } else {
        format!("could not download {url}: {said}")
    })
}
