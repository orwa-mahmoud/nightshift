//! Deleting one paused or finished shift the owner does not want to keep: what would go, and the
//! delete itself. Nothing is taken that the request did not name. Every check runs again on the
//! server before the first change: nobody works on the shift, the typed name is its folder, each
//! worktree and branch belongs to this shift, uncommitted files are the ones shown, no path is
//! followed through a link, and never the owner's own checkout or its current branch.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use nightshift_domain::archive;
use nightshift_domain::layout::shift_dir;
use nightshift_domain::shift_records::ShiftState;

use crate::app::records::has_extension;
use crate::checkout::checkouts;
use crate::checkout::git;
use crate::checkout::work_target::{self, Worktree};
use crate::checkout::worktree_aside::Spot;
use crate::checkout::worktree_contents;
use crate::checkout::worktree_release::{belongs, same};
use crate::crew::agents;
use crate::filing::filing_links::link_on_the_way;
use crate::filing::shift_folder;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::record::decision_pages;
use crate::record::migrate::walk;
use crate::record::revise::{revise, Revised};
use crate::shift::shift_history;
use crate::system::write;

/// One worktree of the shift, as the delete window lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeListed {
    pub path: String,
    pub branch: String,
    pub uncommitted: Vec<String>,
}

/// One branch of the shift, as the delete window lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchListed {
    pub name: String,
    pub merged: bool,
    pub into: Option<String>,
    pub commits_lost: usize,
}

/// What stays when a box is left unticked, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stays {
    pub kind: String,
    pub path: String,
    pub said: String,
}

/// What deleting the shift would take, and what would stay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub name: String,
    pub title: String,
    pub at_work: Option<String>,
    pub worktrees: Vec<WorktreeListed>,
    pub branches: Vec<BranchListed>,
    pub stays: Vec<Stays>,
}

/// What the owner ticked, and the name they typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    pub name: String,
    pub worktrees: Vec<String>,
    pub uncommitted: Vec<String>,
    pub branches: Vec<String>,
    /// The uncommitted files the window showed, for each worktree named in `uncommitted`.
    pub shown: Vec<(String, Vec<String>)>,
}

/// One recorded worktree of the shift or of one of its agents.
struct Held {
    worktree: Worktree,
    record: PathBuf,
}

/// What deleting the shift `name` of `site` would take.
///
/// # Errors
/// The shift cannot be deleted, with why.
pub fn preview(site: &Site, name: &str) -> Result<Preview, String> {
    let (site, live) = ready(site, name)?;
    let held = held_of(&site, name)?;
    let owner = owner_checkout(&site);
    let mut worktrees = Vec::new();
    let mut branches = Vec::new();
    let mut stays = Vec::new();
    let mut seen_branch = BTreeSet::new();
    for one in &held {
        let path = one.worktree.path.display().to_string();
        if is_owner_checkout(&one.worktree, owner.as_deref()) {
            stays.push(Stays {
                kind: "worktree".into(),
                path: path.clone(),
                said: format!("the owner's checkout {path} stays"),
            });
        } else if one.worktree.path.is_named() {
            let uncommitted = uncommitted_of(one)?;
            if !uncommitted.is_empty() {
                stays.push(Stays {
                    kind: "uncommitted".into(),
                    path: path.clone(),
                    said: format!(
                        "the uncommitted work in {path} stays: {}",
                        uncommitted.join(", ")
                    ),
                });
            }
            stays.push(Stays {
                kind: "worktree".into(),
                path: path.clone(),
                said: format!("the worktree {path} stays"),
            });
            worktrees.push(WorktreeListed {
                path,
                branch: one.worktree.branch.clone(),
                uncommitted,
            });
        }
        let branch = one.worktree.branch.clone();
        if branch.is_empty() || !seen_branch.insert(branch.clone()) {
            continue;
        }
        let repos = repositories_of(&held, &branch);
        if repos.iter().any(|repo| is_current(repo, &branch)) {
            stays.push(Stays {
                kind: "branch".into(),
                path: branch.clone(),
                said: format!("the current branch {branch} stays"),
            });
            continue;
        }
        let listed = branch_listed(&repos, &branch)?;
        if listed.merged {
            let into = listed.into.clone().unwrap_or_default();
            stays.push(Stays {
                kind: "merged".into(),
                path: branch.clone(),
                said: format!("the work of {branch} stays in {into}"),
            });
        }
        stays.push(Stays {
            kind: "branch".into(),
            path: branch.clone(),
            said: format!("the branch {branch} stays"),
        });
        branches.push(listed);
    }
    Ok(Preview {
        name: name.to_owned(),
        title: title_of(&site, &live),
        at_work: shift_folder::at_work(&site, &live),
        worktrees,
        branches,
        stays,
    })
}

