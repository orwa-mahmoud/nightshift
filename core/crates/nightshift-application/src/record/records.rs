//! Small `field=value` records the runtime keeps under `runtime/`.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::project::state_dir::is_plain_file;

/// The value of the first `field=` line of a record, without a trailing carriage return; `None`
/// when the record is missing, a link, or has no such line with a value.
#[must_use]
pub fn field(path: &Path, field: &str) -> Option<String> {
    if !is_plain_file(path) {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let prefix = format!("{field}=");
    text.lines()
        .find_map(|line| {
            let value = line.strip_prefix(&prefix)?.replace('\r', "");
            Some(value)
        })
        .filter(|value| !value.is_empty())
}

/// The first line of a record, without its line ending.
#[must_use]
pub fn first_line(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let line = text.lines().next().unwrap_or_default();
    Some(nightshift_domain::line_ends::bare(line).to_owned())
}

/// Set `field` in a record: every earlier line for it goes, and the new one is added at the end.
/// The record's folder is made when it is not there.
///
/// # Errors
/// The record is a link, or it could not be written.
pub fn set(path: &Path, field: &str, value: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|_| !path.is_link()) {
        fs::create_dir_all(parent)?;
    }
    set_where_kept(path, field, value)
}

/// [`set`], for a record whose folder may be filed meanwhile: the folder is never made again.
///
/// # Errors
/// As [`set`], or the folder is not there.
pub fn set_where_kept(path: &Path, field: &str, value: &str) -> std::io::Result<()> {
    if path.is_link() {
        return Err(std::io::Error::other(format!(
            "{} is a link",
            path.display()
        )));
    }
    let prefix = format!("{field}=");
    let mut text: String = fs::read_to_string(path)
        .unwrap_or_default()
        .split_terminator('\n')
        .filter(|line| !line.starts_with(&prefix))
        .fold(String::new(), |out, line| out + line + "\n");
    for part in [field, "=", value, "\n"] {
        text.push_str(part);
    }
    crate::system::write::replace(path, &text)
}
