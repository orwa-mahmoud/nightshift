//! The worktree phase in a workspace: one worktree and branch in each repository the shift, or an
//! agent's item, works in, side by side in one folder. Everything is looked at before anything is
//! made, and each worktree is recorded before it is made, so a start that was cut short goes on
//! from what it left.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::branch_name::Problem;
use nightshift_domain::punch::ItemState;
use nightshift_domain::repositories::Repository;
use nightshift_infra::checkouts;
use nightshift_infra::site::Site;
use nightshift_infra::verdicts::Verdicts;
use nightshift_infra::work_mode::WorkMode;
use nightshift_infra::work_target::Worktree;
use nightshift_infra::{bases, prefs, records, repositories, worktree_release};

use super::worktree::{
    current_branch, exists_or_link, git, has_branch, on_branch, prepare, shift_branch,
    worktree_root,
};
use super::Opts;

/// The field of a worktree's record that says its files and its preparation are done.
const READY: &str = "ready";

/// How a repository's worktree comes to be.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// It is there, and ready to work in.
    Keep,
    /// It is there, and was not prepared to the end.
    Finish,
    /// It is made, on a new branch or on one there is.
    Add { new_branch: bool },
}

/// One repository's worktree.
struct Part {
    name: String,
    /// The owner's checkout it is made from.
    top: PathBuf,
    wt: PathBuf,
    branch: String,
    base: String,
    step: Step,
}

/// Why nothing is made: what is wrong, and what to do about it.
type Wrong = (String, &'static str);

const AGAIN: &str = "settle what is named, then run this again; nothing was made or changed";

/// The repositories the open items of the shift work in together.
fn shift_scope(site: &Site, chosen: &[Repository]) -> Result<Vec<Repository>, String> {
    let text = nightshift_infra::punch_file::text(site);
    let mut names = BTreeSet::new();
    for item in nightshift_domain::punch::items(&text) {
        if item.state == ItemState::Open {
            names.extend(
                repositories::scope_of(site, &item.id)?
                    .into_iter()
                    .map(|r| r.name),
            );
        }
    }
    Ok(chosen
        .iter()
        .filter(|r| names.is_empty() || names.contains(&r.name))
        .cloned()
        .collect())
}

/// Whether two paths name one folder, also when it is gone and only its parent can be asked.
fn same(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| {
        let up = p
            .parent()
            .and_then(|up| nightshift_infra::paths::resolved(up).ok());
        up.zip(p.file_name()).map(|(up, name)| up.join(name))
    };
    a == b || real(a).is_some_and(|r| real(b) == Some(r))
}

/// The folder the branch `branch` of the repository at `top` is checked out in, and whether Git
/// still lists `wt` although its folder is gone.
pub(super) fn held(top: &Path, branch: &str, wt: &Path) -> (Option<PathBuf>, bool) {
    let listed = git(top, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let (mut holder, mut lost, mut at) = (None, false, PathBuf::new());
    for line in listed.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            at = PathBuf::from(path);
            lost |= same(&at, wt) && !at.is_dir();
        } else if line.strip_prefix("branch refs/heads/") == Some(branch) && at.is_dir() {
            holder = Some(at.clone());
        }
    }
    (holder, lost)
}

/// Whether the repository at `top` has a branch whose name opens or continues `branch`: Git keeps
/// `a` as a file and `a/b` in a folder called `a`, so it cannot hold both.
fn clashes(top: &Path, branch: &str) -> bool {
    let opens = branch
        .match_indices('/')
        .any(|(at, _)| has_branch(top, &branch[..at]));
    opens
        || git(
            top,
            &[
                "for-each-ref",
                "--count=1",
                &format!("refs/heads/{branch}/"),
            ],
        )
        .is_some_and(|found| !found.is_empty())
}

/// What in the repository at `top` keeps a shift from starting on `branch`; `None` when nothing
/// does. The branch the checkout itself is on is one a shift works on there.
pub(crate) fn unusable(top: &Path, branch: &str) -> Option<Problem> {
    if current_branch(top) == branch {
        return None;
    }
    if clashes(top, branch) {
        return Some(Problem::Clash);
    }
    held(top, branch, Path::new("")).0.map(|_| Problem::Held)
}

/// Why a worktree whose folder is gone cannot come back: its branch, which held its commits, is
/// gone too.
fn gone(repository: &str, w: &Worktree) -> Wrong {
    (
        format!(
            "{}the folder {} is gone, and so is its branch {} with the commits made on it",
            named(repository),
            w.path.display(),
            w.branch
        ),
        "bring the branch back with git branch <name> <commit>, then run this again",
    )
}