/// Delete the shift `name` as `asked` says. Every check runs again first.
///
/// # Errors
/// Why nothing was deleted.
pub fn delete(site: &Site, name: &str, asked: &Asked) -> Result<(), String> {
    let shown = preview(site, name)?;
    if let Some(who) = &shown.at_work {
        return Err(format!("{who}; wait until nobody works on the shift"));
    }
    if asked.name != name {
        return Err(format!(
            "type the shift's name {name} to delete it; {} was typed",
            asked.name
        ));
    }
    let (site, live) = ready(site, name)?;
    if live.is_link() || !is_plain_folder(&live) {
        return Err(format!(
            "refusing to delete {}: the folder is a link, or is not the shift's own",
            live.display()
        ));
    }
    if let Some(link) = link_on_the_way(site.state().root(), &live) {
        return Err(format!(
            "refusing to delete {}: {} is a link",
            live.display(),
            link.display()
        ));
    }
    check_asked(&shown, asked)?;
    check_shown(&shown, asked)?;
    let held = held_of(&site, name)?;
    let owner = owner_checkout(&site);
    for path in &asked.uncommitted {
        if asked.worktrees.iter().any(|p| p == path) {
            continue;
        }
        let one = held
            .iter()
            .find(|h| h.worktree.path.display().to_string() == *path)
            .ok_or_else(|| format!("{path} is not a worktree of this shift"))?;
        let files = files_shown(&shown, asked, path);
        discard_uncommitted(one, owner.as_deref(), &site, &files)?;
    }
    for path in &asked.worktrees {
        let one = held
            .iter()
            .find(|h| h.worktree.path.display().to_string() == *path)
            .ok_or_else(|| format!("{path} is not a worktree of this shift"))?;
        let files = files_shown(&shown, asked, path);
        take_worktree(one, asked, owner.as_deref(), &site, &files)?;
    }
    for branch in &asked.branches {
        take_branch(&held, branch)?;
    }
    drop_agents(&site, name)?;
    let gone = live.clone();
    drop_folder(&live)?;
    rewrite_links(site.state().root(), &gone)?;
    decision_pages::pages(&site)?;
    if let Some(root) = crate::filing::archive::root(&site) {
        crate::record::history::history_table(&root)
            .map_err(|e| format!("the history index was not rebuilt: {e}"))?;
    }
    Ok(())
}

/// The site of the shift `name` and its live folder, when the shift may be deleted.
fn ready(site: &Site, name: &str) -> Result<(Site, PathBuf), String> {
    let site = site.for_shift(name);
    if site.parent_shift().is_some() {
        return Err("only a shift is deleted, never one of its agents".into());
    }
    let Some(rel) = shift_dir(site.state(), name) else {
        return Err(format!("{name} is not a shift of this project"));
    };
    let live = site.state().root().join(rel);
    if !live.is_named() {
        return Err(format!("there is no shift {name}"));
    }
    match shift_history::state(&site) {
        ShiftState::Armed => Err("the shift is at work; stop it first".into()),
        ShiftState::Stopped | ShiftState::Ended | ShiftState::NotArmed => Ok((site, live)),
    }
}

/// Every recorded worktree of the shift and of its agents.
fn held_of(site: &Site, name: &str) -> Result<Vec<Held>, String> {
    let mut out = recorded(site)?;
    for agent in agents::of(site, name) {
        out.extend(recorded(&site.for_shift(&agent))?);
    }
    Ok(out)
}

