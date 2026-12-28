//! The files and folders a project makes again by its own commands, as its setting `disk.madeAgain`
//! lists them. Git ignores them, and a worktree is not kept for them.

use std::path::Path;

use crate::checkout::repositories;
use crate::project::site::Site;
use crate::project::workspace;
use crate::record::records;
use crate::rules::rules_loader;

/// The setting's block in the rules, and its name there.
pub const BLOCK: &str = "disk";
const LISTED: &str = "madeAgain";
/// The setting as a rule is named.
pub const SETTING: &str = "disk.madeAgain";

/// One listed entry as it is compared: its path from the top, parted by `/`, with none at the end.
/// `None` for one that is no path inside a repository.
fn plain(entry: &str) -> Option<String> {
    let path = entry.replace('\\', "/");
    let path = path.trim().trim_start_matches("./").trim_end_matches('/');
    let inside = !nightshift_domain::path_text::is_absolute(path)
        && path.split('/').all(|p| !matches!(p, "" | "." | ".."));
    inside.then(|| path.to_owned())
}

/// Whether `entry` can be listed.
///
/// # Errors
/// What is wrong with it, said of the place `at`.
pub fn usable(at: &str, entry: &str) -> Result<(), String> {
    if entry.contains(['*', '?', '[']) {
        return Err(format!(
            "{at}, {entry}, is a pattern; name the file or the folder itself by its path from the repository's top"
        ));
    }
    plain(entry).map(drop).ok_or_else(|| {
        format!(
            "{at}, {entry}, is no file or folder inside the repository; name it by its path from the repository's top"
        )
    })
}

/// What the project of the worktree record `record` makes again in that worktree's repository. In a
/// project of several, an entry that starts with a repository's folder or name is that repository's alone.
#[must_use]
pub fn of(record: &Path) -> Vec<String> {
    let Some(project) = workspace::owner_of(record) else {
        return Vec::new();
    };
    let Ok(site) = Site::open(&project, None) else {
        return Vec::new();
    };
    let listed = rules_loader::in_force(&site)
        .and_then(|rules| rules.get_in(BLOCK, LISTED))
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .unwrap_or_default();
    if listed.is_empty() {
        return Vec::new();
    }
    let top = records::field(record, "checkout")
        .and_then(|c| crate::system::fs::resolved(Path::new(&c)).ok());
    let folders: Vec<(String, bool)> = repositories::selected(&site)
        .unwrap_or_default()
        .into_iter()
        .flat_map(|repository| {
            let own = crate::system::fs::resolved(project.join(&repository.path)).ok() == top;
            [(repository.path, own), (repository.name, own)]
        })
        .collect();
    listed
        .iter()
        .filter_map(|entry| in_repository(&plain(entry)?, &folders))
        .collect()
}

/// `entry` by its path in the repository asked about, which `folders`, the project's repositories by
/// their folder and their name, marks; `None` when it is another one's.
fn in_repository(entry: &str, folders: &[(String, bool)]) -> Option<String> {
    let named = folders.iter().find_map(|(folder, own)| {
        let rest = entry.strip_prefix(folder.as_str())?.strip_prefix('/')?;
        Some((rest, *own))
    });
    match named {
        Some((rest, true)) => Some(rest.to_owned()),
        Some((_, false)) => None,
        None => Some(entry.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_that_names_a_repository_is_that_ones_alone() {
        let folders = [("web app".to_owned(), true), ("api".to_owned(), false)];
        let of = |entry: &str| in_repository(entry, &folders);
        assert_eq!(
            of("web app/out/report.json").as_deref(),
            Some("out/report.json")
        );
        assert_eq!(of("api/out"), None);
        assert_eq!(of("out").as_deref(), Some("out"));
        assert_eq!(of("apiary/out").as_deref(), Some("apiary/out"));
    }

    #[test]
    fn only_a_path_inside_the_repository_is_taken() {
        assert_eq!(plain("./evals/reports/").as_deref(), Some("evals/reports"));
        for wrong in ["", ".", "/", "../x", "a/../b", "/etc", "a//b"] {
            assert_eq!(plain(wrong), None, "{wrong}");
            assert!(usable("entry 1", wrong).is_err(), "{wrong}");
        }
        assert!(usable("entry 1", "evals/*.json").is_err());
        assert!(usable("entry 1", ".scannerwork/").is_ok());
    }
}
