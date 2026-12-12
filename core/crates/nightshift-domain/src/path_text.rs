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
