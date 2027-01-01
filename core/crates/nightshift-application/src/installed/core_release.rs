//! The core a plugin copy runs. `runtime/core-release.tsv` names its version, where the release
//! publishes its assets, the app contract it speaks and, per platform, the asset's file name and
//! pinned SHA-256. The installer
//! (`runtime/install-core`) puts each verified core in a per-user store, one folder per version and
//! platform, and nothing there is ever replaced by another version.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

/// The command that installs the core the copy at `root` runs. The npm package carries the plugin's
/// own version, so a copy that is not the newest names the release it came with.
#[must_use]
pub fn install_command(root: &Path) -> String {
    let version = crate::installed::plugin::version(root, None);
    let tag = if version == crate::installed::plugin::UNKNOWN_VERSION {
        "latest"
    } else {
        &version
    };
    format!("npx nightshift-agents@{tag}")
}

/// The release manifest, relative to the plugin folder.
pub const RELEASE_FILE: &str = "runtime/core-release.tsv";

/// The core executable's file name in the store, without the platform's suffix.
const CORE_NAME: &str = "ns";

/// One platform's published core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub platform: String,
    pub name: String,
    pub sha256: String,
}

/// What a plugin copy's release manifest says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// The download address of the assets, with `{version}` in place of the version.
    pub source: String,
    /// The digest of the app contract the pinned core speaks, once a release is pinned.
    pub contract: Option<String>,
    pub assets: Vec<Asset>,
}

impl Release {
    /// The asset published for `platform`.
    #[must_use]
    pub fn asset(&self, platform: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.platform == platform)
    }
}

/// The release manifest's text, read: `version`, `source`, `contract` and `asset` rows,
/// tab-separated, with `#` comment lines. A row of a kind this core does not know is one a newer
/// release added, and is passed over, so the manifest of a newer plugin copy still reads.
///
/// # Errors
/// A known row with missing fields, or no version or source, each naming the line.
pub fn parse(text: &str) -> Result<Release, String> {
    let (mut version, mut source, mut contract, mut assets) = (None, None, None, Vec::new());
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["version", v] if !v.is_empty() => version = Some((*v).to_owned()),
            ["source", s] if !s.is_empty() => source = Some((*s).to_owned()),
            ["contract", c] if !c.is_empty() => contract = Some((*c).to_owned()),
            ["asset", platform, name, sha]
                if [platform, name, sha].iter().all(|f| !f.is_empty()) =>
            {
                assets.push(Asset {
                    platform: (*platform).to_owned(),
                    name: (*name).to_owned(),
                    sha256: sha.to_ascii_lowercase(),
                });
            }
            ["version" | "source" | "contract" | "asset", ..] => {
                return Err(format!(
                    "{RELEASE_FILE} line {}: a {} row with missing or extra fields: {line}",
                    n + 1,
                    fields[0]
                ))
            }
            _ => {}
        }
    }
    Ok(Release {
        version: version.ok_or_else(|| format!("{RELEASE_FILE} names no version"))?,
        source: source.ok_or_else(|| format!("{RELEASE_FILE} names no source"))?,
        contract,
        assets,
    })
}

/// The ending of the file of a project's index.
pub const INDEX_ENDING: &str = "db";

/// The release manifest of the plugin copy at `root`.
///
/// # Errors
/// The manifest cannot be read or is malformed.
pub fn read(root: &Path) -> Result<Release, String> {
    let path = root.join(RELEASE_FILE);
    let text = crate::system::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse(&text)
}

/// The platform name assets are published under for an operating system and architecture as Rust
/// names them, or `None` for one no core is built for.
#[must_use]
pub fn platform_of(os: &str, arch: &str) -> Option<String> {
    let os = match os {
        "macos" => "darwin",
        "linux" => "linux",
        "windows" => "windows",
        _ => return None,
    };
    let arch = match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return None,
    };
    Some(format!("{os}-{arch}"))
}

/// The platform this core runs on.
#[must_use]
pub fn platform() -> Option<String> {
    platform_of(std::env::consts::OS, std::env::consts::ARCH)
}

/// The per-user folder Nightshift keeps what it installs in: `%LOCALAPPDATA%\nightshift` on
/// Windows, otherwise `$XDG_DATA_HOME/nightshift`, else `~/.local/share/nightshift`; `None` when
/// none of those is set. The installers compute the same folder.
#[must_use]
pub fn user_data() -> Option<PathBuf> {
    let set = |name: &str| crate::system::env::var_os(name).filter(|v| !v.is_empty());
    let base = if cfg!(windows) {
        PathBuf::from(set("LOCALAPPDATA")?)
    } else {
        set("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| crate::project::paths::home().map(|h| h.join(".local").join("share")))?
    };
    Some(base.join("nightshift"))
}

/// The folder of every project's index, in the person's own data folder.
#[must_use]
pub fn record_indexes() -> Option<PathBuf> {
    user_data().map(|d| d.join("index"))
}

/// Where a project's index is kept: in [`record_indexes`], named for the project.
#[must_use]
pub fn record_index(project: &Path) -> Option<PathBuf> {
    let id = nightshift_domain::project::id(&project.display().to_string());
    record_indexes().map(|d| d.join(format!("{id}.{INDEX_ENDING}")))
}

/// The per-user store of installed cores: `core` in [`user_data`].
#[must_use]
pub fn store() -> Option<PathBuf> {
    user_data().map(|d| d.join("core"))
}

/// Where the store keeps `version` for `platform`.
#[must_use]
pub fn store_path(store: &Path, version: &str, platform: &str) -> PathBuf {
    store
        .join(version)
        .join(platform)
        .join(format!("{CORE_NAME}{}", std::env::consts::EXE_SUFFIX))
}

/// The core the copy at `root` runs from `store`, when the store holds it.
#[must_use]
pub fn installed_in(root: &Path, store: &Path) -> Option<PathBuf> {
    let release = read(root).ok()?;
    let path = store_path(store, &release.version, &platform()?);
    path.holds_file().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_names_its_version_source_and_assets() {
        let release = parse(
            "# comment\nversion\t1.2.3\nsource\thttps://example.invalid/v{version}\n\
             asset\tlinux-x64\tns-linux-x64\tABCDEF\n",
        )
        .unwrap();
        assert_eq!(release.version, "1.2.3");
        assert_eq!(
            release.asset("linux-x64").map(|a| a.sha256.as_str()),
            Some("abcdef")
        );
        assert!(release.asset("darwin-arm64").is_none());
    }

    #[test]
    fn a_manifest_names_the_contract_and_reads_past_a_row_a_newer_release_added() {
        let release = parse("version\t1\nsource\tx\ncontract\tabc\nsigner\tsomeone\n").unwrap();
        assert_eq!(release.contract.as_deref(), Some("abc"));
        assert_eq!(parse("version\t1\nsource\tx\n").unwrap().contract, None);
    }

    #[test]
    fn a_malformed_row_is_refused_with_its_line() {
        let err = parse("version\t1\nsource\tx\nasset\tlinux-x64\tns\n").unwrap_err();
        assert!(err.contains("line 3"), "{err}");
        assert!(parse("source\tx\n").unwrap_err().contains("no version"));
    }

    #[test]
    fn platforms_are_named_as_the_assets_are() {
        assert_eq!(
            platform_of("macos", "aarch64").as_deref(),
            Some("darwin-arm64")
        );
        assert_eq!(
            platform_of("windows", "x86_64").as_deref(),
            Some("windows-x64")
        );
        assert_eq!(platform_of("freebsd", "x86_64"), None);
        assert_eq!(platform_of("linux", "riscv64"), None);
    }
}