/// What opens a line about `repository`; nothing for a project's only one.
fn named(repository: &str) -> String {
    if repository.is_empty() {
        String::new()
    } else {
        format!("{repository}: ")
    }
}

/// Refuses a shift whose worktrees on record are another project's: what it did would be done there.
pub(super) fn ours(site: &Site, v: &mut Verdicts) -> Result<(), u8> {
    worktree_release::ours(site).map_err(|(why, repair)| {
        v.refuse(&format!("worktree {why}"));
        v.repair(&repair);
        1
    })
}

/// Refuses a shift that cannot go on from its own commits: a worktree on record whose folder is
/// gone, and cannot be made again on the branch the record names. An agent's is left to its Start,
/// which makes it anew from the shift's worktree.
pub(super) fn lost(site: &Site, v: &mut Verdicts) -> Result<(), u8> {
    if site.parent_shift().is_some() || prefs::pref(site, "shift", "isolation") != "worktree" {
        return Ok(());
    }
    ours(site, v)?;
    let wrong: Vec<Wrong> = match checkouts::recorded(site) {
        Err(why) => vec![(why, AGAIN)],
        Ok(own) => own
            .into_iter()
            .filter(|c| !exists_or_link(&c.worktree.path))
            .filter_map(|c| {
                let w = &c.worktree;
                let made = c.repository.is_empty() || records::field(w.record(), READY).is_some();
                if made && !has_branch(&w.checkout, &w.branch) {
                    return Some(gone(&c.repository, w));
                }
                let at = held(&w.checkout, &w.branch, &w.path).0?;
                Some((
                    format!(
                        "{}the folder {} is gone, and its branch {} is checked out in {}",
                        named(&c.repository),
                        w.path.display(),
                        w.branch,
                        at.display()
                    ),
                    "put that checkout on another branch, then run this again",
                ))
            })
            .collect(),
    };
    for (why, repair) in &wrong {
        v.refuse(&format!("worktree {why}"));
        v.repair(repair);
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(1)
    }
}

struct Phase<'a> {
    site: &'a Site,
    shift_id: &'a str,
    root: PathBuf,
}

