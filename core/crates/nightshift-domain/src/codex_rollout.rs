//! How Codex names the record of a conversation, its rollout, and the two forms it keeps one in: plain
//! while the conversation is used, packed once it is old. It unpacks one again before it writes to it.

use std::path::{Path, PathBuf};

use crate::agent_sessions::is_id;

/// The folders of a Codex home that hold rollouts, in folders for each day.
pub const KEEPS: [&str; 2] = ["sessions", "archived_sessions"];

const BEGINS: &str = "rollout-";
const PLAIN: &str = ".jsonl";
const PACKED: &str = ".jsonl.zst";
/// The length of a conversation's id, which ends the name.
const ID_LENGTH: usize = 36;

/// The name without what every rollout's name begins and ends with.
fn stem(name: &str) -> Option<&str> {
    let rest = name.strip_prefix(BEGINS)?;
    rest.strip_suffix(PACKED)
        .or_else(|| rest.strip_suffix(PLAIN))
}

/// The conversation whose rollout has the file name `name`, in either form.
#[must_use]
pub fn thread_of(name: &str) -> Option<&str> {
    let stem = stem(name)?;
    let id = stem.get(stem.len().checked_sub(ID_LENGTH)?..)?;
    is_id(id).then_some(id)
}

/// Whether a file named `name` is the rollout of the conversation `thread`, in either form.
#[must_use]
pub fn is_of(name: &str, thread: &str) -> bool {
    stem(name)
        .and_then(|stem| stem.strip_suffix(thread))
        .is_some_and(|moment| moment.ends_with('-'))
}

/// Whether the file at `path` is a packed record.
#[must_use]
pub fn is_packed(path: &Path) -> bool {
    path.to_string_lossy().ends_with(PACKED)
}

/// `path` as the record is named in its plain form, which stays its name whatever form it has.
#[must_use]
pub fn plain_form(path: &Path) -> PathBuf {
    if is_packed(path) {
        path.with_extension("")
    } else {
        path.to_path_buf()
    }
}

/// `path` as the record is named in its packed form; `None` for a file that is never packed.
#[must_use]
pub fn packed_form(path: &Path) -> Option<PathBuf> {
    let plain = plain_form(path);
    plain
        .to_string_lossy()
        .ends_with(PLAIN)
        .then(|| plain.with_extension(&PACKED[1..]))
}
