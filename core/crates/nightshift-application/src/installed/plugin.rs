//! The installed plugin this command belongs to: its folder and version.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::host::hosts;

/// The shipped punch-list template, relative to the plugin folder.
pub const PUNCH_LIST_TEMPLATE: &str = "skills/nightshift/references/templates/punch-list.md";

/// The plugin folder: `NIGHTSHIFT_PLUGIN_ROOT` when the launcher names it, else the nearest
/// folder above this executable that holds the plugin's skills.
#[must_use]
pub fn root() -> Option<PathBuf> {
    if let Some(root) =
        crate::system::env::var_os("NIGHTSHIFT_PLUGIN_ROOT").filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(root));
    }
    let exe = crate::system::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .find(|dir| dir.join("skills/nightshift/SKILL.md").holds_file())
        .map(Path::to_path_buf)
}

/// The core executable of the copy at `root`: the first path in its `runtime/core-locations`
/// list that holds one, else the core its release manifest names in the per-user store, the order
/// the launcher reads them in too. `None` when the copy has none.
#[must_use]
pub fn core_exe(root: &Path) -> Option<PathBuf> {
    find_core(root, crate::installed::core_release::store().as_deref())
}

fn find_core(root: &Path, store: Option<&Path>) -> Option<PathBuf> {
    listed_core(root)
        .or_else(|| store.and_then(|s| crate::installed::core_release::installed_in(root, s)))
}

fn listed_core(root: &Path) -> Option<PathBuf> {
    let list = crate::system::fs::read_to_string(root.join("runtime/core-locations")).ok()?;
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
        .find(|p| p.holds_file())
        .map(|p| crate::system::fs::resolved(&p).unwrap_or(p))
}

/// How long the launcher may take to fetch a release.
const LAUNCHER_TIMEOUT: std::time::Duration = std::time::Duration::from_mins(5);
const LAUNCHER_OUTPUT: usize = 1024 * 1024;

/// The launcher of the copy at `root`, for this platform.
#[must_use]
pub fn launcher(root: &Path) -> crate::system::process::Command {
    if cfg!(windows) {
        let mut shell = crate::system::process::windows_powershell_command();
        shell
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(root.join("runtime/windows/ns.ps1"));
        shell
    } else {
        crate::system::process::Command::new(root.join("runtime/ns"))
    }
}

/// The folders of the copy at `root` that hold its launcher as the command `ns`.
#[must_use]
pub fn launcher_dirs(root: &Path) -> Vec<PathBuf> {
    let windows = cfg!(windows).then(|| root.join("runtime/windows"));
    windows
        .into_iter()
        .chain([root.join("runtime")])
        .filter(|dir| dir.holds_folder())
        .collect()
}

/// Run one of the launcher's own verbs, which need no core, in the copy at `root`.
///
/// # Errors
/// The launcher cannot start, or the verb fails; the text is what it said.
pub fn run_launcher(root: &Path, args: &[&str]) -> Result<(), String> {
    let mut command = launcher(root);
    command.args(args);
    let done = crate::system::process::run_bounded(command, LAUNCHER_TIMEOUT, LAUNCHER_OUTPUT)
        .map_err(|e| format!("{} could not start: {e}", ns_command(Some(root))))?;
    if done.code == Some(0) {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr).trim().to_owned();
    Err(if done.timed_out {
        format!("{} did not finish in time. {said}", args.join(" "))
    } else {
        said
    })
}

/// How a message names the `ns` command of the copy at `root`: its launcher for this platform when
/// that copy has one, as a person types it there, else `ns`.
#[must_use]
pub fn ns_command(root: Option<&Path>) -> String {
    launcher_command(root, cfg!(windows))
}

fn launcher_command(root: Option<&Path>, windows: bool) -> String {
    let launcher = if windows {
        "runtime/windows/ns.ps1"
    } else {
        "runtime/ns"
    };
    root.map(|r| r.join(launcher))
        .filter(|b| b.holds_file())
        .map_or_else(
            || "ns".to_owned(),
            |b| {
                if windows {
                    // PowerShell runs a quoted script path only behind the call operator.
                    format!("& \"{}\"", b.display())
                } else {
                    crate::project::paths::as_argument(&b)
                }
            },
        )
}

/// The version of a copy whose manifests state none.
pub const UNKNOWN_VERSION: &str = "unknown";

/// The plugin's version from the first host manifest that states one (`host` first when named),
/// or [`UNKNOWN_VERSION`].
#[must_use]
pub fn version(root: &Path, host: Option<&str>) -> String {
    let mut order: Vec<String> = host.into_iter().map(str::to_owned).collect();
    order.extend(hosts::names().into_iter().map(str::to_owned));
    for name in order {
        let Some(dir) = hosts::field(&name, "MANIFEST_DIR").filter(|d| !d.is_empty()) else {
            continue;
        };
        let Ok(text) = crate::system::fs::read_to_string(root.join(dir).join("plugin.json")) else {
            continue;
        };
        let found = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|m| {
                m.get("version")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            });
        if let Some(v) = found.filter(|v| !v.is_empty()) {
            return v;
        }
    }
    UNKNOWN_VERSION.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_names_the_launcher_of_the_platform_it_is_read_on() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
        let posix = launcher_command(Some(&root), false);
        assert!(posix.ends_with("runtime/ns"), "{posix}");
        let windows = launcher_command(Some(&root), true);
        assert!(
            windows.starts_with("& \"") && windows.ends_with("ns.ps1\""),
            "{windows}"
        );
        assert_eq!(launcher_command(None, true), "ns");
    }

    #[test]
    fn a_copy_runs_its_listed_core_first_then_the_one_its_release_names_in_the_store() {
        let dir = std::env::temp_dir().join(format!("nightshift-core-{}", std::process::id()));
        let (root, store) = (dir.join("plugin"), dir.join("store"));
        std::fs::create_dir_all(root.join("runtime")).unwrap();
        std::fs::write(root.join("runtime/core-locations"), "bin/ns\n").unwrap();
        std::fs::write(
            root.join(crate::installed::core_release::RELEASE_FILE),
            "version\t1.2.3\nsource\thttps://example.invalid\n",
        )
        .unwrap();
        assert_eq!(find_core(&root, Some(&store)), None);

        let platform = crate::installed::core_release::platform().unwrap();
        let stored = crate::installed::core_release::store_path(&store, "1.2.3", &platform);
        std::fs::create_dir_all(stored.parent().unwrap()).unwrap();
        std::fs::write(&stored, "").unwrap();
        assert_eq!(find_core(&root, Some(&store)), Some(stored));

        let bundled = root.join(format!("bin/ns{}", std::env::consts::EXE_SUFFIX));
        std::fs::create_dir_all(bundled.parent().unwrap()).unwrap();
        std::fs::write(&bundled, "").unwrap();
        assert_eq!(
            find_core(&root, Some(&store)),
            Some(crate::system::fs::resolved(&bundled).unwrap())
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