impl Phase<'_> {
    /// The worktree a record names, kept, finished or made again.
    fn on_record(one: checkouts::Checkout) -> Result<Part, Wrong> {
        let w = one.worktree;
        let ready = records::field(w.record(), READY).is_some();
        let step = if on_branch(&w.path, &w.branch) {
            if ready {
                Step::Keep
            } else {
                Step::Finish
            }
        } else if exists_or_link(&w.path) {
            return Err((
                format!(
                    "{}: {} is not on {}, the branch its record names",
                    one.repository,
                    w.path.display(),
                    w.branch
                ),
                "put that worktree back on its branch, then run this again",
            ));
        } else {
            if let (Some(at), _) = held(&w.checkout, &w.branch, &w.path) {
                return Err((
                    format!(
                        "{}: {} is checked out in {}",
                        one.repository,
                        w.branch,
                        at.display()
                    ),
                    "put that checkout on another branch, then run this again",
                ));
            }
            let new_branch = !has_branch(&w.checkout, &w.branch);
            if new_branch && ready {
                return Err(gone(&one.repository, &w));
            }
            Step::Add { new_branch }
        };
        Ok(Part {
            name: one.repository,
            top: w.checkout,
            wt: w.path,
            branch: w.branch,
            base: w.base,
            step,
        })
    }

    /// A worktree of `repository` that no record names yet, in `folder` on `branch`, which starts
    /// at `base` when it is new.
    fn fresh(
        &self,
        repository: &Repository,
        folder: &Path,
        branch: &str,
        base: impl FnOnce(&Path) -> Result<String, String>,
    ) -> Result<Part, Wrong> {
        let name = &repository.name;
        let top = self.site.workspace().join(&repository.path);
        let wt = folder.join(name);
        let exists = has_branch(&top, branch);
        if !exists && clashes(&top, branch) {
            return Err((
                format!("{name}: {}", Problem::Clash.of_name(branch)),
                "pass another branch name, then run this again",
            ));
        }
        let (holder, _) = held(&top, branch, &wt);
        if let Some(at) = holder.filter(|at| !same(at, &wt)) {
            return Err((
                format!("{name}: {branch} is checked out in {}", at.display()),
                "put that checkout on another branch, or pass another branch name, then run this again",
            ));
        }
        let step = if on_branch(&wt, branch) {
            Step::Finish
        } else if exists_or_link(&wt) {
            return Err((
                format!(
                    "{name}: {} already exists and is not on {branch}",
                    wt.display()
                ),
                "move that folder aside without deleting it, then run this again",
            ));
        } else {
            Step::Add {
                new_branch: !exists,
            }
        };
        let from = if exists {
            git(
                &top,
                &["merge-base", "HEAD", &format!("refs/heads/{branch}")],
            )
            .or_else(|| git(&top, &["rev-parse", &format!("refs/heads/{branch}")]))
            .ok_or_else(|| format!("{branch} cannot be read"))
        } else {
            base(&top)
        }
        .map_err(|why| (format!("{name}: {why}"), AGAIN))?;
        Ok(Part {
            name: name.clone(),
            top,
            wt,
            branch: branch.to_owned(),
            base: from,
            step,
        })
    }

    /// The branch the shift takes in every repository: the one its records name, the one it was
    /// started with, or one of its own that no repository has yet. `true` when it was asked for.
    fn branch(&self, own: &[checkouts::Checkout], scope: &[Repository]) -> Option<(String, bool)> {
        let chosen = self
            .site
            .path("shift-branch")
            .filter(|p| p.is_file())
            .and_then(|p| records::first_line(&p))
            .filter(|b| !b.is_empty());
        if let Some(branch) = chosen {
            return Some((branch, true));
        }
        if let Some(one) = own.first() {
            return Some((one.worktree.branch.clone(), false));
        }
        let name = shift_branch(self.site, self.shift_id);
        (1..1000)
            .map(|n| match n {
                1 => name.clone(),
                _ => format!("{name}-{n}"),
            })
            .find(|b| {
                !scope
                    .iter()
                    .any(|r| has_branch(&self.site.workspace().join(&r.path), b))
            })
            .map(|b| (b, false))
    }

    /// The shift's worktrees: those on record, and one for each other repository of `scope`.
    fn shift(&self, scope: &[Repository]) -> Vec<Result<Part, Wrong>> {
        let own = match checkouts::recorded(self.site) {
            Ok(own) => own,
            Err(why) => return vec![Err((why, AGAIN))],
        };
        let Some((branch, asked)) = self.branch(&own, scope) else {
            return vec![Err((
                "no free name for the shift's branch".to_owned(),
                "name this shift differently on the punch list's title line, then run Start again",
            ))];
        };
        let folder = own
            .first()
            .and_then(|c| c.worktree.path.parent())
            .map_or_else(|| self.root.join(self.shift_id), Path::to_path_buf);
        let missing: Vec<&Repository> = scope
            .iter()
            .filter(|r| !own.iter().any(|c| c.repository == r.name))
            .collect();
        let mut all: Vec<_> = own.into_iter().map(Self::on_record).collect();
        all.extend(missing.into_iter().map(|r| {
            self.fresh(r, &folder, &branch, |top| {
                if asked {
                    return bases::of(top);
                }
                first_commit(top)
            })
        }));
        all
    }

    /// The worktrees of an agent that works `item` as `role`: each on a branch of its own from
    /// the commit the shift's worktree there stands on now.
    fn agent(
        &self,
        parent: &Site,
        role: &str,
        item: &str,
        scope: &[Repository],
    ) -> Vec<Result<Part, Wrong>> {
        let wrong = |why: String| vec![Err((why, AGAIN))];
        let (own, ours) = match (checkouts::recorded(self.site), checkouts::recorded(parent)) {
            (Ok(own), Ok(ours)) => (own, ours),
            (Err(why), _) | (_, Err(why)) => return wrong(why),
        };
        let folder = self.root.join(format!("{}-{role}-{item}", self.shift_id));
        let missing: Vec<&Repository> = scope
            .iter()
            .filter(|r| !own.iter().any(|c| c.repository == r.name))
            .collect();
        let mut all: Vec<_> = own.into_iter().map(Self::on_record).collect();
        for r in missing {
            let Some(from) = ours.iter().find(|c| c.repository == r.name) else {
                all.push(Err((
                    format!("{}: the shift has no worktree there to branch from", r.name),
                    AGAIN,
                )));
                continue;
            };
            let at = &from.worktree;
            let branch = format!("{}-{role}-{item}", at.branch);
            all.push(self.fresh(r, &folder, &branch, |_| {
                git(&at.path, &["rev-parse", "HEAD"])
                    .ok_or_else(|| format!("{} cannot be read", at.path.display()))
            }));
        }
        all
    }

    fn record(&self, p: &Part) -> std::io::Result<PathBuf> {
        let file = checkouts::record(self.site, &p.name)
            .ok_or_else(|| std::io::Error::other("this layout keeps no record of worktrees"))?;
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        nightshift_infra::write::replace(
            &file,
            &format!(
                "path={}\nbranch={}\nbase={}\ncheckout={}\nshift={}\nrepository={}\n",
                p.wt.display(),
                p.branch,
                p.base,
                p.top.display(),
                self.shift_id,
                p.name
            ),
        )?;
        Ok(file)
    }

    /// Add the worktree of `p`, when it is not there yet.
    fn add(p: &Part) -> Result<(), String> {
        let Step::Add { new_branch } = p.step else {
            return Ok(());
        };
        if let Some(folder) = p.wt.parent() {
            fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        }
        let wt = p.wt.display().to_string();
        let mut args = vec!["worktree", "add", "-q"];
        if held(&p.top, &p.branch, &p.wt).1 {
            // Git still lists the folder that is gone.
            args.push("--force");
        }
        if new_branch {
            args.extend(["-b", &p.branch, &wt, &p.base]);
        } else {
            args.extend([wt.as_str(), p.branch.as_str()]);
        }
        let out = Command::new("git")
            .arg("-C")
            .arg(&p.top)
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&out.stderr);
        Err(said
            .trim_end()
            .lines()
            .last()
            .unwrap_or("git failed")
            .to_owned())
    }

    /// Make one repository's worktree ready: added, the owner's files copied in, prepared.
    fn make(&self, v: &mut Verdicts, p: &Part, copies: &[(String, String)]) -> Result<(), u8> {
        let refuse = |v: &mut Verdicts, why: &str| {
            v.refuse(&format!("worktree {}: {why}", p.name));
            v.repair("fix what is named, then run this again; it goes on from the worktrees already made");
            1
        };
        Self::add(p).map_err(|why| {
            refuse(
                v,
                &format!(
                    "git could not add {} on {}: {why}",
                    p.wt.display(),
                    p.branch
                ),
            )
        })?;
        let mut brought = Vec::new();
        for (_, file) in copies.iter().filter(|(name, _)| *name == p.name) {
            let to = p.wt.join(file);
            to.parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::copy(p.top.join(file), &to))
                .map_err(|e| refuse(v, &format!("{file} could not be copied in: {e}")))?;
            brought.push(file.clone());
        }
        prepare(self.site, v, &p.name, &p.wt, false)?;
        let file = checkouts::record(self.site, &p.name).unwrap_or_default();
        worktree_release::note_copied(&file, &brought)
            .and_then(|()| records::set(&file, READY, "yes"))
            .map_err(|e| refuse(v, &format!("its record was not written: {e}")))
    }
}

