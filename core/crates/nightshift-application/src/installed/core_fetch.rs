//! Bring the core a plugin copy names, for the watchman of a shift whose plugin was updated while it
//! ran: the update replaces the plugin alone. The core comes from the release the copy names, and the
//! copy's own installer checks it against the SHA-256 the copy pins before it runs or is kept.

use std::path::Path;

use crate::installed::core_release;
use crate::installed::plugin;
use crate::project::scratch::Scratch;
use crate::system::download;

/// Replaces the address the core's release publishes its files at, `{version}` included, for a mirror.
const MIRROR_ENV: &str = "NIGHTSHIFT_CORE_MIRROR";

/// Download and install the core the copy at `root` runs.
///
/// # Errors
/// The copy names no core for this computer, the download fails, or the installer refuses the file.
pub fn install(root: &Path) -> Result<(), String> {
    let release = core_release::read(root)?;
    let platform = core_release::platform()
        .ok_or("no Nightshift core is published for this computer's system and processor")?;
    let asset = release
        .asset(&platform)
        .ok_or_else(|| format!("core {} is not published for {platform}", release.version))?;
    let address = download::release_address(MIRROR_ENV, &release.source, &release.version);
    let scratch = Scratch::new(&crate::system::env::temp_dir())?;
    let file = scratch.path().join(&asset.name);
    download::file(&format!("{address}/{}", asset.name), &file)?;
    plugin::run_launcher(
        root,
        &["install-core", "--from", &file.display().to_string()],
    )
}
