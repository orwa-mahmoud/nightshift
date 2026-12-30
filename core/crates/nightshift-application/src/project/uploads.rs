//! The files a person gives a conversation, each in a folder of its own under the conversation's.
//! One is written as it arrives, never held whole, and has its name only once all of it is there.

use crate::system::fs;
use std::io::{self, ErrorKind, Read, Write as _};
use std::path::{Path, PathBuf};

/// The name an upload is written under until all of it has arrived.
const ARRIVING: &str = ".arriving";
/// How much of an upload is read at a time.
const PIECE: usize = 64 * 1024;

/// What became of an upload.
pub enum Kept {
    /// It is there whole, at this place, with this many bytes.
    Whole(PathBuf, u64),
    /// It passed the limit after this many bytes, and nothing of it is kept.
    TooLarge(u64),
}

/// Writes `body` to `arriving` a piece at a time. Answers the bytes written, or, as soon as they
/// pass `limit`, the bytes read so far as the refusal.
fn write_arriving(
    arriving: &Path,
    body: &mut dyn Read,
    limit: Option<u64>,
) -> io::Result<Result<u64, u64>> {
    let mut file = fs::File::create(arriving)?;
    let mut piece = vec![0_u8; PIECE];
    let mut total: u64 = 0;
    loop {
        let n = body.read(&mut piece)?;
        if n == 0 {
            break;
        }
        total += u64::try_from(n).unwrap_or(u64::MAX);
        if limit.is_some_and(|max| total > max) {
            return Ok(Err(total));
        }
        file.write_all(&piece[..n])?;
    }
    file.flush()?;
    Ok(Ok(total))
}

/// Keep what `body` gives as the file `name` in the new folder `dir`, unless it passes `limit`.
///
/// # Errors
/// What failed and in which folder; nothing of the upload is kept.
pub fn keep(
    dir: &Path,
    name: &str,
    body: &mut dyn Read,
    limit: Option<u64>,
) -> Result<Kept, String> {
    let failed = |what: &str, e: io::Error| format!("{what} {} failed: {e}", dir.display());
    fs::create_dir_all(dir).map_err(|e| failed("making", e))?;
    let arriving = dir.join(ARRIVING);
    let total = match write_arriving(&arriving, body, limit) {
        Ok(Ok(total)) => total,
        Ok(Err(total)) => {
            fs::remove_dir_all(dir).map_err(|e| failed("removing", e))?;
            return Ok(Kept::TooLarge(total));
        }
        Err(e) => {
            if let Err(cleanup) = fs::remove_dir_all(dir) {
                eprintln!(
                    "ns ui: an upload to {} that failed was not cleared: {cleanup}",
                    dir.display()
                );
            }
            return Err(failed("writing an upload in", e));
        }
    };
    let path = dir.join(name);
    fs::rename(&arriving, &path).map_err(|e| failed("naming an upload in", e))?;
    Ok(Kept::Whole(path, total))
}

/// Remove an upload's folder; one that is gone already is no failure.
///
/// # Errors
/// The folder could not be removed; the message names it.
pub fn remove(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(format!("removing {} failed: {e}", dir.display()))
        }
        _ => Ok(()),
    }
}

/// A kept file, whole; `None` when it is gone.
///
/// # Errors
/// The file is there and cannot be read; the message names it.
pub fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("reading {} failed: {e}", path.display())),
    }
}
