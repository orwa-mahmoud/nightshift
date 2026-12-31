//! Where a program is, as the system finds it.

use std::path::{Path, PathBuf};

/// The program to start for `program`: on Windows a bare name is spelled as the file `PATH` and
/// `PATHEXT` find (`codex.cmd`, `claude.exe`), which is what the discovery found; elsewhere, and
/// for a path, the program as given.
#[must_use]
pub fn invocable(program: &str) -> String {
    if cfg!(windows) && !program.contains(['/', '\\']) {
        if let Some(found) = on_path(program) {
            return found.display().to_string();
        }
    }
    program.to_owned()
}

/// The full path of `bin` on `PATH`, as `command -v` finds it; on Windows also as `bin` with each
/// extension `PATHEXT` names (`claude.exe`, an npm `codex.cmd`).
#[must_use]
pub fn on_path(bin: &str) -> Option<PathBuf> {
    all_on_path(bin).into_iter().next()
}

/// Every place `bin` is on `PATH`, first match first. A path is itself, when it can be run.
#[must_use]
pub fn all_on_path(bin: &str) -> Vec<PathBuf> {
    if bin.is_empty() {
        return Vec::new();
    }
    if bin.contains(['/', '\\']) {
        let path = PathBuf::from(bin);
        return is_executable(&path).then_some(path).into_iter().collect();
    }
    let names: Vec<String> = std::iter::once(bin.to_owned())
        .chain(
            windows_extensions()
                .into_iter()
                .map(|ext| format!("{bin}{ext}")),
        )
        .collect();
    let Some(paths) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for dir in std::env::split_paths(&paths) {
        for name in &names {
            let path = dir.join(name);
            if is_executable(&path) && !found.iter().any(|seen| seen == &path) {
                found.push(path);
            }
        }
    }
    found
}

/// The extensions Windows runs a bare program name with, from `PATHEXT`; none elsewhere.
fn windows_extensions() -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned())
        .split(';')
        .filter(|e| !e.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}
