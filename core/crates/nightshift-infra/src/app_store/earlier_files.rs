//! What earlier versions of the app kept as files, brought into the store once.

use std::path::{Path, PathBuf};

use rusqlite::params;

use super::{failed, SqliteStore};
use nightshift_domain::ports::app_store::SETTINGS;

/// The files earlier versions kept in the app folder.
pub(super) const SETTINGS_FILE: &str = "settings.json";
pub(super) const SESSIONS_FOLDER: &str = "sessions";
pub(super) const TRANSCRIPTS_FOLDER: &str = "transcripts";

/// Where the files the store was first filled from are kept afterwards.
pub(super) const IMPORTED: &str = "before-app-db";

/// An earlier version's file, read whole.
fn read_earlier(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("reading {} failed: {e}", path.display()))
}

/// The files in `dir` with `extension`, each with its stem, sorted; none when `dir` is absent.
fn listed(dir: &Path, extension: &str) -> Result<Vec<(String, PathBuf)>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("listing {} failed: {e}", dir.display())),
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| format!("listing {} failed: {e}", dir.display()))?
            .path();
        if path.extension().is_none_or(|x| x != extension) {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            found.push((stem.to_owned(), path));
        }
    }
    found.sort();
    Ok(found)
}

/// One conversation's history from an earlier file, unless the store already holds one for it.
fn import_transcript(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
    path: &Path,
    write: &impl Fn(rusqlite::Error) -> String,
) -> Result<(), String> {
    let held: i64 = tx
        .query_row(
            "SELECT count(*) FROM transcripts WHERE session = ?1",
            [id],
            |r| r.get(0),
        )
        .map_err(write)?;
    if held == 0 {
        tx.execute(
            "INSERT INTO transcripts (session, text) VALUES (?1, ?2)",
            params![id, read_earlier(path)?],
        )
        .map_err(write)?;
    }
    Ok(())
}

/// Each brought-in file or folder that exists, moved under its name into `kept`.
fn keep_imported<const N: usize>(kept: &Path, files: [(PathBuf, &str); N]) -> Result<(), String> {
    std::fs::create_dir_all(kept)
        .map_err(|e| format!("creating {} failed: {e}", kept.display()))?;
    for (from, name) in files {
        if from.exists() {
            let to = kept.join(name);
            std::fs::rename(&from, &to).map_err(|e| {
                format!("moving {} to {} failed: {e}", from.display(), to.display())
            })?;
        }
    }
    Ok(())
}

impl SqliteStore {
    /// Bring in what an earlier version kept as files in `folder`, once: the settings, each
    /// conversation's record and its history. The files are then moved into a folder of their
    /// own beside the store, so nothing is deleted and nothing is read twice.
    pub(super) fn import_files(&mut self, folder: &Path) -> Result<(), String> {
        let settings = folder.join(SETTINGS_FILE);
        let sessions = folder.join(SESSIONS_FOLDER);
        let transcripts = folder.join(TRANSCRIPTS_FOLDER);
        if !settings.is_file() && !sessions.is_dir() && !transcripts.is_dir() {
            return Ok(());
        }
        let file = self.file.clone();
        let tx = self
            .conn
            .transaction()
            .map_err(failed(&file, "start bringing in earlier files"))?;
        let write = failed(&file, "bring in an earlier file");
        if settings.is_file() {
            tx.execute(
                "INSERT OR IGNORE INTO preferences (key, value) VALUES (?1, ?2)",
                params![SETTINGS, read_earlier(&settings)?],
            )
            .map_err(&write)?;
        }
        for (id, path) in listed(&sessions, "json")? {
            tx.execute(
                "INSERT OR IGNORE INTO sessions (id, record) VALUES (?1, ?2)",
                params![id, read_earlier(&path)?],
            )
            .map_err(&write)?;
        }
        for (id, path) in listed(&transcripts, "md")? {
            import_transcript(&tx, &id, &path, &write)?;
        }
        tx.commit().map_err(&write)?;
        keep_imported(
            &folder.join(IMPORTED),
            [
                (settings, SETTINGS_FILE),
                (sessions, SESSIONS_FOLDER),
                (transcripts, TRANSCRIPTS_FOLDER),
            ],
        )
    }
}
