//! The app's screens on disk: the per-user store `runtime/install-ui` fills, one folder per
//! version and none ever replaced by another, the screens a plugin copy ships beside its core, and
//! the version a person pinned. The installers compute the same folders.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::screens::{Origin, Screens, Version};

/// The screens' page.
pub const INDEX: &str = "index.html";

/// The file the screens' build writes beside the page: their version and the digest of the
/// contract they were built against.
pub const MANIFEST: &str = "manifest.json";

/// Where a plugin copy keeps its screens, relative to the plugin folder.
const LOCATIONS: &str = "runtime/ui-locations";

/// The file in the store that names the pinned version.
const PIN_FILE: &str = "pinned";
/// The store's folder for work that is renamed into place when done; runtime/install-ui uses it
/// too.
pub const INCOMING: &str = ".incoming";

/// What a set of screens' manifest says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub version: String,
    pub contract: String,
}

/// One set of screens found on disk; `manifest` is the reason when it cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub root: PathBuf,
    pub origin: Origin,
    pub manifest: Result<Manifest, String>,
}

impl Installed {
    /// The set as the choice among screens sees it.
    #[must_use]
    pub fn screens(&self) -> Screens {
        let (version, contract) = self
            .manifest
            .as_ref()
            .map_or_default(|m| (m.version.clone(), m.contract.clone()));
        Screens {
            version,
            contract,
            origin: self.origin,
        }
    }
}

/// The manifest of the screens at `root`.
///
/// # Errors
/// The file cannot be read, is not JSON, or names no version or no contract; the text says which.
pub fn manifest(root: &Path) -> Result<Manifest, String> {
    let text = crate::system::fs::read_to_string(root.join(MANIFEST))
        .map_err(|e| format!("no readable {MANIFEST} ({e})"))?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("a {MANIFEST} that is not JSON ({e})"))?;
    let field = |name: &str| {
        json.get(name)
            .and_then(serde_json::Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| format!("a {MANIFEST} that names no {name}"))
    };
    Ok(Manifest {
        version: field("version")?,
        contract: field("contract")?,
    })
}

/// The per-user store of installed screens: `ui` in the per-user folder the core's store is in.
#[must_use]
pub fn store() -> Option<PathBuf> {
    crate::installed::core_release::user_data().map(|d| d.join("ui"))
}

/// Where `store` keeps `version`.
#[must_use]
pub fn store_path(store: &Path, version: &str) -> PathBuf {
    store.join(version)
}

/// Every version in `store`, oldest first; a store that does not exist holds none. A
/// folder not named as a version is not one. A version whose page is missing, or whose manifest is
/// unreadable or names another version, carries that reason.
///
/// # Errors
/// The store exists and cannot be listed.
pub fn stored(store: &Path) -> Result<Vec<Installed>, String> {
    let entries = match crate::system::fs::read_dir(store) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot list {}: {e}", store.display())),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot list {}: {e}", store.display()))?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if Version::parse(&name).is_some() && entry.path().holds_folder() {
            names.push(name);
        }
    }
    names.sort_by_key(|name| Version::parse(name));
    Ok(names
        .into_iter()
        .map(|name| {
            let root = store_path(store, &name);
            let manifest = if root.join(INDEX).holds_file() {
                manifest(&root).and_then(|m| {
                    if m.version == name {
                        Ok(m)
                    } else {
                        Err(format!(
                            "a {MANIFEST} that names version {}, not {name}",
                            m.version
                        ))
                    }
                })
            } else {
                Err(format!("no {INDEX}"))
            };
            Installed {
                root,
                origin: Origin::Store,
                manifest,
            }
        })
        .collect())
}

/// The screens the plugin copy at `plugin` ships: the first place its `runtime/ui-locations`
/// names that holds the page.
#[must_use]
pub fn shipped(plugin: &Path) -> Option<Installed> {
    let list = crate::system::fs::read_to_string(plugin.join(LOCATIONS)).ok()?;
    let root = list
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| plugin.join(l))
        .find(|p| p.join(INDEX).holds_file())?;
    Some(Installed {
        manifest: manifest(&root),
        root,
        origin: Origin::Shipped,
    })
}

/// The file in `store` that names the pinned version.
#[must_use]
pub fn pin_file(store: &Path) -> PathBuf {
    store.join(PIN_FILE)
}

