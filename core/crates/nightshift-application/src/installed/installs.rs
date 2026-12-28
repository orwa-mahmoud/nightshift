//! The plugin copy each host has installed now: where its plugin cache keeps Nightshift, and
//! whether that copy can run a watchman. A watchman whose script is gone is replaced from here.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::host::accounts::{self, Settings};
use crate::host::hosts;
use crate::project::site::Site;

/// Whether `root` holds a copy that can run `host`'s watchman: its launcher and its core.
#[must_use]
pub fn usable(root: &Path, host: &str) -> bool {
    root.holds_folder()
        && (host == "windows" || hosts::known(host))
        && root.join("runtime/ns").holds_file()
        && crate::installed::plugin::core_exe(root).is_some()
}

/// A folder as its physical path, else as given.
fn canonical(dir: &Path) -> PathBuf {
    if dir.holds_folder() {
        if let Ok(p) = crate::system::fs::resolved(dir) {
            return p;
        }
    }
    dir.to_path_buf()
}

/// `candidates` that are folders, the newest first, the later one first in a tie.
#[must_use]
pub fn newest_first(candidates: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut dated: Vec<(Option<i64>, usize, PathBuf)> = candidates
        .into_iter()
        .filter(|d| d.holds_folder())
        .enumerate()
        .map(|(at, dir)| (fs::written_at(&dir), at, dir))
        .collect();
    dated.sort_by_key(|a| std::cmp::Reverse((a.0, a.1)));
    dated.into_iter().map(|(_, _, dir)| dir).collect()
}

/// The children of `dir`, in name order.
#[must_use]
pub fn children(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> =
        fs::read_dir(dir).map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    out.sort();
    out
}

/// The install paths Claude Code records for Nightshift, in file order.
#[must_use]
pub fn claude_paths(file: &Path) -> Vec<PathBuf> {
    let Some(doc) = fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return Vec::new();
    };
    let Some(plugins) = doc.get("plugins").and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    plugins
        .iter()
        .filter(|(k, _)| k.starts_with("nightshift@"))
        .flat_map(|(_, v)| match v {
            serde_json::Value::Array(rows) => rows.clone(),
            other => vec![other.clone()],
        })
        .filter_map(|row| {
            row.get("installPath")
                .and_then(serde_json::Value::as_str)
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
        })
        .collect()
}

/// The marketplaces Codex has Nightshift enabled from, in file order.
#[must_use]
pub fn codex_markets(config: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(config) else {
        return Vec::new();
    };
    let (mut out, mut market, mut enabled) = (Vec::new(), String::new(), false);
    let close = |market: &str, enabled: bool, out: &mut Vec<String>| {
        if !market.is_empty() && enabled {
            out.push(market.to_owned());
        }
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("[plugins.\"nightshift@") {
            close(&market, enabled, &mut out);
            rest.find("\"]")
                .map_or(rest, |at| &rest[..at])
                .clone_into(&mut market);
            enabled = true;
            continue;
        }
        if line.starts_with('[') {
            close(&market, enabled, &mut out);
            market.clear();
            continue;
        }
        let off = line
            .trim()
            .strip_prefix("enabled")
            .and_then(|r| r.trim_start().strip_prefix('='))
            .and_then(|r| r.split('#').next())
            .is_some_and(|value| value.trim() == "false");
        if !market.is_empty() && off {
            enabled = false;
        }
    }
    close(&market, enabled, &mut out);
    out
}

/// How deep under a plugins folder a manifest is looked for: marketplace, plugin, version and a
/// nested checkout, then the manifest's own folder.
const MANIFEST_DEPTH: usize = 8;

/// The name a manifest gives its plugin.
fn manifest_name(file: &Path) -> Option<String> {
    let doc: serde_json::Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
    doc.get("name")?.as_str().map(str::to_owned)
}

/// Every Nightshift plugin root under `base`: a folder that holds a registered host's manifest
/// folder whose `plugin.json` names Nightshift.
#[must_use]
pub fn plugin_roots(base: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, manifests: &[String], out: &mut Vec<PathBuf>) {
        let ours = manifests.iter().any(|m| {
            manifest_name(&dir.join(m).join("plugin.json")).as_deref() == Some("nightshift")
        });
        if ours {
            out.push(dir.to_path_buf());
        }
        if depth == 0 {
            return;
        }
        for child in children(dir) {
            let link = child.is_link();
            if child.holds_folder() && !link {
                walk(&child, depth - 1, manifests, out);
            }
        }
    }
    let manifests: Vec<String> = hosts::names()
        .into_iter()
        .filter_map(|h| hosts::field(h, "MANIFEST_DIR").filter(|d| !d.is_empty()))
        .collect();
    let mut out = Vec::new();
    walk(base, MANIFEST_DEPTH, &manifests, &mut out);
    out
}

