//! Download a release of the app's screens for the plugin's installer, which checks the archive
//! against its SHA-256 and unpacks it into the store. The plugin itself downloads nothing.

use std::path::{Path, PathBuf};

use nightshift_domain::screens::Version;

use crate::system::download;

/// Where a release publishes its screens, and the screens the plugin copy names.
const RELEASE_FILE: &str = "runtime/ui-release.tsv";
/// Replaces the release address, `{version}` included, for a mirror.
const MIRROR_ENV: &str = "NIGHTSHIFT_UI_MIRROR";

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
        crate::installed::updates::row(root, RELEASE_FILE, "version")?,
        crate::installed::updates::row(root, RELEASE_FILE, "sha256")?,
    ))
}

/// Download release `version`'s archive into `into`, with its SHA-256 beside it: `pinned` when the
/// plugin copy pins one, otherwise the one the release publishes. The archive's path.
///
/// # Errors
/// `version` is not a version, the copy names no release address, or a download fails.
pub fn archive(
    root: &Path,
    version: &str,
    pinned: Option<&str>,
    into: &Path,
) -> Result<PathBuf, String> {
    check_version(version)?;
    let source = crate::installed::updates::row(root, RELEASE_FILE, "source")?;
    let base = download::release_address(MIRROR_ENV, &source, version);
    let name = crate::installed::updates::row(root, RELEASE_FILE, "archive")?
        .replace(download::VERSION_SLOT, version);
    let url = format!("{base}/{name}");
    let archive = into.join(&name);
    let digest = into.join(format!("{name}.sha256"));
    let offline = |e: String| {
        format!(
            "{e}. Check the network and the version and try again, or download {url} and \
             {url}.sha256 with a browser and run: {} install-ui --from <the downloaded archive>",
            crate::installed::plugin::ns_command(Some(root))
        )
    };
    download::file(&url, &archive).map_err(offline)?;
    match pinned {
        Some(sha) => crate::system::fs::write(&digest, format!("{sha}\n"))
            .map_err(|e| format!("cannot write {}: {e}", digest.display()))?,
        None => download::file(&format!("{url}.sha256"), &digest).map_err(offline)?,
    }
    Ok(archive)
}
