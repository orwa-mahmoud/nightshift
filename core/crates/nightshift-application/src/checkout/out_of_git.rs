//! Whether any commit that holds named files was pushed, read from the remote as it is now, and a
//! copy of the repository's history in a file outside the repository.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nightshift_domain::out_of_git::offer;
use serde_json::{json, Value};

use crate::checkout::git;
use crate::installed::core_release::user_data;
use crate::project::paths::shown;
use crate::project::workspace::{records_folder, workspace_root};
use crate::record::sharing::Repo;
use crate::system::clock;
use crate::system::fs;

/// The folder of history copies, in the person's Nightshift data folder.
const COPIES: &str = "git-history";

/// The repository `asked` names, else the one that holds the records of `project`.
///
/// # Errors
/// The project cannot be opened, or the folder is in no Git repository.
pub fn repository(project: &Path, asked: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(dir) = asked {
        return git::toplevel(dir).ok_or_else(|| {
            format!(
                "{} is in no Git repository: name the project's repository or the records' own",
                dir.display()
            )
        });
    }
    let host =
        fs::resolved(project).map_err(|e| format!("cannot cd to {}: {e}", project.display()))?;
    let workspace = workspace_root(&host).map_err(|e| e.to_string())?;
    let repo = Repo::of(&workspace);
    if repo.online {
        return Ok(repo.top);
    }
    git::toplevel(&workspace).ok_or_else(|| {
        format!(
            "{} is in no Git repository, and its records have none of their own",
            workspace.display()
        )
    })
}

/// Paths as Git names them from the repository top: a name `ns share` gives a record is taken
/// under the records folder when Git does not know it from the top.
///
/// # Errors
/// The repository cannot be named, or a name matches both a path from the top and one under the
/// records folder.
pub fn names_as_git(
    project: &Path,
    repository: Option<&Path>,
    paths: &[String],
) -> Result<Vec<String>, String> {
    let top = repository_of(project, repository)?;
    git_names(&top, project, paths)
}

/// Paths as Git names them from `top`.
fn git_names(top: &Path, project: &Path, paths: &[String]) -> Result<Vec<String>, String> {
    let records = workspace_root(project)
        .ok()
        .map(|workspace| records_folder(&workspace));
    let prefix = records.as_ref().and_then(|records| {
        let records = fs::resolved_or_same(records);
        records
            .strip_prefix(top)
            .ok()
            .map(shown)
            .filter(|p| !p.is_empty())
    });
    paths
        .iter()
        .map(|named| git_name(top, prefix.as_deref(), named))
        .collect()
}

fn git_name(top: &Path, prefix: Option<&str>, named: &str) -> Result<String, String> {
    let named = named.trim().trim_start_matches("./");
    let as_path = Path::new(named);
    if as_path.is_absolute() {
        if let Ok(rel) = fs::resolved_or_same(as_path).strip_prefix(top) {
            return Ok(shown(rel));
        }
    }
    let at_top = known(top, named);
    let under = prefix.and_then(|prefix| {
        let under = format!("{prefix}/{named}");
        (under != named && known(top, &under)).then_some(under)
    });
    match (at_top, under) {
        (true, Some(under)) => Err(format!(
            "{named} names both {named} and {under}: name the file as Git names it from the repository top"
        )),
        (false, Some(under)) => Ok(under),
        (_, None) => Ok(named.to_owned()),
    }
}

fn known(top: &Path, path: &str) -> bool {
    git::tracks(&top.join(path))
        || git::said(top, &["log", "-1", "--pretty=format:%H", "--", path])
            .is_some_and(|id| !id.is_empty())
}

fn in_index(top: &Path, paths: &[String]) -> bool {
    paths.iter().any(|path| git::tracks(&top.join(path)))
}

