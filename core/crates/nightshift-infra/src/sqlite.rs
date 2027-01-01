//! The SQLite files `ns` keeps in the person's own data folder, outside every workspace and Git:
//! with short writes. Only `ns` writes them.

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

/// How long a write waits for another writer before it gives up.
const BUSY_WAIT: Duration = Duration::from_secs(5);

/// Open, or create, the database at `path` with the folder above it, for several users at once: in
/// WAL mode, so a reader never waits long on a writer.
///
/// # Errors
/// The folder cannot be created or the file is not a database this build can open, with the path.
pub fn open(path: &Path) -> Result<Connection, String> {
    connect(path, "WAL")
}

/// Open, or create, the database at `path` with the folder above it, for a caller that holds it
/// alone. WAL mode makes and removes two files beside the database for each such user, also one
/// that only reads; without it, reading writes nothing.
///
/// # Errors
/// As [`open`].
pub fn open_alone(path: &Path) -> Result<Connection, String> {
    let conn = connect(path, "DELETE")?;
    // A large answer is put in order in memory, not in a file.
    conn.pragma_update(None, "temp_store", "MEMORY")
        .map_err(|e| failed(path, &e))?;
    Ok(conn)
}

/// Open the database at `path`, which another program keeps, only to read it: as it stands in its own
/// file, without what that program has still to write there from the one beside it. Any other way of
/// opening it makes files beside it or writes to them.
///
/// # Errors
/// The file is not there, or is no database.
pub fn open_anothers(path: &Path) -> Result<Connection, String> {
    let address = format!(
        "file:{}?immutable=1",
        path.to_string_lossy()
            .replace('%', "%25")
            .replace('?', "%3f")
            .replace('#', "%23")
    );
    let how = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    Connection::open_with_flags(address, how).map_err(|e| failed(path, &e))
}

fn failed(path: &Path, e: &rusqlite::Error) -> String {
    format!("opening {} failed: {e}", path.display())
}

fn connect(path: &Path, journal: &str) -> Result<Connection, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("creating {} failed: {e}", dir.display()))?;
    }
    let failed = |e: rusqlite::Error| failed(path, &e);
    let conn = Connection::open(path).map_err(failed)?;
    conn.busy_timeout(BUSY_WAIT).map_err(failed)?;
    conn.pragma_update(None, "journal_mode", journal)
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
