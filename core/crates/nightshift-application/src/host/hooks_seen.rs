//! The hosts seen to run Nightshift's hooks: `hooks-seen` in the person's own Nightshift folder,
//! a line `host<TAB>version` for the last copy of each host that answered one, whatever folder it
//! ran in. A host that keeps no readable record of its plugins is known to run them by this alone.

use crate::system::fs;
use std::io;
use std::path::{Path, PathBuf};

const FILE: &str = "hooks-seen";

fn file() -> Option<PathBuf> {
    crate::project::paths::user_folder().map(|folder| folder.join(FILE))
}

/// The lines on record; none before the first hook.
fn lines(file: &Path) -> io::Result<Vec<String>> {
    match fs::read_to_string(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        text => Ok(text?.lines().map(str::to_owned).collect()),
    }
}

fn line(host: &str, version: &str) -> Option<String> {
    (version != crate::installed::plugin::UNKNOWN_VERSION).then(|| format!("{host}\t{version}"))
}

/// Record that a copy of `version` answered a hook of `host`. Written once for each version.
///
/// # Errors
/// The record cannot be read or written.
pub fn note(host: &str, version: &str) -> io::Result<()> {
    let (Some(file), Some(line)) = (file(), line(host, version)) else {
        return Ok(());
    };
    let mut kept = lines(&file)?;
    if kept.contains(&line) {
        return Ok(());
    }
    kept.retain(|l| l.split('\t').next() != Some(host));
    kept.push(line);
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    crate::system::write::replace(&file, &format!("{}\n", kept.join("\n")))
}

/// Whether a copy of `version` was seen to answer a hook of `host`.
#[must_use]
pub fn ran(host: &str, version: &str) -> bool {
    line(host, version)
        .zip(file())
        .is_some_and(|(line, file)| lines(&file).is_ok_and(|kept| kept.contains(&line)))
}
