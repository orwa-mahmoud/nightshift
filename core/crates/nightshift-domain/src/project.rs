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

#[cfg(test)]
mod tests {
    use super::{id, name};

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
}
