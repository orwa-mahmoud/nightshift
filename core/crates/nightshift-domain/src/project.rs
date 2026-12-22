//! A project as the app names it: a stable id for its folder, safe in a URL, and the folder's own
//! name on either path style.

use sha2::{Digest, Sha256};

/// How many characters of the digest an id keeps.
const ID_LENGTH: usize = 12;

/// The id of the project at `path`: the first characters of its SHA-256 in URL-safe base64.
#[must_use]
pub fn id(path: &str) -> String {
    let digest = Sha256::digest(path.as_bytes());
    crate::base64::encode_url(&digest)
        .chars()
        .take(ID_LENGTH)
        .collect()
}

/// The folder's own name, whichever separator the path uses; the path itself when it has none.
#[must_use]
pub fn name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
    if base.is_empty() {
        path.to_owned()
    } else {
        base.to_owned()
    }
}

/// What each project of `paths` is called where several are named together, in their order: its
/// name, with the folder it is in when another one has the same name.
#[must_use]
pub fn names(paths: &[&str]) -> Vec<String> {
    let own: Vec<String> = paths.iter().map(|path| name(path)).collect();
    paths
        .iter()
        .zip(&own)
        .map(|(path, called)| {
            let others: Vec<Vec<&str>> = paths
                .iter()
                .zip(&own)
                .filter(|(other, theirs)| **other != *path && *theirs == called)
                .map(|(other, _)| folders_above(other))
                .collect();
            let folders = folders_apart(&folders_above(path), &others);
            if others.is_empty() || folders.is_empty() {
                called.clone()
            } else {
                format!("{called} \u{b7} {folders}")
            }
        })
        .collect()
}

/// The folders above the one `path` names, the nearest last.
fn folders_above(path: &str) -> Vec<&str> {
    let mut folders: Vec<&str> = path.split(['/', '\\']).filter(|f| !f.is_empty()).collect();
    folders.pop();
    folders
}

/// The nearest of the folders `above`, as few as tell them from each of `others`.
fn folders_apart(above: &[&str], others: &[Vec<&str>]) -> String {
    let enough = (1..=above.len())
        .find(|count| {
            others
                .iter()
                .all(|other| nearest(other, *count) != nearest(above, *count))
        })
        .unwrap_or(above.len());
    nearest(above, enough).join("/")
}

/// The last `count` of `folders`, or all of them when there are fewer.
fn nearest<T>(folders: &[T], count: usize) -> &[T] {
    &folders[folders.len().saturating_sub(count)..]
}

#[cfg(test)]
mod tests {
    use super::{id, name, names};

    #[test]
    fn an_id_is_stable_and_url_safe() {
        let a = id("/work/harbor");
        assert_eq!(a.len(), 12);
        assert_eq!(a, id("/work/harbor"));
        assert_ne!(a, id("/work/keel"));
        assert!(a
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    }

    #[test]
    fn a_name_is_the_folder_on_either_path_style() {
        assert_eq!(name("/work/harbor/"), "harbor");
        assert_eq!(name("C:\\Work\\Keel"), "Keel");
        assert_eq!(name("/"), "/");
    }

    #[test]
    fn projects_of_the_same_name_are_told_apart_by_as_few_folders_as_it_takes() {
        assert_eq!(
            names(&["/work/harbor", "/play/harbor", "/work/lighthouse"]),
            ["harbor \u{b7} work", "harbor \u{b7} play", "lighthouse"]
        );
        assert_eq!(
            names(&["C:\\ann\\code\\harbor", "C:\\ben\\code\\harbor", "/harbor"]),
            ["harbor \u{b7} ann/code", "harbor \u{b7} ben/code", "harbor"]
        );
    }
}
