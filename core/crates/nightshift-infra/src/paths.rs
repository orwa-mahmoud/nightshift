//! Paths with a meaning of their own.

use std::path::Path;

/// The folder a disposable sandbox mounts its scratch space at. Nothing Nightshift keeps may live
/// there: it is gone when the sandbox ends.
const SCRATCH_ROOT: &str = "/workspace/scratch";

/// The folders the person's environment calls home, first the one that counts: `HOME`, then
/// `USERPROFILE` (where Windows keeps it).
fn homes() -> impl Iterator<Item = std::path::PathBuf> {
    ["HOME", "USERPROFILE"]
        .into_iter()
        .filter_map(|name| std::env::var_os(name).filter(|v| !v.is_empty()))
        .map(std::path::PathBuf::from)
}

/// The person's home folder: `HOME`, else `USERPROFILE`; `None` when neither is set.
#[must_use]
pub fn home() -> Option<std::path::PathBuf> {
    homes().next()
}

/// Every name the person's home folder goes by: as the environment gives it, and as the disk
/// resolves it, which differ when it is reached through a link.
#[must_use]
pub fn home_names() -> Vec<String> {
    homes().flat_map(|home| names(&home)).collect()
}

/// Every name the project folder at `path` goes by: its own, and, inside the person's home folder,
/// the one that the home as the environment gives it leads to.
#[must_use]
pub fn project_names(path: &Path) -> Vec<String> {
    let mut all = names(path);
    if let Ok(real) = resolved(path) {
        all.extend(homes().filter_map(|home| {
            let inside = real.strip_prefix(resolved(&home).ok()?).ok()?;
            Some(home.join(inside).display().to_string())
        }));
    }
    all
}

/// The names `path` goes by: as given, and as the disk resolves it.
fn names(path: &Path) -> Vec<String> {
    let given = path.display().to_string();
    let real = resolved(path).ok().map(|p| p.display().to_string());
    std::iter::once(given.clone())
        .chain(real.filter(|real| *real != given))
        .collect()
}

/// `path` as a command takes it: quoted when it holds anything a shell reads as more than itself,
/// such as a blank, `&` or a parenthesis.
#[must_use]
pub fn as_argument(path: &Path) -> String {
    /// What stands for itself in every shell, beside letters and digits.
    const PLAIN: &str = "/\\:._-+@%=~";
    let path = path.display().to_string();
    if path
        .chars()
        .all(|c| c.is_alphanumeric() || PLAIN.contains(c))
    {
        path
    } else {
        format!("\"{path}\"")
    }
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

/// `path` resolved as `std::fs::canonicalize` resolves it, in the form a person and every other
/// program read: on Windows without the `\\?\` in front that canonicalizing adds, wherever the
/// plain form names the same place.
///
/// # Errors
/// The path cannot be resolved.
pub fn resolved<P: AsRef<Path>>(path: P) -> std::io::Result<std::path::PathBuf> {
    std::fs::canonicalize(path).map(|p| {
        if cfg!(windows) {
            std::path::PathBuf::from(plain_form(&p.to_string_lossy()))
        } else {
            p
        }
    })
}

/// `path` resolved as far as it exists: the nearest folder that is there, resolved, then the rest as
/// written.
#[must_use]
pub fn resolved_as_far(path: &Path) -> std::path::PathBuf {
    path.ancestors()
        .find_map(|there| Some((there, resolved(there).ok()?)))
        .and_then(|(there, real)| Some(real.join(path.strip_prefix(there).ok()?)))
        .map_or_else(|| path.to_owned(), |p| p.components().collect())
}

/// `path` as its text alone resolves it: each `.` dropped, and each `..` taken back with the part
/// before it.
#[must_use]
pub fn tidy(path: &Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut out = std::path::PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// A Windows path without its `\\?\` prefix: `\\?\C:\x` is `C:\x` and `\\?\UNC\s\x` is `\\s\x`.
fn plain_form(path: &str) -> String {
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    match path.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_owned(),
        _ => path.to_owned(),
    }
}

/// The path from the folder `from` to `to`, both absolute: `../` for each step up to the folder
/// they share, then the rest of `to`, with `/` between folders as a link writes it.
#[must_use]
pub fn relative(from: &str, to: &str) -> String {
    relative_in(from, to, cfg!(windows))
}

/// `path` as a person reads it in a message: on Windows with `/` between its folders, as a link
/// names it; unchanged elsewhere.
#[must_use]
pub fn shown(path: &Path) -> String {
    link_form(&path.display().to_string(), cfg!(windows))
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
    fn a_path_a_shell_would_cut_is_quoted_in_a_command() {
        let argument = |path: &str| super::as_argument(std::path::Path::new(path));
        for path in ["/work/R&D/app", "/work/app(1)", "/work/O'Brien", "/my work"] {
            assert_eq!(argument(path), format!("\"{path}\""));
        }
        for path in ["/work/harbor-2_b", r"C:\work\harbor", "/عمل/ميناء"] {
            assert_eq!(argument(path), path);
        }
    }

    #[test]
    fn a_resolved_windows_path_reads_in_its_plain_form() {
        assert_eq!(super::plain_form(r"\\?\C:\Temp\harbor"), r"C:\Temp\harbor");
        assert_eq!(
            super::plain_form(r"\\?\UNC\server\share\x"),
            r"\\server\share\x"
        );
        assert_eq!(super::plain_form(r"\\?\Volume{1}\x"), r"\\?\Volume{1}\x");
    }

    #[test]
    fn a_link_climbs_to_the_folder_two_paths_share_whichever_form_windows_resolved_each_in() {
        assert_eq!(
            relative_in(
                r"C:\Temp\harbor\.nightshift\staging\drafts",
                r"\\?\C:\Temp\harbor\.nightshift\shifts\tidy-logs\receipts\01-a.md",
                true
            ),
            "../../shifts/tidy-logs/receipts/01-a.md"
        );
        assert_eq!(
            relative_in(
                "/work/harbor/.nightshift/staging/drafts",
                "/work/harbor/.nightshift/shifts/tidy-logs/receipts/01-a.md",
                false
            ),
            "../../shifts/tidy-logs/receipts/01-a.md"
        );
    }
}
