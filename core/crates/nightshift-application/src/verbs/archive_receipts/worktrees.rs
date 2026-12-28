//! The worktrees a filed shift and its agents worked in: an agent's is removed once its work is
//! merged, the shift's own once nothing in it would be lost.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::checkout::checkouts;
use crate::checkout::work_target;
use crate::checkout::worktree_cleanup::{
    enabled, room, sweep, Fate, Looked, Swept, When, BUSY, SETTING,
};
use crate::checkout::worktree_release::{is_chosen_to_stay, release, Of, Released};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_folder;
use crate::record::records;
use nightshift_domain::shift_records::{agent_dir_parts, AgentRole};

use super::VERB;

fn report_release(r: Released, path: Option<&Path>) {
    match r {
        Released::Removed(line) => println!("{VERB}: {line}"),
        Released::Kept(line) => eprintln!("{VERB}: {line}{}", path.map_or_default(room)),
        Released::Untouched => {}
    }
}

/// Releases the worktree `record` names, and the folder it stood in once none of a workspace's
/// worktrees is left there.
fn release_one(workspace: &Path, record: &Path, of: Of) {
    let path = records::field(record, "path").map(PathBuf::from);
    let folder = records::field(record, "repository")
        .and_then(|_| path.as_deref()?.parent().map(Path::to_path_buf));
    let there = path.as_deref().filter(|path| path.holds_folder());
    report_release(release(workspace, record, of), there);
    if let Some(folder) = folder.filter(|dir| dir.holds_folder()) {
        checkouts::clear_folder(&folder);
    }
}

/// The shift's own worktree leaves once nothing in it would be lost, unless its owner chose to keep
/// it: its commits are on a branch, no file is only there, and nothing runs from it. A record left by
/// an earlier shift is never followed.
pub(in crate::verbs) fn release_shift_worktree(site: &Site) {
    for (_, record) in checkouts::records(site) {
        let shift = records::field(&record, "shift").unwrap_or_default();
        if work_target::is_current(site, &shift) {
            if is_chosen_to_stay(&record) {
                let path = records::field(&record, "path").unwrap_or_default();
                eprintln!("{VERB}: kept the shift worktree {path}: its owner chose to keep it");
                continue;
            }
            release_chosen(site, &record, Of::Shift, "shift");
        }
    }
}

/// Releases the worktree `record` names as [`release_one`] does, unless the owner keeps them all.
fn release_chosen(site: &Site, record: &Path, of: Of, kind: &str) {
    let path = || records::field(record, "path").unwrap_or_default();
    match enabled(site) {
        Ok(true) => release_one(site.workspace(), record, of),
        Ok(false) => eprintln!(
            "{VERB}: kept the {kind} worktree {}: shift.{SETTING} is off",
            path()
        ),
        Err(why) => eprintln!(
            "{VERB}: the {kind} worktree {} was not looked at: {why}",
            path()
        ),
    }
}

/// The worktrees of every agent of a finished shift, once its folder is inside the shift's: a
/// Builder's goes when nothing needs it any more, and each one that stays is named with why.
pub(in crate::verbs) fn release_agents(site: &Site, run_dir: &Path) {
    let mut looked = match sweep(site, When::Filing) {
        Ok(Swept::Looked(all)) => all,
        Ok(Swept::Busy) => {
            println!("{VERB}: {BUSY}");
            return;
        }
        Err(why) => {
            eprintln!("{VERB}: the Builders' worktrees were not looked at: {why}");
            return;
        }
    };
    looked.sort_by(|a, b| (&a.agent, &a.repository).cmp(&(&b.agent, &b.repository)));
    say_looked(&looked);
    release_readers(site, run_dir);
}

/// Name each Builder's worktree that was looked at, with what became of it.
fn say_looked(looked: &[Looked]) {
    // One thing that cannot be read keeps every worktree from being looked at: it is said once.
    let mut unread: Vec<(&str, usize)> = Vec::new();
    for one in looked {
        if let Fate::Unread(why) = &one.fate {
            match unread.iter_mut().find(|(said, _)| said == why) {
                Some((_, times)) => *times += 1,
                None => unread.push((why, 1)),
            }
        } else if matches!(one.fate, Fate::Removed | Fate::Gone) {
            println!("{VERB}: {one}");
        } else {
            eprintln!("{VERB}: {one}{}", room(&one.path));
        }
    }
    for (why, times) in unread {
        eprintln!("{VERB}: {times} Builders' worktrees were not looked at: {why}");
    }
}

/// The worktrees an earlier release gave the Reviewers and Judges of the shift filed at `run_dir`.
fn release_readers(site: &Site, run_dir: &Path) {
    let agents = run_dir.join(nightshift_domain::layout::AGENTS_FOLDER);
    if !is_plain_folder(&agents) {
        return;
    }
    let mut dirs: Vec<PathBuf> = fs::read_dir(&agents)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| is_plain_folder(p))
        .collect();
    dirs.sort();
    for dir in dirs {
        let name = dir.file_name().map_or_default(|n| n.to_string_lossy());
        let reader = match agent_dir_parts(&name) {
            Some((AgentRole::Review(_), _)) => "Reviewer",
            Some((AgentRole::Judge(_), _)) => "Judge",
            _ => continue,
        };
        let runtime = dir.join(nightshift_domain::layout::RUNTIME_FOLDER);
        for record in checkouts::records_in(&runtime) {
            release_chosen(site, &record, Of::Agent(reader), reader);
        }
    }
}
