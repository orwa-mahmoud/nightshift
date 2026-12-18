//! Download a release of the app's screens for the plugin's installer, which checks the archive
//! against its SHA-256 and unpacks it into the store. The plugin itself downloads nothing.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use nightshift_domain::screens::Version;

/// Where a release publishes its screens, and the screens the plugin copy names.
const RELEASE_FILE: &str = "runtime/ui-release.tsv";
/// Replaces the release address, `{version}` included, for a mirror.
const MIRROR_ENV: &str = "NIGHTSHIFT_UI_MIRROR";
const VERSION_SLOT: &str = "{version}";
const CONNECT_SECONDS: &str = "10";
const DOWNLOAD_SECONDS: &str = "300";
const CURL_TIMEOUT: Duration = Duration::from_secs(310);
const CURL_SAID: usize = 64 * 1024;

/// Refuse text that is not a release version before it names a file or an address.
///
/// # Errors
/// `version` is not a version.
pub fn check_version(version: &str) -> Result<(), String> {
    if Version::parse(version).is_some() {
        Ok(())
    } else {
        Err(format!(
            "{version} is not a version; name one as the release does, for example 1.4.0"
        ))
    }
}

/// The screens the plugin at `root` names, with the SHA-256 it pins for their archive.
///
/// # Errors
/// The copy names no screens, or no SHA-256 for them.
pub fn named(root: &Path) -> Result<(String, String), String> {
    Ok((
        crate::updates::row(root, RELEASE_FILE, "version")?,
        crate::updates::row(root, RELEASE_FILE, "sha256")?,
    ))
}

/// Download release `version`'s archive into `into`, with its SHA-256 beside it: `pinned` when the
/// plugin copy pins one, otherwise the one the release publishes. The archive's path.
///
/// # Errors
/// `version` is not a version, the copy names no release address, or a download fails.
pub fn download(
    root: &Path,
    version: &str,
    pinned: Option<&str>,
    into: &Path,
) -> Result<PathBuf, String> {
    check_version(version)?;
    let base = match std::env::var(MIRROR_ENV) {
        Ok(mirror) if !mirror.is_empty() => mirror,
        _ => crate::updates::row(root, RELEASE_FILE, "source")?,
    };
    let name = crate::updates::row(root, RELEASE_FILE, "archive")?.replace(VERSION_SLOT, version);
    let url = format!("{}/{name}", base.replace(VERSION_SLOT, version));
    let archive = into.join(&name);
    let digest = into.join(format!("{name}.sha256"));
    let offline = |e: String| {
        format!(
            "{e}. Check the network and the version and try again, or download {url} and \
             {url}.sha256 with a browser and run: {} install-ui --from <the downloaded archive>",
            crate::plugin::ns_command(Some(root))
        )
    };
    fetch(&url, &archive).map_err(offline)?;
    match pinned {
        Some(sha) => std::fs::write(&digest, format!("{sha}\n"))
            .map_err(|e| format!("cannot write {}: {e}", digest.display()))?,
        None => fetch(&format!("{url}.sha256"), &digest).map_err(offline)?,
    }
    Ok(archive)
}

fn fetch(url: &str, to: &Path) -> Result<(), String> {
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
