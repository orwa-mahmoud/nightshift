//! The records that agents write of their conversations, each in the form it has now: Codex packs one
//! that is old and unpacks it when the conversation goes on, so a path that was kept may name the other
//! form.

use std::io::{self, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use nightshift_domain::codex_rollout::{packed_form, plain_form};
pub use nightshift_domain::ports::agent_records::OpenRecord;

use super::fs::OnDisk as _;
use super::ports;

/// Where the record at `path` is now. Where both forms are, the plain one: only that one is written to.
/// `path` itself when neither is there.
#[must_use]
pub fn kept(path: &Path) -> PathBuf {
    [Some(plain_form(path)), packed_form(path)]
        .into_iter()
        .flatten()
        .find(|form| is_file(form))
        .unwrap_or_else(|| path.to_path_buf())
}

fn is_file(path: &Path) -> bool {
    path.holds_file() && !path.is_link()
}

/// Whether the record at `path` is there in either form, as a file and not as a link.
#[must_use]
pub fn is_kept(path: &Path) -> bool {
    is_file(&kept(path))
}

/// Open the record at `path`, in whatever form it is.
///
/// # Errors
/// It is there in neither form, or cannot be read.
pub fn open(path: &Path) -> io::Result<Box<dyn OpenRecord>> {
    let records = &ports().agent_records;
    match records.open(&kept(path)) {
        // Its form changed after it was looked for.
        Err(e) if e.kind() == io::ErrorKind::NotFound => records.open(&kept(path)),
        opened => opened,
    }
}

/// How far the record at `path` has grown, in bytes; none when it is not there or cannot be read.
#[must_use]
pub fn written(path: &Path) -> u64 {
    length(path).unwrap_or(0)
}

/// How much the agent wrote in the record at `path`, in bytes, whatever form it is in.
///
/// # Errors
/// As [`open`].
pub fn length(path: &Path) -> io::Result<u64> {
    open(path)?.seek(SeekFrom::End(0))
}