/// Fetch every remote, then say whether any commit that holds `paths` was pushed.
///
/// # Errors
/// The folder is in no repository, a remote cannot be reached, a name is ambiguous, or Git cannot
/// answer.
pub fn held(project: &Path, repository: Option<&Path>, paths: &[String]) -> Result<Value, String> {
    if paths.is_empty() {
        return Err("--held needs the files to look for".to_owned());
    }
    let top = repository_of(project, repository)?;
    let names = git_names(&top, project, paths)?;
    let remotes = git::fetch_every_remote(&top)?;
    let holding = commits_holding(&top, &names)?;
    let on_remote = commits_on_remotes(&top, &remotes)?;
    let mut commits = Vec::new();
    let mut pushed_count = 0;
    for id in &holding {
        let pushed = on_remote.contains(id);
        if pushed {
            pushed_count += 1;
        }
        commits.push(json!({
            "id": id,
            "short": git::short(id),
            "pushed": pushed,
            "subject": git::said(&top, &["log", "-1", "--pretty=format:%s", id]).unwrap_or_default(),
        }));
    }
    let offer = offer(holding.len(), pushed_count, in_index(&top, &names));
    Ok(json!({
        "repository": top.display().to_string(),
        "fetched": remotes,
        "files": names,
        "pushed": pushed_count > 0,
        "offer": offer.key(),
        "commits": commits,
    }))
}

fn repository_of(project: &Path, asked: Option<&Path>) -> Result<PathBuf, String> {
    let top = repository(project, asked)?;
    if let Some(why) = git::refused(&top) {
        return Err(why);
    }
    Ok(top)
}

