//! Paths as text, read the same way on every platform, so a record written on one system reads
//! the same on another.

/// Whether `path` is absolute on some platform: it starts at a root (`/` or `\`) or names a drive
/// (`C:/`, `C:\`). A path that is absolute anywhere is never treated as relative to a folder.
#[must_use]
pub fn is_absolute(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with(['/', '\\'])
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'/' | b'\\'))
}

/// Whether `path` is a plain relative path written with `/`: not empty, no backslash or NUL, and
/// every part a name, never empty, `.` or `..`, so it cannot step out of the folder it is read in.
#[must_use]
pub fn is_plain_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', '\0'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The folder of the path `path`, written with slashes; empty for a name alone.
#[must_use]
pub fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The last name of the path `path`, written with slashes.
#[must_use]
pub fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// The way from the folder `from` to `to`, both written with slashes and from the same start: `../`
/// for each step up to the folder they share, then the rest of `to`. `to` may climb out itself.
#[must_use]
pub fn relative(from: &str, to: &str) -> String {
    let from: Vec<&str> = match from.strip_suffix('/').unwrap_or(from) {
        "" => Vec::new(),
        folder => folder.split('/').collect(),
    };
    let to: Vec<&str> = to.split('/').collect();
    let shared = from
        .iter()
        .zip(&to)
        .take_while(|(a, b)| a == b && **b != "..")
        .count();
    "../".repeat(from.len() - shared) + &to[shared..].join("/")
}

/// `name` inside the folder `folder`; the name alone when the folder is empty.
#[must_use]
pub fn under(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::is_absolute;

    #[test]
    fn absolute_on_any_platform() {
        for p in ["/etc/hosts", "\\\\server\\share", "C:\\Windows", "d:/work"] {
            assert!(is_absolute(p), "{p}");
        }
        for p in ["notes.md", "a/b", "./x", "C:", "C:x", "~/x", ""] {
            assert!(!is_absolute(p), "{p}");
        }
    }
}