/// The files of `shift.copyIn`, each with the repository it is copied in: `<repository>/<path>`
/// names one repository's file, and a plain path the file of every repository that has it.
fn copies(site: &Site, v: &mut Verdicts, parts: &[Part]) -> Vec<(String, String)> {
    let listed = prefs::pref(site, "shift", "copyIn");
    let entries: Vec<String> = serde_json::from_str(&listed).unwrap_or_default();
    let mut out = Vec::new();
    for entry in entries.iter().filter(|e| !e.is_empty()) {
        let framed = format!("/{entry}/");
        if framed.contains("/../") || framed.starts_with("//") {
            v.warn(&format!(
                "worktree copyIn entry {entry} leaves the repository - not copied"
            ));
            continue;
        }
        let before = out.len();
        let has =
            |p: &Part, file: &str| nightshift_infra::state_dir::is_plain_file(&p.top.join(file));
        let named = entry
            .split_once('/')
            .and_then(|(name, file)| Some((parts.iter().find(|p| p.name == name)?, file)))
            .filter(|(p, file)| has(p, file));
        if let Some((p, file)) = named {
            out.push((p.name.clone(), file.to_owned()));
        } else {
            out.extend(
                parts
                    .iter()
                    .filter(|p| has(p, entry))
                    .map(|p| (p.name.clone(), entry.clone())),
            );
        }
        if out.len() == before {
            v.warn(&format!(
                "worktree copyIn entry {entry} is not a regular file in any of the repositories - not copied"
            ));
        }
    }
    out
}