fn recorded(site: &Site) -> Result<Vec<Held>, String> {
    let mut out = Vec::new();
    for (_, record) in checkouts::records(site) {
        match Worktree::read(&record) {
            Ok(Some(worktree)) => out.push(Held { worktree, record }),
            Ok(None) => {}
            Err(why) => return Err(why),
        }
    }
    Ok(out)
}

fn owner_checkout(site: &Site) -> Option<PathBuf> {
    work_target::owner_work_target(site).ok()
}

/// Whether the shift worked in a checkout of the owner's, not in a worktree made for it.
fn is_owner_checkout(worktree: &Worktree, owner: Option<&Path>) -> bool {
    same(&worktree.path, &worktree.checkout) || owner.is_some_and(|o| same(&worktree.path, o))
}

/// The repositories that hold the shift's branch `branch`, each once: a shift of a workspace has one
/// of the same name in every repository it works in.
fn repositories_of(held: &[Held], branch: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for one in held.iter().filter(|h| h.worktree.branch == branch) {
        let checkout = &one.worktree.checkout;
        let repo = if checkout.holds_folder() {
            checkout
        } else {
            &one.worktree.path
        };
        if !out.iter().any(|known| same(known, repo)) {
            out.push(repo.clone());
        }
    }
    out
}

fn is_current(repo: &Path, branch: &str) -> bool {
    git::branch(repo).as_deref() == Some(branch)
}

fn uncommitted_of(one: &Held) -> Result<Vec<String>, String> {
    if !one.worktree.path.holds_folder() {
        return Ok(Vec::new());
    }
    worktree_contents::lost(
        &one.worktree.path,
        &one.worktree.checkout,
        &worktree_contents::known(&one.record),
    )
    .map_err(|why| why.to_string())
}

/// What deleting `branch` from `repos` would lose: merged only when it is in every one of them, and
/// the commits lost in all of them together.
fn branch_listed(repos: &[PathBuf], branch: &str) -> Result<BranchListed, String> {
    let mut merged = true;
    let mut names = BTreeSet::new();
    let mut commits_lost = 0;
    for repo in repos {
        let git_failed =
            |why: String| format!("Git cannot say what deleting {branch} would lose: {why}");
        match merged_into(repo, branch).map_err(git_failed)? {
            Some(into) => {
                names.insert(into);
            }
            None => merged = false,
        }
        commits_lost += git::commits_only_on(repo, branch).map_err(git_failed)?;
    }
    let names: Vec<String> = names.into_iter().collect();
    Ok(BranchListed {
        name: branch.to_owned(),
        merged,
        into: merged.then(|| names.join(", ")),
        commits_lost,
    })
}

/// The branch of `repo` that holds all of `branch`: the one checked out in it when that does, else
/// the first that does.
fn merged_into(repo: &Path, branch: &str) -> Result<Option<String>, String> {
    let current = git::branch(repo);
    for other in current.into_iter().chain(git::heads_and_remotes(repo)?) {
        if other != branch && git::contains(repo, &other, branch)? {
            return Ok(Some(other));
        }
    }
    Ok(None)
}

fn title_of(site: &Site, live: &Path) -> String {
    let list = site
        .path("punch-list")
        .and_then(|path| fs::read_to_string(path).ok());
    let folder = live
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    nightshift_domain::shift_records::title_or_folder(list.as_deref(), &folder)
}

