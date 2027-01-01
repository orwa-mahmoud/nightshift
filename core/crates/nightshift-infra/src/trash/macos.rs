//! The Trash of macOS, through the system's own file manager library, which a script of the system's
//! calls: each thing keeps where it was, for "Put Back".

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::top_of_disk;

const SCRIPT: &str = include_str!("macos.js");
const RUNNER: &str = "/usr/bin/osascript";
/// The folder at the top of every other disk that has a Trash.
const ON_A_DISK: &str = ".Trashes";
/// Moving is a renaming, so this is only reached when the system does not answer.
const PATIENCE: Duration = Duration::from_mins(2);
const MOST_SAID: usize = 4 * 1024 * 1024;

/// The disk of the person's own folder has a Trash, and any other that the system made one on.
pub fn takes(path: &Path) -> bool {
    let Some(top) = top_of_disk(path) else {
        return false;
    };
    let home = std::env::home_dir().and_then(|home| top_of_disk(&home));
    home.as_ref() == Some(&top) || top.join(ON_A_DISK).is_dir()
}

pub fn put(sets: &[Vec<PathBuf>]) -> Vec<io::Result<()>> {
    match run(sets) {
        Ok(answers) => answers
            .into_iter()
            .map(|why| why.map_or(Ok(()), |why| Err(io::Error::other(why))))
            .collect(),
        Err(why) => sets
            .iter()
            .map(|_| Err(io::Error::other(why.clone())))
            .collect(),
    }
}

/// Why each set stayed; `None` for one that went.
fn run(sets: &[Vec<PathBuf>]) -> Result<Vec<Option<String>>, String> {
    let given = serde_json::to_string(sets).map_err(|e| format!("a path is no text: {e}"))?;
    let mut script = Command::new(RUNNER);
    script.args(["-l", "JavaScript", "-e", SCRIPT, &given]);
    let done = crate::process::run_bounded(script, PATIENCE, MOST_SAID)
        .map_err(|e| format!("{RUNNER} did not start: {e}"))?;
    serde_json::from_slice::<Vec<Option<String>>>(&done.stdout)
        .ok()
        .filter(|answers| answers.len() == sets.len())
        .ok_or_else(|| {
            let said = String::from_utf8_lossy(&done.stderr);
            format!("the system moved nothing it told of: {}", said.trim())
        })
}
