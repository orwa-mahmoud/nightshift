//! Small `field=value` records the runtime keeps under `run/`.

use std::fs;
use std::path::Path;

use crate::state_dir::is_plain_file;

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
    Some(line.strip_suffix('\r').unwrap_or(line).to_owned())
}