/// That every named worktree, uncommitted list and branch is one the preview showed.
fn check_asked(shown: &Preview, asked: &Asked) -> Result<(), String> {
    for path in &asked.worktrees {
        let Some(one) = shown.worktrees.iter().find(|w| w.path == *path) else {
            return Err(format!("{path} is not a worktree of this shift"));
        };
        if !one.uncommitted.is_empty() && !asked.uncommitted.iter().any(|p| p == path) {
            return Err(format!(
                "the worktree {path} holds uncommitted work; tick Delete the uncommitted work first"
            ));
        }
    }
    for path in &asked.uncommitted {
        let Some(one) = shown.worktrees.iter().find(|w| w.path == *path) else {
            return Err(format!("{path} is not a worktree of this shift"));
        };
        if one.uncommitted.is_empty() {
            return Err(format!("{path} has no uncommitted work to delete"));
        }
    }
    for branch in &asked.branches {
        if !shown.branches.iter().any(|b| b.name == *branch) {
            return Err(format!("{branch} is not a branch of this shift"));
        }
        if shown
            .worktrees
            .iter()
            .any(|w| w.branch == *branch && !asked.worktrees.iter().any(|p| p == &w.path))
        {
            return Err(format!(
                "the branch {branch} is still checked out in a worktree that stays"
            ));
        }
    }
    Ok(())
}

/// That the uncommitted files the window showed are still the ones in each named worktree.
fn check_shown(shown: &Preview, asked: &Asked) -> Result<(), String> {
    if asked.shown.is_empty() {
        return Ok(());
    }
    for path in &asked.uncommitted {
        let Some((_, files)) = asked.shown.iter().find(|(p, _)| p == path) else {
            return Err(format!(
                "the uncommitted files of {path} were not named as the window showed them"
            ));
        };
        let Some(one) = shown.worktrees.iter().find(|w| w.path == *path) else {
            return Err(format!("{path} is not a worktree of this shift"));
        };
        if one.uncommitted != *files {
            return Err(format!(
                "the uncommitted files in {path} are not the ones shown"
            ));
        }
    }
    Ok(())
}

fn files_shown(shown: &Preview, asked: &Asked, path: &str) -> Vec<String> {
    asked
        .shown
        .iter()
        .find(|(p, _)| p == path)
        .map(|(_, files)| files.clone())
        .or_else(|| {
            shown
                .worktrees
                .iter()
                .find(|w| w.path == path)
                .map(|w| w.uncommitted.clone())
        })
        .unwrap_or_default()
}

/// That `one` is a worktree this delete may change, and that it still holds `shown`.
fn open_worktree(
    one: &Held,
    owner: Option<&Path>,
    site: &Site,
    shown: &[String],
) -> Result<Vec<String>, String> {
    let path = &one.worktree.path;
    if is_owner_checkout(&one.worktree, owner) {
        return Err(format!(
            "refusing to delete {}: it is the owner's own checkout",
            path.display()
        ));
    }
    if path.is_link() {
        return Err(format!(
            "refusing to delete {}: the worktree is a link",
            path.display()
        ));
    }
    if let Some(link) = link_on_the_way(site.workspace(), path) {
        return Err(format!(
            "refusing to delete {}: {} is a link",
            path.display(),
            link.display()
        ));
    }
    if !belongs(site.workspace(), path, &one.worktree.checkout) {
        return Err(format!(
            "{} does not belong to this project",
            path.display()
        ));
    }
    let now = uncommitted_of(one)?;
    if now != shown {
        return Err(format!(
            "the uncommitted files in {} are not the ones shown",
            path.display()
        ));
    }
    Ok(now)
}

/// Discard the uncommitted files the window showed in a worktree that stays.
fn discard_uncommitted(
    one: &Held,
    owner: Option<&Path>,
    site: &Site,
    shown: &[String],
) -> Result<(), String> {
    open_worktree(one, owner, site, shown)?;
    let folder = &one.worktree.path;
    let mut done = Vec::new();
    for file in shown {
        if let Err(why) = discard_file(folder, file) {
            return Err(if done.is_empty() {
                format!("{file} in {} was not discarded: {why}", folder.display())
            } else {
                format!(
                    "{file} in {} was not discarded: {why}; already discarded: {}",
                    folder.display(),
                    done.join(", ")
                )
            });
        }
        done.push(file.clone());
    }
    Ok(())
}

