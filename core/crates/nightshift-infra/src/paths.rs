//! Paths with a meaning of their own.

use std::path::Path;

/// The folder a disposable sandbox mounts its scratch space at. Nothing Nightshift keeps may live
/// there: it is gone when the sandbox ends.
const SCRATCH_ROOT: &str = "/workspace/scratch";

/// Whether `path` is a disposable scratch path.
#[must_use]
pub fn is_scratch(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_suffix('/').unwrap_or(&text);
    text == SCRATCH_ROOT || text.starts_with(&format!("{SCRATCH_ROOT}/"))
}