fn commits_holding(top: &Path, paths: &[String]) -> Result<Vec<String>, String> {
    let mut args = vec!["rev-list", "--all", "--full-history", "--"];
    let owned: Vec<&str> = paths.iter().map(String::as_str).collect();
    args.extend(owned);
    let said = git::asked(top, &args)?;
    Ok(said
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

fn commits_on_remotes(top: &Path, remotes: &[String]) -> Result<BTreeSet<String>, String> {
    let mut ids = BTreeSet::new();
    if remotes.is_empty() {
        return Ok(ids);
    }
    let said = git::asked(top, &["rev-list", "--remotes"])?;
    ids.extend(
        said.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned),
    );
    for remote in remotes {
        for tag in remote_tags(top, remote)? {
            let listed = git::asked(top, &["rev-list", &tag])?;
            ids.extend(
                listed
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    Ok(ids)
}

/// The commits the tags of `remote` name, asked of the remote itself.
fn remote_tags(top: &Path, remote: &str) -> Result<Vec<String>, String> {
    let text = git::ls_remote_tags(top, remote)?;
    let mut commits = Vec::new();
    for line in text.lines() {
        let Some((id, name)) = line.split_once('\t') else {
            continue;
        };
        if !name.starts_with("refs/tags/") || name.ends_with("^{}") {
            continue;
        }
        let commit = git::asked(top, &["rev-parse", &format!("{id}^{{commit}}")]).map_err(|_| {
            format!(
                "the remote {remote} has the tag {name}, and its commit could not be read after the fetch: whether a commit that holds the files was pushed cannot be told"
            )
        })?;
        commits.push(commit);
    }
    Ok(commits)
}

/// Write a bundle of every ref of the repository to a file outside it.
///
/// # Errors
/// The folder is in no repository, the person's data folder is missing or inside the repository,
/// or Git cannot write the bundle.
pub fn copy(project: &Path, repository: Option<&Path>) -> Result<Value, String> {
    let top = repository_of(project, repository)?;
    let dest = copy_path(&top)?;
    if let Some(folder) = dest.parent() {
        fs::create_dir_all(folder).map_err(|e| {
            format!(
                "the folder for the history copy {} could not be made: {e}",
                folder.display()
            )
        })?;
    }
    git::bundle_all(&top, &dest)?;
    git::asked(&top, &["bundle", "verify", &dest.display().to_string()])?;
    Ok(json!({
        "path": dest.display().to_string(),
        "holdsFiles": true,
        "repository": top.display().to_string(),
    }))
}

fn copy_path(top: &Path) -> Result<PathBuf, String> {
    let data = user_data().ok_or_else(|| {
        "no per-user data folder for the history copy: set HOME, or XDG_DATA_HOME".to_owned()
    })?;
    let name = top
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repository");
    let dest = data
        .join(COPIES)
        .join(format!("{name}-{}.bundle", clock::utc_stamp()));
    let resolved_top = fs::resolved_or_same(top);
    if dest.starts_with(&resolved_top) {
        return Err(format!(
            "the history copy would sit inside the repository at {}: set XDG_DATA_HOME to a folder outside it",
            resolved_top.display()
        ));
    }
    Ok(dest)
}

/// The lines `held` prints without `--json`.
#[must_use]
pub fn print_held(v: &Value) -> String {
    let mut lines = vec![
        format!(
            "repository {}",
            v["repository"].as_str().unwrap_or_default()
        ),
        format!("pushed {}", v["pushed"] == true),
        format!("offer {}", v["offer"].as_str().unwrap_or_default()),
    ];
    for remote in v["fetched"].as_array().into_iter().flatten() {
        if let Some(name) = remote.as_str() {
            lines.push(format!("fetched {name}"));
        }
    }
    for file in v["files"].as_array().into_iter().flatten() {
        if let Some(path) = file.as_str() {
            lines.push(format!("file {path}"));
        }
    }
    for commit in v["commits"].as_array().into_iter().flatten() {
        let id = commit["short"].as_str().unwrap_or_default();
        let pushed = if commit["pushed"] == true {
            "pushed"
        } else {
            "never-pushed"
        };
        let subject = commit["subject"].as_str().unwrap_or_default();
        lines.push(format!("commit {id} {pushed} {subject}"));
    }
    lines.join("\n")
}

/// The lines `copy` prints without `--json`.
#[must_use]
pub fn print_copy(v: &Value) -> String {
    format!(
        "copy {}\nstill holds the files",
        v["path"].as_str().unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::{copy, held};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) -> String {
        let ran = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("git runs");
        assert!(
            ran.status.success(),
            "git {args:?} in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&ran.stderr)
        );
        String::from_utf8_lossy(&ran.stdout).into_owned()
    }

    fn commit(dir: &Path, message: &str) {
        git(
            dir,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-q",
                "-m",
                message,
            ],
        );
    }

    fn scratch() -> (crate::project::scratch::Scratch, PathBuf, PathBuf) {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let root = scratch.path().to_path_buf();
        let remote = root.join("remote.git");
        let local = root.join("local");
        fs::create_dir_all(&remote).expect("the remote folder");
        fs::create_dir_all(&local).expect("the local folder");
        git(&remote, &["init", "-q", "--bare"]);
        git(&local, &["init", "-q"]);
        git(
            &local,
            &["remote", "add", "origin", remote.to_str().expect("utf-8")],
        );
        (scratch, local, remote)
    }

    #[test]
    fn a_commit_never_pushed_is_not_taken_for_pushed() {
        let (_scratch, local, _remote) = scratch();
        fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
        git(&local, &["add", "secret.txt"]);
        commit(&local, "Add a receipt");
        let answer = held(&local, Some(&local), &["secret.txt".to_owned()]).expect("held");
        assert_eq!(answer["pushed"], false);
        assert_eq!(answer["offer"], "rewrite");
        assert_eq!(answer["commits"].as_array().map(Vec::len), Some(1));
        assert_eq!(answer["commits"][0]["pushed"], false);
    }

    #[test]
    fn a_commit_on_the_remote_is_pushed_after_fetch() {
        let (_scratch, local, _remote) = scratch();
        fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
        git(&local, &["add", "secret.txt"]);
        commit(&local, "Add a receipt");
        git(&local, &["push", "-q", "-u", "origin", "HEAD"]);
        let answer = held(&local, Some(&local), &["secret.txt".to_owned()]).expect("held");
        assert_eq!(answer["pushed"], true);
        assert_eq!(answer["offer"], "from-now-on");
        assert_eq!(answer["commits"][0]["pushed"], true);
    }

    #[test]
    fn held_stops_when_the_remote_cannot_be_reached() {
        let (_scratch, local, _remote) = scratch();
        fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
        git(&local, &["add", "secret.txt"]);
        commit(&local, "Add a receipt");
        git(
            &local,
            &["remote", "set-url", "origin", "/no/such/nightshift-remote"],
        );
        let failed = held(&local, Some(&local), &["secret.txt".to_owned()]);
        assert!(failed.is_err(), "{failed:?}");
    }

    #[test]
    fn a_history_copy_sits_outside_the_repository_and_the_file_stays() {
        let (_scratch, local, _remote) = scratch();
        fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
        git(&local, &["add", "secret.txt"]);
        commit(&local, "Add a receipt");
        let data = local.parent().expect("parent").join("data");
        fs::create_dir_all(&data).expect("the data folder");
        if cfg!(windows) {
            std::env::set_var("LOCALAPPDATA", &data);
        } else {
            std::env::set_var("XDG_DATA_HOME", &data);
        }
        let answer = copy(&local, Some(&local)).expect("copy");
        let path = PathBuf::from(answer["path"].as_str().expect("path"));
        assert!(path.is_file(), "{}", path.display());
        assert!(
            !path.starts_with(&local),
            "the copy {} is inside the repository",
            path.display()
        );
        assert!(local.join("secret.txt").is_file());
        git(&local, &["bundle", "verify", path.to_str().expect("utf-8")]);
    }

    #[test]
    fn a_tag_past_the_old_list_cap_still_marks_the_commit_pushed() {
        let (_scratch, local, _remote) = scratch();
        fs::write(local.join("readme.txt"), "ok\n").expect("the first file");
        git(&local, &["add", "readme.txt"]);
        commit(&local, "Start");
        git(&local, &["push", "-q", "-u", "origin", "HEAD"]);
        for n in 0..2000 {
            git(&local, &["tag", &format!("t{n:04}")]);
        }
        git(&local, &["push", "-q", "--tags"]);
        fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
        git(&local, &["add", "secret.txt"]);
        commit(&local, "Add a receipt");
        git(&local, &["tag", "zzzz-holds-secret"]);
        git(&local, &["push", "-q", "origin", "zzzz-holds-secret"]);
        let listed = Command::new("git")
            .args(["ls-remote", "--tags", "origin"])
            .current_dir(&local)
            .output()
            .expect("git runs");
        assert!(
            listed.stdout.len() > 64 * 1024,
            "the tag list is {} bytes",
            listed.stdout.len()
        );
        let answer = held(&local, Some(&local), &["secret.txt".to_owned()]).expect("held");
        assert_eq!(answer["pushed"], true);
        assert_eq!(answer["offer"], "from-now-on");
        assert_eq!(answer["commits"][0]["pushed"], true);
    }

    #[test]
    fn a_share_name_under_the_records_folder_is_found() {
        let (_scratch, local, _remote) = scratch();
        let receipt = local.join(".nightshift/shifts/night/receipts/one.md");
        fs::create_dir_all(receipt.parent().expect("folder")).expect("the records folder");
        fs::write(&receipt, "made-up-key\n").expect("the file");
        git(&local, &["add", ".nightshift/shifts/night/receipts/one.md"]);
        commit(&local, "Add a receipt");
        let answer = held(
            &local,
            Some(&local),
            &["shifts/night/receipts/one.md".to_owned()],
        )
        .expect("held");
        assert_eq!(
            answer["files"][0],
            ".nightshift/shifts/night/receipts/one.md"
        );
        assert_eq!(answer["offer"], "rewrite");
        assert_eq!(answer["commits"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn a_name_that_matches_two_files_is_refused() {
        let (_scratch, local, _remote) = scratch();
        fs::create_dir_all(local.join(".nightshift")).expect("the records folder");
        fs::write(local.join("notes.env"), "top\n").expect("the top file");
        fs::write(local.join(".nightshift/notes.env"), "records\n").expect("the records file");
        git(&local, &["add", "notes.env", ".nightshift/notes.env"]);
        commit(&local, "Add both");
        let failed = held(&local, Some(&local), &["notes.env".to_owned()]);
        let why = failed.expect_err("the clash is refused");
        assert!(why.contains("notes.env"), "{why}");
        assert!(why.contains(".nightshift/notes.env"), "{why}");
        let answer = held(&local, Some(&local), &[".nightshift/notes.env".to_owned()])
            .expect("the name from the top");
        assert_eq!(answer["files"][0], ".nightshift/notes.env");
    }

    #[test]
    fn a_file_only_in_the_index_is_offered_out_of_the_index() {
        let (_scratch, local, _remote) = scratch();
        fs::write(local.join("readme.txt"), "ok\n").expect("the first file");
        git(&local, &["add", "readme.txt"]);
        commit(&local, "Start");
        fs::write(local.join("secret.txt"), "made-up-key\n").expect("the file");
        git(&local, &["add", "secret.txt"]);
        let answer = held(&local, Some(&local), &["secret.txt".to_owned()]).expect("held");
        assert_eq!(answer["offer"], "index");
        assert_eq!(answer["commits"].as_array().map(Vec::len), Some(0));
        assert_eq!(answer["pushed"], false);
        assert!(
            git(&local, &["ls-files", "--", "secret.txt"]).contains("secret.txt"),
            "held leaves the file staged"
        );
    }
}
