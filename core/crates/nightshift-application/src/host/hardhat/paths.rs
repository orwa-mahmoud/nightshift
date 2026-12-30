//! A path as the guard compares it: absolute, with one kind of slash and no steps up.

/// Whether `p`, written with `/`, starts at a Windows drive's root: `C:/` or just `C:`.
fn drive_rooted(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'/')
}

/// A path as the guard reads it: on Windows with `/` between folders and without the `//?/` in
/// front that a resolved path carries; elsewhere as it is, since a backslash is part of a name.
pub(super) fn slashed(p: &str) -> String {
    if !cfg!(windows) {
        return p.to_owned();
    }
    let p = p.replace('\\', "/");
    p.strip_prefix("//?/")
        .map_or_else(|| p.clone(), str::to_owned)
}

/// Whether `p`, written with `/`, is absolute: from `/`, or on Windows from a drive's root.
pub(super) fn absolute(p: &str) -> bool {
    p.starts_with('/') || (cfg!(windows) && drive_rooted(p))
}

/// An absolute path, from `/` or from a drive's root, with its `.` and `..` steps taken.
pub(super) fn lex_abs(p: &str) -> Option<String> {
    let (root, rest) = if let Some(rest) = p.strip_prefix('/') {
        ("", rest)
    } else if drive_rooted(p) {
        (&p[..2], p[2..].trim_start_matches('/'))
    } else {
        return None;
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    Some(format!("{root}/{}", parts.join("/")))
}

/// The full path a command in the folder `from` calls `path`, with its `.` and `..` steps taken;
/// `None` where the folder is not known.
pub(super) fn called_from(from: &str, path: &str) -> Option<String> {
    let path = slashed(path);
    let full = if path == "~" || path.starts_with("~/") {
        let home = crate::project::paths::home()?;
        format!("{}{}", slashed(&home.display().to_string()), &path[1..])
    } else if absolute(&path) {
        path
    } else {
        format!("{from}/{path}")
    };
    lex_abs(&full)
}

/// The resolved path of what a command in the folder `from` calls `path`; `None` when nothing is
/// there.
pub(super) fn there(from: &str, path: &str) -> Option<String> {
    let real = crate::system::fs::resolved(called_from(from, path)?).ok()?;
    Some(slashed(&real.display().to_string()))
}