/// Put one listed file back as HEAD has it, or remove it when HEAD does not.
fn discard_file(folder: &Path, file: &str) -> Result<(), String> {
    let path = listed_in(folder, file)?;
    if in_head(folder, file) {
        git::asked(
            folder,
            &[
                "--literal-pathspecs",
                "restore",
                "--source=HEAD",
                "--staged",
                "--worktree",
                "--",
                file,
            ],
        )
        .map(drop)
        .map_err(|why| format!("it was not put back to HEAD: {why}"))?;
        return Ok(());
    }
    if in_index(folder, file) {
        git::asked(folder, &["--literal-pathspecs", "rm", "-f", "--", file])
            .map(drop)
            .map_err(|why| format!("it was not removed: {why}"))?;
        return Ok(());
    }
    if path.is_named() {
        write::drop_path(&path).map_err(|e| format!("it was not removed: {e}"))?;
    }
    Ok(())
}

/// `file` under `folder`, when it names a path inside that worktree.
fn listed_in(folder: &Path, file: &str) -> Result<PathBuf, String> {
    let rel = Path::new(file);
    if rel.as_os_str().is_empty()
        || rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        })
    {
        return Err(format!("{file} is not a file of the worktree"));
    }
    Ok(folder.join(rel))
}

fn in_head(folder: &Path, file: &str) -> bool {
    git::printed(
        folder,
        &[
            "--literal-pathspecs",
            "ls-tree",
            "-z",
            "--name-only",
            "HEAD",
            "--",
            file,
        ],
    )
    .is_some_and(|out| !out.is_empty())
}

fn in_index(folder: &Path, file: &str) -> bool {
    git::succeeds(
        folder,
        &[
            "--literal-pathspecs",
            "ls-files",
            "--error-unmatch",
            "--",
            file,
        ],
    )
}

/// Take the worktree away after checking it still belongs to this shift and holds the files shown.
fn take_worktree(
    one: &Held,
    asked: &Asked,
    owner: Option<&Path>,
    site: &Site,
    shown: &[String],
) -> Result<(), String> {
    let path = &one.worktree.path;
    let now = open_worktree(one, owner, site, shown)?;
    if !now.is_empty()
        && !asked
            .uncommitted
            .iter()
            .any(|p| p == &path.display().to_string())
    {
        return Err(format!(
            "the worktree {} holds uncommitted work; tick Delete the uncommitted work first",
            path.display()
        ));
    }
    let spot = Spot {
        repository: &one.worktree.checkout,
        record: &one.record,
        home: path,
    };
    let expect = now.clone();
    let checkout = one.worktree.checkout.clone();
    let record = one.record.clone();
    let look = |folder: &Path| {
        worktree_contents::vacant(folder).map_err(|why| why.to_string())?;
        let files = worktree_contents::lost(folder, &checkout, &worktree_contents::known(&record))
            .map_err(|why| why.to_string())?;
        if files != expect {
            return Err("the uncommitted files are not the ones shown".into());
        }
        Ok(())
    };
    if now.is_empty() {
        look(path)?;
        git::asked(
            &one.worktree.checkout,
            &["worktree", "remove", &path.display().to_string()],
        )
        .map(drop)
        .map_err(|why| format!("{} was not removed: {why}", path.display()))?;
    } else {
        spot.take_whole(&look)?;
    }
    if is_plain_file(&one.record) {
        write::drop_path(&one.record).map_err(|e| {
            format!(
                "the worktree record {} was not removed: {e}",
                one.record.display()
            )
        })?;
    }
    Ok(())
}

/// Delete `branch` from every repository of the shift that holds it, once none of them needs it.
fn take_branch(held: &[Held], branch: &str) -> Result<(), String> {
    for one in held.iter().filter(|h| h.worktree.branch == branch) {
        let path = &one.worktree.path;
        if path.holds_folder() && is_current(path, branch) {
            return Err(format!(
                "the branch {branch} is still checked out in {}",
                path.display()
            ));
        }
    }
    let repos = repositories_of(held, branch);
    if let Some(repo) = repos.iter().find(|repo| is_current(repo, branch)) {
        return Err(format!(
            "refusing to delete the branch {branch}: it is checked out in {}",
            repo.display()
        ));
    }
    for repo in &repos {
        git::asked(repo, &["branch", "-D", branch])
            .map(drop)
            .map_err(|why| {
                format!(
                    "the branch {branch} was not deleted from {}: {why}",
                    repo.display()
                )
            })?;
    }
    Ok(())
}

