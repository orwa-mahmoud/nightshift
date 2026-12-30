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
    if bin.is_empty() {
        return None;
    }
    if bin.contains(['/', '\\']) {
        let path = PathBuf::from(bin);
        return is_executable(&path).then_some(path);
    }
    let names: Vec<String> = std::iter::once(bin.to_owned())
        .chain(
            windows_extensions()
                .into_iter()
                .map(|ext| format!("{bin}{ext}")),
        )
        .collect();
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            names
                .iter()
                .map(|name| dir.join(name))
                .find(|p| is_executable(p))
        })
    })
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
