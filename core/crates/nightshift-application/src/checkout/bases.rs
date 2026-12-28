//! The commit a new shift branch starts from in one repository: its remote's own default branch,
//! never guessed and never fetched.

use std::path::Path;

use crate::checkout::git::exchange;

fn ask(dir: &Path, args: &[&str]) -> Option<String> {
    exchange(dir, args, b"", |code| code == 0)
        .ok()
        .map(|(_, out)| String::from_utf8_lossy(&out).trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// The remote the repository at `top` follows: `origin`, or its only one.
///
/// # Errors
/// It has none, or several and none called `origin`.
pub fn remote(top: &Path) -> Result<String, String> {
    let said = ask(top, &["remote"]).unwrap_or_default();
    let all: Vec<&str> = said.lines().collect();
    match all.as_slice() {
        [] => Err(format!(
            "{} has no remote, so it has no default branch to start from; add one, or start without --branch to begin at the commit it stands on",
            top.display()
        )),
        [only] => Ok((*only).to_owned()),
        _ if all.contains(&"origin") => Ok("origin".to_owned()),
        _ => Err(format!(
            "{} has the remotes {} and none is called origin, so its default branch is ambiguous",
            top.display(),
            all.join(", ")
        )),
    }
}

/// The last fetched commit of the remote's default branch in the repository at `top`.
///
/// # Errors
/// No remote, or one whose default branch is not known here, with the command that settles it.
pub fn of(top: &Path) -> Result<String, String> {
    let remote = remote(top)?;
    let commit = |name: &str| {
        ask(
            top,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{name}^{{commit}}"),
            ],
        )
    };
    if let Some(found) = commit(&format!("refs/remotes/{remote}/HEAD")) {
        return Ok(found);
    }
    let pattern = format!("refs/remotes/{remote}/");
    let listed = ask(top, &["for-each-ref", "--format=%(refname)", &pattern]).unwrap_or_default();
    let branches: Vec<&str> = listed
        .lines()
        .filter_map(|l| l.strip_prefix(&pattern))
        .filter(|name| *name != "HEAD")
        .collect();
    let shown = top.display();
    match branches.as_slice() {
        [] => Err(format!(
            "{shown} has nothing fetched from {remote}; run git -C \"{shown}\" fetch {remote}"
        )),
        [only] => commit(&format!("{pattern}{only}"))
            .ok_or_else(|| format!("{shown} cannot read {remote}/{only}")),
        _ => Err(format!(
            "{shown} does not know which of {} is the default branch of {remote}; run git -C \"{shown}\" remote set-head {remote} --auto",
            branches.join(", ")
        )),
    }
}