/// What a host has of Nightshift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Integration {
    /// A copy with its launcher and its core: hooks and the runtime can run.
    Installed { root: PathBuf },
    /// A copy with skills and no runtime: the skills answer, and nothing supervises a shift.
    SkillsOnly { root: PathBuf },
    /// A copy whose runtime cannot run, and why.
    Unusable { root: PathBuf, why: String },
    /// The host's own record was read and holds no copy.
    Absent,
    /// The host's record could not be read; `verify` says how a person checks.
    Unknown { verify: String },
}

impl Integration {
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::Installed { .. } => "installed",
            Self::SkillsOnly { .. } => "skills-only",
            Self::Unusable { .. } => "unusable",
            Self::Absent => "absent",
            Self::Unknown { .. } => "unknown",
        }
    }

    /// The copy's folder, when one was found.
    #[must_use]
    pub fn root(&self) -> Option<&Path> {
        match self {
            Self::Installed { root } | Self::SkillsOnly { root } | Self::Unusable { root, .. } => {
                Some(root)
            }
            Self::Absent | Self::Unknown { .. } => None,
        }
    }
}

/// What a copy that cannot run is: skills alone, or a runtime with a piece missing.
fn broken(root: &Path) -> Option<Integration> {
    if !root.holds_folder() {
        return None;
    }
    let root = canonical(root);
    if !root.join("runtime/ns").holds_file() {
        return root
            .join("skills")
            .holds_folder()
            .then_some(Integration::SkillsOnly { root });
    }
    let why = if root.join("runtime/install-core").holds_file() {
        format!(
            "its launcher is there and its core is not: install it with {}",
            crate::installed::core_release::install_command(&root)
        )
    } else {
        "it is an older release without the native core".to_owned()
    };
    Some(Integration::Unusable { root, why })
}

/// What `host` has of Nightshift, from where its adapter says it keeps its copies: the first
/// usable copy, else the first copy that cannot run, else nothing or unknown.
#[must_use]
pub fn integration(host: &str) -> Integration {
    integration_in(host, None)
}

/// [`integration`] in the settings folder `account`, else in the one this process uses.
#[must_use]
pub fn integration_in(host: &str, account: Option<&Path>) -> Integration {
    let (Some(adapter), Some(at)) = (hosts::adapter(host), Settings::of(account)) else {
        return Integration::Unknown {
            verify: String::new(),
        };
    };
    let places = adapter.install_places(&at);
    if let Some(root) = places.candidates.iter().find(|p| usable(p, host)) {
        return Integration::Installed {
            root: canonical(root),
        };
    }
    if let Some(found) = places.candidates.iter().find_map(|p| broken(p)) {
        return found;
    }
    // Nightshift makes an account's folder, so one with no record of plugins has none.
    if places.inspected || account.and_then(accounts::holder).is_some() {
        Integration::Absent
    } else {
        Integration::Unknown {
            verify: places.verify,
        }
    }
}

/// The usable copy `host` has installed now, under the user's home; `None` when there is none.
#[must_use]
pub fn current(host: &str) -> Option<PathBuf> {
    current_in(host, None)
}

/// [`current`] in the settings folder `account`, else in the one this process uses.
#[must_use]
pub fn current_in(host: &str, account: Option<&Path>) -> Option<PathBuf> {
    match integration_in(host, account) {
        Integration::Installed { root } => Some(root),
        _ => None,
    }
}

/// The copy `host` runs its plugin from when that copy has its launcher and not the core it names, as
/// an update that brought the plugin alone leaves it; `None` when its core is there.
#[must_use]
pub fn lacks_core(host: &str) -> Option<PathBuf> {
    let places = hosts::adapter(host)?.install_places(&Settings::of(None)?);
    let root = canonical(places.candidates.iter().find(|p| p.holds_folder())?);
    let names_one = root.join("runtime/install-core").holds_file()
        && crate::installed::core_release::read(&root).is_ok();
    (names_one
        && root.join("runtime/ns").holds_file()
        && crate::installed::plugin::core_exe(&root).is_none())
    .then_some(root)
}

/// The command that starts `host`'s watchman on the shift of `site`, through `root`'s `ns` when
/// given.
#[must_use]
pub fn watchman_start_command(host: &str, site: &Site, root: Option<&Path>) -> String {
    format!(
        "{} start-watchman --host {host} --project {}{}",
        crate::installed::plugin::ns_command(root),
        crate::project::paths::as_argument(site.workspace()),
        site.shift_option()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_markets_skip_a_disabled_one() {
        let dir = std::env::temp_dir().join(format!("ns-installs-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("a folder");
        let config = dir.join("config.toml");
        fs::write(
            &config,
            "[plugins.\"nightshift@a\"]\nenabled = true\n[plugins.\"nightshift@b\"]\n  enabled = false # not now\n[other]\n[plugins.\"nightshift@c\"]\n",
        )
        .expect("written");
        assert_eq!(codex_markets(&config), vec!["a", "c"]);
        fs::remove_dir_all(&dir).expect("removed");
    }
}
