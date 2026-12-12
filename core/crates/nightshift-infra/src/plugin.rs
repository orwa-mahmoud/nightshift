//! The installed plugin this command belongs to: its folder and version.

use std::path::{Path, PathBuf};

use crate::hosts;

/// The shipped punch-list template, relative to the plugin folder.
pub const PUNCH_LIST_TEMPLATE: &str = "skills/nightshift/references/templates/punch-list.md";

/// The plugin folder: `NIGHTSHIFT_PLUGIN_ROOT` when the launcher names it, else the nearest
/// folder above this executable that holds the plugin's skills.
#[must_use]
pub fn root() -> Option<PathBuf> {
    if let Some(root) = std::env::var_os("NIGHTSHIFT_PLUGIN_ROOT").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(root));
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .find(|dir| dir.join("skills/nightshift/SKILL.md").is_file())
        .map(Path::to_path_buf)
}

/// The core executable of the copy at `root`: the first path in its `runtime/core-locations`
/// list that holds one, the list the launcher reads too. `None` when the copy has none.
#[must_use]
pub fn core_exe(root: &Path) -> Option<PathBuf> {
    let list = std::fs::read_to_string(root.join("runtime/core-locations")).ok()?;
    list.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            root.join(if cfg!(windows) {
                format!("{l}.exe")
            } else {
                l.to_owned()
            })
        })
        .find(|p| p.is_file())
        .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
}

/// How a message names the `ns` command of the copy at `root`: its launcher when that copy has one,
/// else `ns`.
#[must_use]
pub fn ns_command(root: Option<&Path>) -> String {
    root.map(|r| r.join("runtime/ns"))
        .filter(|b| b.is_file())
        .map_or_else(|| "ns".to_owned(), |b| b.display().to_string())
}

/// The plugin's version from the first host manifest that states one (`host` first when named),
/// or `unknown`.
#[must_use]
pub fn version(root: &Path, host: Option<&str>) -> String {
    let mut order: Vec<String> = host.into_iter().map(str::to_owned).collect();
    order.extend(hosts::names().into_iter().map(str::to_owned));
    for name in order {
        let Some(dir) = hosts::field(&name, "MANIFEST_DIR").filter(|d| !d.is_empty()) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(root.join(dir).join("plugin.json")) else {
            continue;
        };
        let found = text.lines().find_map(|line| {
            let rest = line
                .trim_start()
                .strip_prefix("\"version\"")?
                .trim_start()
                .strip_prefix(':')?;
            let value = rest.trim_start().strip_prefix('"')?;
            Some(value[..value.find('"')?].to_owned())
        });
        if let Some(v) = found.filter(|v| !v.is_empty()) {
            return v;
        }
    }
    "unknown".to_owned()
}
