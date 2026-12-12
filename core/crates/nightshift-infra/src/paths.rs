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

/// Whether `path` is a disposable scratch path.
#[must_use]
pub fn is_scratch(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_suffix('/').unwrap_or(&text);
    text == SCRATCH_ROOT || text.starts_with(&format!("{SCRATCH_ROOT}/"))
}

/// The path from the folder `from` to `to`, both absolute: `../` for each step up to the folder
/// they share, then the rest of `to`.
#[must_use]
pub fn relative(from: &str, to: &str) -> String {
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