/// Agent folders that sit beside the shift, from an earlier layout.
fn drop_agents(site: &Site, name: &str) -> Result<(), String> {
    let Some(rel) = shift_dir(site.state(), name) else {
        return Ok(());
    };
    let live = site.state().root().join(&rel);
    for agent in agents::of(site, name) {
        let Some(agent_rel) = shift_dir(site.state(), &agent) else {
            continue;
        };
        let dir = site.state().root().join(agent_rel);
        if dir.starts_with(&live) {
            continue;
        }
        if dir.is_link() {
            return Err(format!(
                "refusing to delete {}: the agent's folder is a link",
                dir.display()
            ));
        }
        if dir.is_named() {
            drop_folder(&dir)?;
        }
    }
    Ok(())
}

/// Remove `folder` without following a link.
fn drop_folder(folder: &Path) -> Result<(), String> {
    if folder.is_link() {
        return write::drop_path(folder)
            .map_err(|e| format!("{} was not removed: {e}", folder.display()));
    }
    if !folder.is_named() {
        return Ok(());
    }
    if !is_plain_folder(folder) {
        return write::drop_path(folder)
            .map_err(|e| format!("{} was not removed: {e}", folder.display()));
    }
    let all =
        fs::paths_in(folder).map_err(|e| format!("{} cannot be listed: {e}", folder.display()))?;
    for path in all {
        if path.is_link() || !path.holds_folder() {
            write::drop_path(&path)
                .map_err(|e| format!("{} was not removed: {e}", path.display()))?;
        } else {
            drop_folder(&path)?;
        }
    }
    fs::remove_dir(folder).map_err(|e| format!("{} was not removed: {e}", folder.display()))
}

/// Every Markdown link of the records that led into `gone` becomes its own words, so no link is left
/// broken. A repository inside the records folder, such as a worktree, is not a record and stays.
fn rewrite_links(root: &Path, gone: &Path) -> Result<(), String> {
    let mut pages = Vec::new();
    walk(root, root, &mut |rel, is_file| {
        if is_file && has_extension(rel, "md") {
            pages.push(root.join(rel));
        }
    });
    for page in pages {
        let read = fs::read(&page).map_err(|e| format!("{} was not read: {e}", page.display()))?;
        // A page that is not text has no link to follow.
        let Ok(text) = String::from_utf8(read) else {
            continue;
        };
        let from = page.parent().unwrap_or(root);
        let Some(now) = archive::unlinked(&text, |target| leads_into(root, from, target, gone))
        else {
            continue;
        };
        let changed = revise(&page, text.as_bytes(), Some(now.as_bytes()))
            .map_err(|e| format!("{} was not written: {e}", page.display()))?;
        if changed == Revised::Changed {
            return Err(format!(
                "{} changed while its links were updated",
                page.display()
            ));
        }
    }
    Ok(())
}

fn leads_into(root: &Path, from: &Path, target: &str, gone: &Path) -> bool {
    let bare = target.split('#').next().unwrap_or(target);
    if bare.is_empty() || bare.contains("://") {
        return false;
    }
    let Some(gone_rel) = under_root(root, gone) else {
        return false;
    };
    let resolved = if nightshift_domain::path_text::is_absolute(bare) {
        match under_root(root, Path::new(bare)) {
            Some(rel) => rel,
            None => return false,
        }
    } else {
        let Some(from_rel) = under_root(root, from) else {
            return false;
        };
        archive::resolve(&from_rel, bare)
    };
    resolved == gone_rel || resolved.starts_with(&format!("{gone_rel}/"))
}

/// `path` relative to the records `root`, written with `/`.
fn under_root(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root)
        .ok()
        .map(crate::filing::filing_links::place)
}
