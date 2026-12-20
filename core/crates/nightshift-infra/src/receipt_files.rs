//! The runtime's writes to receipts. Each keeps the receipt's modification time: the time says
//! when the model last wrote it, which is how the pulse tells which item is being worked.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::receipt_text;

use crate::revise::{revise, Revised};
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::write;

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Replace `file`'s text and give it back the modification time it had.
///
/// # Errors
/// The file could not be read, written or re-timed.
pub fn rewrite_keeping_time(file: &Path, text: &str) -> io::Result<()> {
    let when = fs::metadata(file)?.modified()?;
    write::replace(file, text)?;
    fs::File::options()
        .write(true)
        .open(file)?
        .set_modified(when)
}

/// Replace `file`'s text, which read `seen`, and give it back the modification time it had. Lines
/// added to it since are kept, after the new text; one changed otherwise stays as it is.
///
/// # Errors
/// The file could not be read, written or re-timed.
pub fn revise_keeping_time(file: &Path, seen: &str, text: &str) -> io::Result<Revised> {
    let when = fs::metadata(file)?.modified()?;
    let revised = revise(file, seen.as_bytes(), Some(text.as_bytes()))?;
    if revised == Revised::Done {
        fs::File::options()
            .write(true)
            .open(file)?
            .set_modified(when)?;
    }
    Ok(revised)
}

/// Set the generated block `name` in a receipt to `body`.
///
/// # Errors
/// The receipt is not a plain file, or the write failed.
pub fn write_block(receipt: &Path, name: &str, body: &str) -> io::Result<()> {
    if !is_plain_file(receipt) {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} is not a receipt file", receipt.display()),
        ));
    }
    let text = fs::read_to_string(receipt)?;
    rewrite_keeping_time(receipt, &receipt_text::write_block(&text, name, body))
}

/// Replace every literal `old` with `new` in a file that holds it.
///
/// # Errors
/// The write failed.
pub fn replace_links(file: &Path, old: &str, new: &str) -> io::Result<()> {
    let text = fs::read_to_string(file)?;
    if !text.contains(old) {
        return Ok(());
    }
    rewrite_keeping_time(file, &receipt_text::replace_links(&text, old, new))
}

fn holds_a_file(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        match entry.file_type() {
            Ok(t) if t.is_dir() => holds_a_file(&entry.path()),
            Ok(t) => t.is_file() && !hidden,
            Err(_) => false,
        }
    })
}

/// An item's evidence folder, named after its receipt beside it, when it holds a file.
#[must_use]
pub fn evidence_dir(receipts: &Path, name: &str) -> Option<PathBuf> {
    let dir = receipts.join(name.strip_suffix(".md").unwrap_or(name));
    (is_plain_folder(&dir) && holds_a_file(&dir)).then_some(dir)
}

/// An index row's Receipt cell: the receipt, and its evidence folder when it holds anything. One
/// not written yet is named without a link, which would open nothing.
#[must_use]
pub fn cell(receipts: &Path, name: &str) -> String {
    let mut out = if receipts.join(name).exists() {
        format!("[./{name}](./{name})")
    } else {
        format!("`{name}`")
    };
    if evidence_dir(receipts, name).is_some() {
        out.push_str(" · [evidence](./");
        out.push_str(name.strip_suffix(".md").unwrap_or(name));
        out.push_str("/)");
    }
    out
}

/// After a receipt is renamed, carry its evidence folder to the new name and repoint the
/// receipt's links into it.
///
/// # Errors
/// The new name is taken, or a move or write failed.
pub fn evidence_move(receipts: &Path, old: &str, new: &str) -> io::Result<()> {
    let (old, new) = (
        old.strip_suffix(".md").unwrap_or(old),
        new.strip_suffix(".md").unwrap_or(new),
    );
    if !is_plain_folder(&receipts.join(old)) {
        return Ok(());
    }
    let dest = receipts.join(new);
    if dest.exists() || is_link(&dest) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is taken", dest.display()),
        ));
    }
    fs::rename(receipts.join(old), &dest)?;
    let receipt = receipts.join(format!("{new}.md"));
    if !is_plain_file(&receipt) {
        return Ok(());
    }
    let first = replace_links(&receipt, &format!("](./{old}/"), &format!("](./{new}/"));
    let second = replace_links(&receipt, &format!("]({old}/"), &format!("]({new}/"));
    first.and(second)
}

fn pages(receipts: &Path, keep: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(receipts).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name().is_some_and(|n| keep(&n.to_string_lossy())) && is_plain_file(p)
            })
            .collect()
    });
    out.sort();
    out
}

/// After a rename, morning pages link the receipt by its new name, and every page links the
/// evidence folder by its new name.
///
/// # Errors
/// A page could not be rewritten; every page is still tried.
pub fn relink(receipts: &Path, old: &str, new: &str) -> io::Result<()> {
    let md = |n: &str| Path::new(n).extension().is_some_and(|e| e == "md");
    let mut result = Ok(());
    for page in pages(receipts, |n| n.starts_with("morning-") && md(n)) {
        result = result.and(replace_links(
            &page,
            &format!("(./{old})"),
            &format!("(./{new})"),
        ));
    }
    let (old, new) = (
        old.strip_suffix(".md").unwrap_or(old),
        new.strip_suffix(".md").unwrap_or(new),
    );
    for page in pages(receipts, md) {
        result = result.and(replace_links(
            &page,
            &format!("(./{old}/"),
            &format!("(./{new}/"),
        ));
    }
    result
}

/// Note in a receipt which label it belongs to, recording a renumber or retitle once the label
/// moved since.
///
/// # Errors
/// The write failed.
pub fn track_label(receipt: &Path, label: &str, day: &str) -> io::Result<()> {
    if !is_plain_file(receipt) {
        return Ok(());
    }
    let text = fs::read_to_string(receipt)?;
    match receipt_text::track_label(&text, label, day) {
        Some(next) => rewrite_keeping_time(receipt, &next),
        None => Ok(()),
    }
}
