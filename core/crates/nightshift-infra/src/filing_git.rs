//! What Git sees of a shift before and after its folder is filed, so a record the project keeps
//! private where it is live never shows up as a new file in the archive.

use std::path::{Path, PathBuf};

use crate::git::{exchange, toplevel};
use crate::site::Site;

/// `git check-ignore` found nothing ignored.
const NONE_IGNORED: i32 = 1;

/// The repositories that may hold the state folder: its own, and the project's around it.
fn repositories(site: &Site) -> Vec<PathBuf> {
    let root = site.state().root();
    let mut out: Vec<PathBuf> = [Some(root), root.parent()]
        .into_iter()
        .flatten()
        .filter(|dir| dir.is_dir())
        .filter_map(toplevel)
        .collect();
    out.dedup();
    out
}

/// For each of `paths`, whether Git ignores it in the repository at `top`, tracked or not.
fn ignored(top: &Path, paths: &[String]) -> Result<Vec<bool>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let input = paths.join("\0") + "\0";
    let (_, out) = exchange(
        top,
        &["check-ignore", "--no-index", "-z", "--stdin"],
        input.as_bytes(),
        |code| code == 0 || code == NONE_IGNORED,
    )?;
    let named: std::collections::HashSet<String> = String::from_utf8_lossy(&out)
        .split('\0')
        .map(str::to_owned)
        .collect();
    Ok(paths.iter().map(|p| named.contains(p)).collect())
}

/// The places in `moves`, each a file's path now and its path to come, that Git would see at the
/// new path and ignores at the present one. Empty outside any repository.
///
/// # Errors
/// Git could not say.
pub fn newly_visible(site: &Site, moves: &[(PathBuf, PathBuf)]) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for top in repositories(site) {
        // A repository names its folder with every link resolved, and the records as they are
        // reached: both are spelled from the state folder's own place in it.
        let root = crate::paths::resolved(site.state().root()).map_err(|e| e.to_string())?;
        let top = crate::paths::resolved(&top).map_err(|e| e.to_string())?;
        let inside = |p: &PathBuf| -> Option<String> {
            let rel = p.strip_prefix(site.state().root()).ok()?;
            let full = root.join(rel);
            full.strip_prefix(&top)
                .ok()
                .map(|r| r.to_string_lossy().replace('\\', "/"))
        };
        let pairs: Vec<(usize, String, String)> = moves
            .iter()
            .enumerate()
            .filter_map(|(at, (from, to))| Some((at, inside(from)?, inside(to)?)))
            .collect();
        let of = |pick: fn(&(usize, String, String)) -> &String| -> Vec<String> {
            pairs.iter().map(|p| pick(p).clone()).collect()
        };
        let (now, then) = (ignored(&top, &of(|p| &p.1))?, ignored(&top, &of(|p| &p.2))?);
        out.extend(
            pairs
                .iter()
                .zip(now.into_iter().zip(then))
                .filter(|(_, (now, then))| *now && !then)
                .map(|((at, _, _), _)| *at),
        );
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}
