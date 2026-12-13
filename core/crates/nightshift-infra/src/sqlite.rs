//! The SQLite files `ns` keeps in the person's own data folder, outside every workspace and Git:
//! opened in WAL mode with short writes, so a reader never waits long on a writer. Only `ns`
//! writes them.

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

/// How long a write waits for another writer before it gives up.
const BUSY_WAIT: Duration = Duration::from_secs(5);

/// Open, or create, the database at `path` with the folder above it.
///
/// # Errors
/// The folder cannot be created or the file is not a database this build can open, with the path.
pub fn open(path: &Path) -> Result<Connection, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("creating {} failed: {e}", dir.display()))?;
    }
    let failed = |e: rusqlite::Error| format!("opening {} failed: {e}", path.display());
    let conn = Connection::open(path).map_err(failed)?;
    conn.busy_timeout(BUSY_WAIT).map_err(failed)?;
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(failed)?;
    conn.pragma_update(None, "synchronous", "NORMAL")
        .map_err(failed)?;
    Ok(conn)
}

/// A database's files: itself and the two WAL mode keeps beside it.
#[must_use]
pub fn files(path: &Path) -> [std::path::PathBuf; 3] {
    let beside = |suffix: &str| {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        path.with_file_name(name)
    };
    [path.to_path_buf(), beside("-wal"), beside("-shm")]
}
