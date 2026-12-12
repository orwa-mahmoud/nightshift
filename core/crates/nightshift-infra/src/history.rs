//! The history index of filed shifts: its table, and a link to it from each filed receipts index.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::history;

use crate::paths::relative;
use crate::state_dir::is_plain_file;
use crate::write;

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

fn filed_indexes(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file()
                && path.file_name().is_some_and(|n| n == "README.md")
                && path
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|n| n == "receipts")
            {
                out.push(path);
            }
        }
    }
    out
}

/// Rewrite the history table at the top of `history-index.md`, and link every filed shift's
/// receipts index to it. Nothing when there is no history index.
///
/// # Errors
/// A page could not be written.
pub fn history_table(root: &Path) -> io::Result<()> {
    let file = root.join("history-index.md");
    if !is_plain_file(&file) {
        return Ok(());
    }
    put(&file, &history::table(&fs::read_to_string(&file)?))?;
    for index in filed_indexes(root) {
        let text = fs::read_to_string(&index)?;
        if text.is_empty() || text.contains("history-index.md") {
            continue;
        }
        let dir = index
            .parent()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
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
