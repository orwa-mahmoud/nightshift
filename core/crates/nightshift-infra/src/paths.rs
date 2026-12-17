//! Paths with a meaning of their own.

use std::path::Path;

/// The folder a disposable sandbox mounts its scratch space at. Nothing Nightshift keeps may live
/// there: it is gone when the sandbox ends.
const SCRATCH_ROOT: &str = "/workspace/scratch";

/// The person's home folder: `HOME`, else `USERPROFILE` (where Windows keeps it); `None` when
/// neither is set.
#[must_use]
pub fn home() -> Option<std::path::PathBuf> {
    ["HOME", "USERPROFILE"]
        .into_iter()
        .find_map(|name| std::env::var_os(name).filter(|v| !v.is_empty()))
        .map(std::path::PathBuf::from)
}

/// The person's own Nightshift folder, for the project list, person-wide schedules and catalogs, the
/// machine id and the app's folder: `%APPDATA%\nightshift` on Windows, otherwise
/// `$XDG_CONFIG_HOME/nightshift`, else `~/.config/nightshift`; `None` when none of those is set.
#[must_use]
pub fn user_folder() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let base = if cfg!(windows) {
        std::path::PathBuf::from(set("APPDATA")?)
    } else {
        set("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| home().map(|h| h.join(".config")))?
    };
    Some(base.join("nightshift"))
}

/// Whether `path` is a disposable scratch path.
#[must_use]
pub fn is_scratch(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_suffix('/').unwrap_or(&text);
    text == SCRATCH_ROOT || text.starts_with(&format!("{SCRATCH_ROOT}/"))
}

/// The path from the folder `from` to `to`, both absolute: `../` for each step up to the folder
/// they share, then the rest of `to`, with `/` between folders as a link writes it.
#[must_use]
pub fn relative(from: &str, to: &str) -> String {
    relative_in(from, to, cfg!(windows))
}

/// A path as a link names it. On Windows that is `/` between folders, and without the `\\?\`
/// that Windows puts in front of a path it resolved; elsewhere a backslash is part of a name.
fn link_form(path: &str, windows: bool) -> String {
    if !windows {
        return path.to_owned();
    }
    let plain = path
        .strip_prefix(r"\\?\UNC\")
        .map(|share| format!(r"\\{share}"))
        .or_else(|| path.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| path.to_owned());
    plain.replace('\\', "/")
}

fn relative_in(from: &str, to: &str, windows: bool) -> String {
    let (from, to) = (link_form(from, windows), link_form(to, windows));
    let (from, to) = (from.as_str(), to.as_str());
    let mut common = from.strip_suffix('/').unwrap_or(from).to_owned();
    let mut up = String::new();
    while !common.is_empty() && !to.starts_with(&format!("{common}/")) {
        common = common
            .rfind('/')
            .map_or_else(String::new, |at| common[..at].to_owned());
        up.push_str("../");
    }
    let rest = to.strip_prefix(&format!("{common}/")).unwrap_or(to);
    format!("{up}{rest}")
}

#[cfg(test)]
mod tests {
    use super::relative_in;

    #[test]
    fn a_link_climbs_to_the_folder_two_paths_share_whichever_form_windows_resolved_each_in() {
        assert_eq!(
            relative_in(
                r"C:\Temp\harbor\.nightshift\staging\drafts",
                r"\\?\C:\Temp\harbor\.nightshift\runs\tidy-logs\receipts\01-a.md",
                true
            ),
            "../../runs/tidy-logs/receipts/01-a.md"
        );
        assert_eq!(
            relative_in(
                "/work/harbor/.nightshift/staging/drafts",
                "/work/harbor/.nightshift/runs/tidy-logs/receipts/01-a.md",
                false
            ),
            "../../runs/tidy-logs/receipts/01-a.md"
        );
    }
}
