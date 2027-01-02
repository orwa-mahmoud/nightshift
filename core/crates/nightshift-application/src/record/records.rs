//! Small `field=value` records the runtime keeps under `runtime/`.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::project::state_dir::is_plain_file;
use crate::system::lock::{PidLock, SHORT_WAIT};
use crate::system::write;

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
/// As [`set_each`].
pub fn set(path: &Path, field: &str, value: &str) -> std::io::Result<()> {
    set_each(path, &[(field, value)])
}

/// [`set`], for several fields in one write. One process at a time changes a record, so none writes
/// back what another has changed since.
///
/// # Errors
/// The record is a link, it cannot be read or written, or another process keeps it too long.
pub fn set_each(path: &Path, fields: &[(&str, &str)]) -> std::io::Result<()> {
    refuse_link(path)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let lock = path.with_file_name(format!(".{name}.lock"));
    let _held = PidLock::acquire(&lock, SHORT_WAIT).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("{} could not be taken to change the record", lock.display()),
        )
    })?;
    put(path, fields)
}

/// [`set`], for a record whose folder may be filed meanwhile: the folder is never made again. It
/// takes no lock, which would make the folder, so its callers keep other writers out themselves.
///
/// # Errors
/// The record is a link, it cannot be read or written, or its folder is not there.
pub fn set_where_kept(path: &Path, field: &str, value: &str) -> std::io::Result<()> {
    refuse_link(path)?;
    put(path, &[(field, value)])
}

fn refuse_link(path: &Path) -> std::io::Result<()> {
    if path.is_link() {
        return Err(std::io::Error::other(format!(
            "{} is a link",
            path.display()
        )));
    }
    Ok(())
}

/// Write the record at `path` again with `fields` in place of what it said of them.
fn put(path: &Path, fields: &[(&str, &str)]) -> std::io::Result<()> {
    let is_set = |line: &str| {
        line.split_once('=')
            .is_some_and(|(name, _)| fields.iter().any(|(field, _)| *field == name))
    };
    let mut text: String = write::text_to_change(path)?
        .split_terminator('\n')
        .filter(|line| !is_set(line))
        .fold(String::new(), |out, line| out + line + "\n");
    for (field, value) in fields {
        for part in [*field, "=", *value, "\n"] {
            text.push_str(part);
        }
    }
    write::replace(path, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_writers_at_once_lose_nothing_of_each_other() {
        const EACH: usize = 40;
        let dir = crate::system::env::temp_dir()
            .join(format!("ns-records-{}", crate::system::env::process_id()));
        let record = dir.join("shift-worktree");
        std::thread::scope(|scope| {
            for writer in ["one", "two"] {
                let record = &record;
                scope.spawn(move || {
                    for n in 0..EACH {
                        set(record, &format!("{writer}{n}"), "kept").expect("written");
                    }
                });
            }
        });
        let lost: Vec<String> = ["one", "two"]
            .iter()
            .flat_map(|writer| (0..EACH).map(move |n| format!("{writer}{n}")))
            .filter(|name| field(&record, name).is_none())
            .collect();
        fs::remove_dir_all(&dir).expect("removed");
        assert!(lost.is_empty(), "{lost:?}");
    }
}