/// What the phase makes or keeps, or every reason it makes nothing.
fn plan(site: &Site, shift_id: &str) -> Result<Vec<Part>, Vec<Wrong>> {
    let phase = Phase {
        site,
        shift_id,
        root: worktree_root(site),
    };
    let one = |why: String| vec![(why, AGAIN)];
    let chosen = repositories::selected(site)
        .map_err(|all| all.into_iter().map(|why| (why, AGAIN)).collect::<Vec<_>>())?;
    let agent = nightshift_infra::competition::role_of(site);
    let found = match agent {
        Some((role, parent, item)) => {
            let parent = site.for_shift(&parent);
            let scope = repositories::scope_of(&parent, &item).map_err(one)?;
            phase.agent(&parent, &role.word(), &item, &scope)
        }
        None => phase.shift(&shift_scope(site, &chosen).map_err(one)?),
    };
    let (good, bad): (Vec<_>, Vec<_>) = found.into_iter().partition(Result::is_ok);
    if bad.is_empty() {
        Ok(good.into_iter().filter_map(Result::ok).collect())
    } else {
        Err(bad.into_iter().filter_map(Result::err).collect())
    }
}

fn said(p: &Part) -> String {
    let base: String = p.base.chars().take(7).collect();
    let how = match p.step {
        Step::Keep => "kept".to_owned(),
        _ => format!("from {base}"),
    };
    format!(
        "worktree {}: {} branch {} {how}",
        p.name,
        p.wt.display(),
        p.branch
    )
}

/// Run the phase. Returns the exit status.
pub fn run(site: &Site, o: &Opts, v: &mut Verdicts, shift_id: &str) -> u8 {
    if let Some((_, parent, _)) = nightshift_infra::competition::role_of(site) {
        // The shift may not have worked in all of the item's repositories yet.
        let code = ready(&site.for_shift(&parent), o, v, shift_id, false);
        if code != 0 {
            return code;
        }
    }
    ready(site, o, v, shift_id, true)
}

/// Bring the site's own worktrees about. With `tell` each one is named, else only a new one is.
fn ready(site: &Site, o: &Opts, v: &mut Verdicts, shift_id: &str, tell: bool) -> u8 {
    let parts = match plan(site, shift_id) {
        Ok(parts) => parts,
        Err(wrong) => {
            for (why, repair) in wrong {
                v.refuse(&format!("worktree {why}"));
                v.repair(repair);
            }
            return 1;
        }
    };
    if o.dry_run {
        for p in &parts {
            v.ok(&format!("{} (dry-run)", said(p)));
        }
        return 0;
    }
    let phase = Phase {
        site,
        shift_id,
        root: PathBuf::new(),
    };
    let unwritten = |v: &mut Verdicts, e: &std::io::Error| {
        v.refuse(&format!("worktree its record was not written: {e}"));
        v.repair("check that .nightshift/ is writable, then run this again");
        1
    };
    for p in &parts {
        let written = if p.step == Step::Keep {
            // A shift that is continued takes its worktrees under its new id.
            let file = checkouts::record(site, &p.name).unwrap_or_default();
            records::set(&file, "shift", shift_id)
        } else {
            phase.record(p).map(|_| ())
        };
        if let Err(e) = written {
            return unwritten(v, &e);
        }
    }
    let copies = copies(site, v, &parts);
    for p in &parts {
        let made = if p.step == Step::Keep {
            prepare(site, v, &p.name, &p.wt, true)
        } else {
            phase.make(v, p, &copies)
        };
        if let Err(code) = made {
            return code;
        }
        if tell || p.step != Step::Keep {
            v.ok(&said(p));
        }
    }
    0
}

/// What keeps a shift of the plan `text` from getting its worktree in the repositories it works in,
/// on `branch` or, when that is empty, on one of its own: read before anything moves.
pub fn unready(site: &Site, branch: &str, text: &str) -> Vec<String> {
    let scope = match in_scope(site, text) {
        Ok(scope) => scope,
        Err(wrong) => return wrong,
    };
    let phase = Phase {
        site,
        shift_id: "",
        root: worktree_root(site),
    };
    // No shift has this folder yet, so the one the worktree will get is as free.
    let folder = phase.root.join(".next");
    scope
        .iter()
        .filter_map(|r| {
            let top = site.workspace().join(&r.path);
            if branch.is_empty() {
                return first_commit(&top)
                    .err()
                    .map(|why| format!("{}: {why}", r.name));
            }
            if current_branch(&top) == branch {
                return Some(format!(
                    "{}: {} is on {branch} itself; put it on another branch, or pass another name",
                    r.name,
                    top.display()
                ));
            }
            phase
                .fresh(r, &folder, branch, bases::of)
                .err()
                .map(|(why, _)| why)
        })
        .collect()
}

