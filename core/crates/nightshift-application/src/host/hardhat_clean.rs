//! The guard's answer to a Git command that takes away files Git does not track, which a project's
//! records are where Git leaves them out: `git clean -x`, and a stash of all files. Git itself says
//! what the command would take, by a dry run in the same folder.

use std::path::Path;

use nightshift_domain::git_calls::{git_calls, GitCall};
use nightshift_domain::layout::WORKTREES_FOLDER;

use crate::checkout::git;
use crate::host::hardhat_git::folder_of;
use crate::project::paths;
use crate::project::site::Site;

/// The most of a dry run's answer that is read.
const LISTED: usize = 4 * 1024 * 1024;

/// Why this shell command may not run: a Git command in it takes the records away.
pub(crate) fn reason(site: &Site, cmd: &str, cwd: &str) -> Option<String> {
    git_calls(cmd).iter().find_map(|call| {
        let (asked, allowed) = dry_run(call)?;
        let folder = folder_of(site, cwd, call).filter(|_| !call.moves_git_folder())?;
        let records = crate::system::fs::resolved(site.state().root()).ok()?;
        let folder = crate::system::fs::resolved(&folder).ok()?;
        let args: Vec<&str> = asked.iter().map(String::as_str).collect();
        let (said, _) = git::read(&folder, &args, LISTED).ok()?;
        let rel = paths::relative(&folder.display().to_string(), &records.display().to_string());
        said.lines().any(|line| takes(line, &rel)).then(|| {
            format!(
                "BLOCKED: this git {} takes away {}, where the project keeps the records of its shifts. Name the paths it may take, as in {allowed}.",
                call.verb,
                site.records_name()
            )
        })
    })
}

/// The dry run that says what `call` would take, and a form of the call that names its paths;
/// `None` for a call that takes no untracked file.
fn dry_run(call: &GitCall) -> Option<(Vec<String>, &'static str)> {
    let short = |word: &str, letter: char| {
        word.starts_with('-') && !word.starts_with("--") && word.contains(letter)
    };
    let given = |long: &str, letter: char| {
        let mut options = call.args.iter().take_while(|word| *word != "--");
        options.any(|word| word == long || short(word, letter))
    };
    let mut asked: Vec<String> = vec!["clean".into(), "-n".into()];
    match call.verb.as_str() {
        "clean" if !given("--dry-run", 'n') => {
            // What it asks or keeps to itself changes nothing in what it takes.
            asked.extend(call.args.iter().filter_map(|word| match word.as_str() {
                "--quiet" | "--interactive" => None,
                word if short(word, 'e') => Some(word.to_owned()),
                word if short(word, 'q') || short(word, 'i') => {
                    Some(word.replace(['q', 'i'], "")).filter(|left| left != "-")
                }
                word => Some(word.to_owned()),
            }));
            Some((asked, "git clean -fdx -- build dist"))
        }
        "stash" if matches!(call.args.first(), Some(first) if first == "push" || first == "save" || first.starts_with('-')) =>
        {
            let all = given("--all", 'a');
            if !all && !given("--include-untracked", 'u') {
                return None;
            }
            asked.push(if all { "-dx" } else { "-d" }.into());
            asked.extend(call.args.iter().skip_while(|word| *word != "--").cloned());
            Some((asked, "git stash push --include-untracked -- src"))
        }
        _ => None,
    }
}

/// Whether a line of a dry run names the records folder, `rel` from where it ran, something in it,
/// or a folder it is in. A shift's checkout, which is kept there too, is not the records.
fn takes(line: &str, rel: &str) -> bool {
    let line = line.replace('"', " ");
    let line = line.trim_end();
    let inside = line
        .split_once(&format!(" {rel}/"))
        .is_some_and(|(_, below)| !below.starts_with(WORKTREES_FOLDER));
    let above = Path::new(rel).ancestors().skip(1);
    inside
        || above
            .map(|folder| folder.display().to_string().replace('\\', "/"))
            .take_while(|folder| !folder.is_empty() && !folder.ends_with(".."))
            .any(|folder| line.ends_with(&format!(" {folder}/")))
}