/// The version pinned in `store`; `None` when none is.
///
/// # Errors
/// The pin cannot be read, or what it names is not a version.
pub fn pinned(store: &Path) -> Result<Option<String>, String> {
    let file = pin_file(store);
    let text = match crate::system::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", file.display())),
    };
    let version = text.trim();
    if version.is_empty() {
        return Ok(None);
    }
    if Version::parse(version).is_none() {
        return Err(format!(
            "{} names {version}, which is not a version",
            file.display()
        ));
    }
    Ok(Some(version.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nightshift-screens-{name}-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn install(root: &Path, manifest: Option<&str>) {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join(INDEX), "<!doctype html>").unwrap();
        if let Some(text) = manifest {
            std::fs::write(root.join(MANIFEST), text).unwrap();
        }
    }

    #[test]
    fn the_store_lists_its_versions_and_says_why_one_cannot_be_used() {
        let store = folder("store");
        assert_eq!(stored(&store.join("absent")), Ok(Vec::new()));
        install(
            &store.join("0.9.0"),
            Some(r#"{"version":"0.9.0","contract":"abc"}"#),
        );
        install(
            &store.join("0.10.0"),
            Some(r#"{"version":"0.9.5","contract":"abc"}"#),
        );
        install(&store.join("1.0.0"), None);
        install(&store.join("2.0.0"), Some("not json"));
        std::fs::create_dir_all(store.join("3.0.0")).unwrap();
        std::fs::create_dir_all(store.join(".incoming/left")).unwrap();
        std::fs::write(store.join(PIN_FILE), "0.9.0\n").unwrap();

        let found = stored(&store).unwrap();
        let by_name = |name: &str| {
            found
                .iter()
                .find(|i| i.root == store.join(name))
                .unwrap_or_else(|| panic!("{name} is not listed"))
        };
        let order: Vec<_> = found.iter().map(|i| i.root.clone()).collect();
        let expected = ["0.9.0", "0.10.0", "1.0.0", "2.0.0", "3.0.0"].map(|n| store.join(n));
        assert_eq!(order, expected);
        assert_eq!(
            by_name("0.9.0").manifest,
            Ok(Manifest {
                version: "0.9.0".into(),
                contract: "abc".into()
            })
        );
        assert_eq!(by_name("0.9.0").screens().version, "0.9.0");
        let why = |name: &str| by_name(name).manifest.clone().unwrap_err();
        assert!(
            why("0.10.0").contains("names version 0.9.5"),
            "{}",
            why("0.10.0")
        );
        assert!(why("1.0.0").contains("no readable"), "{}", why("1.0.0"));
        assert!(why("2.0.0").contains("not JSON"), "{}", why("2.0.0"));
        assert!(why("3.0.0").contains(INDEX), "{}", why("3.0.0"));
        assert_eq!(by_name("1.0.0").screens().contract, "");
        std::fs::remove_dir_all(&store).unwrap();
    }

    #[test]
    fn a_manifest_must_name_its_version_and_contract() {
        let root = folder("manifest");
        install(&root, Some(r#"{"version":"1.0.0"}"#));
        assert!(manifest(&root).unwrap_err().contains("names no contract"));
        install(&root, Some(r#"{"contract":"abc","version":""}"#));
        assert!(manifest(&root).unwrap_err().contains("names no version"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_plugin_copy_ships_the_first_listed_screens_that_hold_the_page() {
        let plugin = folder("plugin");
        std::fs::create_dir_all(plugin.join("runtime")).unwrap();
        std::fs::write(plugin.join(LOCATIONS), "# places\nui/dist\nother/ui\n").unwrap();
        assert_eq!(shipped(&plugin), None);
        install(
            &plugin.join("other/ui"),
            Some(r#"{"version":"0.2.0","contract":"abc"}"#),
        );
        let found = shipped(&plugin).unwrap();
        assert_eq!(found.root, plugin.join("other/ui"));
        assert_eq!(found.origin, Origin::Shipped);
        assert_eq!(found.screens().version, "0.2.0");
        std::fs::remove_dir_all(&plugin).unwrap();
    }

    #[test]
    fn a_pin_names_a_version_or_nothing() {
        let store = folder("pin");
        assert_eq!(pinned(&store), Ok(None));
        std::fs::write(pin_file(&store), "0.9.0\r\n").unwrap();
        assert_eq!(pinned(&store), Ok(Some("0.9.0".into())));
        std::fs::write(pin_file(&store), "\n").unwrap();
        assert_eq!(pinned(&store), Ok(None));
        std::fs::write(pin_file(&store), "../elsewhere\n").unwrap();
        assert!(pinned(&store).unwrap_err().contains("not a version"));
        std::fs::remove_dir_all(&store).unwrap();
    }
}
