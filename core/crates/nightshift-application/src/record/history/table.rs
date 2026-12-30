//! The history index of filed shifts: its table, and a link to it from each filed receipts index.

use crate::system::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::history;

use crate::project::paths::relative;
use crate::project::state_dir::{files_below, is_plain_file};
use crate::system::write;

/// Put `text` into `file` unless it already holds it. Empty text is refused.
fn put(file: &Path, text: &str) -> io::Result<()> {
    if text.is_empty() {
        return Err(io::Error::other(format!(
            "nothing to write to {}",
            file.display()
        )));
    }
    if fs::read_to_string(file).is_ok_and(|now| now == text) {
        return Ok(());
    }
    write::replace(file, text)
}

/// Every filed shift's receipts index under the archive.
#[must_use]
pub fn filed_indexes(root: &Path) -> Vec<PathBuf> {
    files_below(root)
        .map(|entry| entry.path())
        .filter(|path| path.ends_with("receipts/README.md") && is_plain_file(path))
        .collect()
}

/// Rewrite the history table at the top of `history-index.md`, and link every filed shift's
/// receipts index to it. Nothing when there is no history index.
///
/// # Errors
/// A page could not be written.
pub fn history_table(root: &Path) -> io::Result<()> {
    let file = root.join(nightshift_domain::layout::HISTORY_INDEX_FILE);
    if !is_plain_file(&file) {
        return Ok(());
    }
    put(&file, &history::table(&fs::read_to_string(&file)?))?;
    for index in filed_indexes(root) {
        let text = fs::read_to_string(&index)?;
        if text.is_empty() || text.contains("history-index.md") {
            continue;
        }
        let dir = index.parent().map_or_default(|d| d.display().to_string());
        let link = format!(
            "[All shifts]({})",
            relative(&dir, &file.display().to_string())
        );
        let mut lines = text.split_terminator('\n');
        let mut out = format!("{}\n\n{link}\n", lines.next().unwrap_or(""));
        for line in lines {
            out.push_str(line);
            out.push('\n');
        }
        put(&index, &out)?;
    }
    Ok(())
}