/// The commit the checkout `top` stands on.
fn first_commit(top: &Path) -> Result<String, String> {
    git(top, &["rev-parse", "--verify", "--quiet", "HEAD"])
        .filter(|h| !h.is_empty())
        .ok_or_else(|| format!("{} has no commit yet", top.display()))
}

/// What keeps a shift in a project with one repository from getting its worktree on `branch`: the
/// branch is open in another one, or there is no commit to start from.
pub fn unready_alone(site: &Site, branch: &str) -> Vec<String> {
    let Ok(top) = nightshift_infra::work_target::owner_work_target(site) else {
        // The preflight names a work target that cannot be found.
        return Vec::new();
    };
    if branch.is_empty() || current_branch(&top) == branch {
        return Vec::new();
    }
    if clashes(&top, branch) {
        return vec![Problem::Clash.of_name(branch)];
    }
    if let (Some(at), _) = held(&top, branch, Path::new("")) {
        return vec![format!(
            "{branch} is checked out in {}; put that checkout on another branch, or pass another name",
            at.display()
        )];
    }
    if has_branch(&top, branch) {
        return Vec::new();
    }
    first_commit(&top).err().into_iter().collect()
}

/// The branch the one repository of the project stands on, and every branch a shift of the plan
/// `text` can work on: one that each repository it works in has free or has not yet, and no folder
/// has checked out. What [`unready`] and [`unready_alone`] refuse is not among them.
pub fn branches(site: &Site, text: &str) -> (Option<String>, Vec<String>) {
    let tops: Vec<PathBuf> = match nightshift_infra::work_target::work_mode(site) {
        Some(WorkMode::Workspace) => in_scope(site, text)
            .unwrap_or_default()
            .iter()
            .map(|r| site.workspace().join(&r.path))
            .collect(),
        _ => nightshift_infra::work_target::owner_work_target(site)
            .ok()
            .into_iter()
            .collect(),
    };
    let is_alone = nightshift_infra::work_target::work_mode(site) != Some(WorkMode::Workspace);
    let own = tops
        .first()
        .filter(|_| is_alone)
        .map(|top| current_branch(top))
        .filter(|b| !b.is_empty());
    let there: Vec<(BTreeSet<String>, BTreeSet<String>)> = tops
        .iter()
        .map(|top| (names_of(top), checked_out(top)))
        .collect();
    let all: BTreeSet<&String> = there.iter().flat_map(|(names, _)| names).collect();
    let is_free = |branch: &str| {
        own.as_deref() == Some(branch)
            || there.iter().all(|(names, out)| {
                !out.contains(branch) && (names.contains(branch) || !is_part_of(branch, names))
            })
    };
    let free = all.into_iter().filter(|b| is_free(b)).cloned().collect();
    (own, free)
}

/// The branches of the repository at `top`.
fn names_of(top: &Path) -> BTreeSet<String> {
    git(
        top,
        &["for-each-ref", "--format=%(refname:lstrip=2)", "refs/heads"],
    )
    .unwrap_or_default()
    .lines()
    .map(str::to_owned)
    .collect()
}

/// The branches some folder of the repository at `top` has checked out.
fn checked_out(top: &Path) -> BTreeSet<String> {
    git(top, &["worktree", "list", "--porcelain"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("branch refs/heads/").map(str::to_owned))
        .collect()
}

/// Whether Git could not keep `branch` beside `names`: one is a folder of the other.
fn is_part_of(branch: &str, names: &BTreeSet<String>) -> bool {
    let holds = |of: &str, part: &str| {
        of.strip_prefix(part)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    names.iter().any(|n| holds(n, branch) || holds(branch, n))
}

/// The repositories the open items of the plan `text` work in together.
fn in_scope(site: &Site, text: &str) -> Result<Vec<Repository>, Vec<String>> {
    let chosen = repositories::selected(site)?;
    let items = nightshift_domain::plan_records::plan("", text, None).items;
    let is_worked = |r: &Repository| {
        items
            .iter()
            .filter(|i| i.state == ItemState::Open)
            .any(|i| {
                nightshift_domain::repositories::scope(&i.body, &chosen)
                    .is_ok_and(|of| of.contains(&r))
            })
    };
    Ok(chosen.iter().filter(|r| is_worked(r)).cloned().collect())
}
