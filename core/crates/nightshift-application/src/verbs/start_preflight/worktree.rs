//! The worktree phase: after the snapshot and before arming, a shift with `shift.isolation`
//! `worktree` gets its own worktree and branch, prepared and recorded as its work target. A
//! failure arms nothing.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_infra::branches::Branches;
use nightshift_infra::site::Site;
use nightshift_infra::verdicts::Verdicts;
use nightshift_infra::work_mode::WorkMode;
use nightshift_infra::{
    checkouts, clock, prefs, records, resources, shift_branch, shift_log, work_target,
    worktree_release,
};

use super::Opts;

/// `git -C <dir> <args>`: its output when it succeeds.
pub(super) fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .trim_end_matches(['\n', '\r'])
            .to_owned()
    })
}

/// Whether the repository at `checkout` has the branch, however its name is spelled.
pub(super) fn has_branch(checkout: &Path, branch: &str) -> bool {
    Branches::of(checkout).find(branch).is_some()
}

pub(super) fn current_branch(dir: &Path) -> String {
    git(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"]).unwrap_or_default()
}

pub(super) fn exists_or_link(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// A real folder whose checkout is that branch: one a failed prepare left behind.
pub(super) fn on_branch(path: &Path, branch: &str) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
        && git(path, &["rev-parse", "--is-inside-work-tree"]).is_some()
        && current_branch(path) == branch
}

/// That path, or the first `path-N` nothing occupies.
fn free_path(base: &Path) -> Option<PathBuf> {
    let mut candidate = base.to_path_buf();
    let mut n = 2;
    while exists_or_link(&candidate) {
        candidate = PathBuf::from(format!("{}-{n}", base.display()));
        n += 1;
        if n > 1000 {
            return None;
        }
    }
    Some(candidate)
}

/// The branch `base`, or the first like it that every repository of `tops` can take: `base-2` and
/// on, and where a branch called like the folder in front of `base` stands in the way, the same
/// with a dash for the slash.
pub(super) fn free_branch(tops: &[PathBuf], base: &str) -> Option<String> {
    let all: Vec<Branches> = tops.iter().map(|top| Branches::of(top)).collect();
    let flat = base.replace('/', "-");
    let numbered = |name: String| {
        (1..1000).map(move |n| match n {
            1 => name.clone(),
            _ => format!("{name}-{n}"),
        })
    };
    numbered(base.to_owned())
        .chain(numbered(flat))
        .find(|b| all.iter().all(|a| a.find(b).is_none() && !a.clash(b)))
}

/// The branch name a shift's title gives: lowercase, runs of anything else as one dash, forty
/// characters at most.
fn name_slug(title: &str) -> String {
    let lower = title.to_ascii_lowercase();
    let mut out = String::new();
    let mut dash = false;
    for b in lower.bytes() {
        if b.is_ascii_lowercase() || b.is_ascii_digit() {
            out.push(char::from(b));
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    let out = out.strip_prefix('-').unwrap_or(&out);
    let out = out.strip_suffix('-').unwrap_or(out);
    out.chars().take(40).collect()
}

/// The branch a shift gets when its start names none: `shift/<date>-<name>`, after the punch
/// list's title, or the shift's id when that has none.
pub(super) fn default_branch(site: &Site, shift_id: &str) -> String {
    let list = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    named_after(&list, shift_id)
}

/// The same for a shift that has no id yet, from its plan `list`.
pub(super) fn default_name(list: &str) -> String {
    named_after(list, "shift")
}

fn named_after(list: &str, shift_id: &str) -> String {
    let mut name = name_slug(&nightshift_domain::punch::shift_name(list));
    if name.is_empty() {
        name = shift_id.chars().take(8).collect();
    }
    format!("shift/{}-{name}", clock::today())
}

/// Run the owner's preparation in the worktree `wt` of `repository`; with `again` only when what it
/// made was torn down since. A failure leaves the worktree for the next try.
pub(super) fn prepare(
    site: &Site,
    v: &mut Verdicts,
    repository: &str,
    wt: &Path,
    again: bool,
) -> Result<(), u8> {
    let done = if again {
        resources::restore(site, repository, wt)
    } else {
        resources::prepare(site, repository, wt)
    };
    done.map_err(|failed| {
        Phase::refuse(
            v,
            &format!("prepare exited {} in {}: {}", failed.code, wt.display(), failed.said),
            &format!(
                "read the output above, fix the failure in {}, then run the worktree phase again; nothing was armed",
                wt.display()
            ),
        )
    })
}

/// Where and on which branch the worktree goes, and whether it is made, reused or found.
struct Plan {
    wt: PathBuf,
    branch: String,
    base: String,
    new_branch: bool,
    reuse: bool,
}

struct Phase<'a> {
    site: &'a Site,
    dry_run: bool,
    checkout: PathBuf,
    shift_id: String,
}

impl Phase<'_> {
    /// The worktree on record whose folder is gone, made again on its own branch, where the work
    /// done so far is. `None` when no record names one, or an agent's branch is gone with it.
    fn again(&self, v: &mut Verdicts) -> Option<Plan> {
        let own = checkouts::recorded(self.site).ok()?;
        let w = own
            .into_iter()
            .map(|c| c.worktree)
            .find(|w| !exists_or_link(&w.path) && has_branch(&self.checkout, &w.branch))?;
        v.ok(&format!(
            "worktree the folder {} was gone; it is made again on {}, where the work so far is",
            w.path.display(),
            w.branch
        ));
        Some(Plan {
            wt: w.path,
            branch: w.branch,
            base: w.base,
            new_branch: false,
            reuse: false,
        })
    }

    /// How the worktree is made: an agent's for its item, the branch the shift chose, or the one
    /// named after the shift. `None` when the shift works its chosen branch in the checkout.
    fn plan(&self, v: &mut Verdicts, wt: &Path) -> Result<Option<Plan>, u8> {
        let site = self.site;
        let run = super::super::named_shift().unwrap_or_default();
        let agent_item = (!run.is_empty())
            .then(|| site.layout().agent_field(&run, "item"))
            .flatten();
        if let Some(item) = agent_item {
            return self.agent(v, &run, &item, wt).map(Some);
        }
        let chosen = site
            .path("shift-branch")
            .filter(|p| p.is_file())
            .and_then(|p| records::first_line(&p))
            .filter(|b| !b.is_empty());
        match chosen {
            Some(branch) => self.chosen(v, &branch, wt),
            None => self.named(v, wt).map(Some),
        }
    }

    fn taken(&self, v: &Verdicts, detail: &str) {
        v.warn(&format!("worktree {detail}"));
        if !self.dry_run {
            if let Err(e) = shift_log::append(self.site, &format!("worktree: {detail}")) {
                eprintln!("start-preflight: the shift log was not written: {e}");
            }
        }
    }

    fn refuse(v: &mut Verdicts, verdict: &str, repair: &str) -> u8 {
        v.refuse(&format!("worktree {verdict}"));
        v.repair(repair);
        1
    }

    /// An agent works one item of its parent on a branch of its own, made from the commit the
    /// parent's worktree stands on now.
    fn agent(&self, v: &mut Verdicts, run: &str, item: &str, wt: &Path) -> Result<Plan, u8> {
        let layout = self.site.layout();
        let parent = layout.agent_field(run, "parent").unwrap_or_default();
        let parent_wt = work_target::work_target(&self.site.for_shift(&parent)).ok();
        let parent_branch = parent_wt.as_deref().map_or_default(current_branch);
        let base = parent_wt
            .as_deref()
            .and_then(|p| git(p, &["rev-parse", "HEAD"]))
            .unwrap_or_default();
        if parent_wt.is_none() || parent_branch.is_empty() || base.is_empty() {
            return Err(Self::refuse(
                v,
                &format!("the shift {parent} has no worktree on a branch to start an agent from"),
                "start the agent from a shift that works in its own worktree",
            ));
        }
        if let Some(plan) = self.recorded(v, run, &base) {
            return Ok(plan);
        }
        // A Builder keeps the short worktree name; every other role names itself in it, so the
        // Reviewer, each candidate's Builder and each Judge of one item have a worktree and a
        // branch apart.
        let builder = nightshift_domain::shift_records::BUILDER;
        let role = layout
            .agent_field(run, "role")
            .filter(|r| nightshift_domain::layout::agent_role_ok(r))
            .unwrap_or_else(|| builder.to_owned());
        let (branch, wt) = if role == builder {
            (
                format!("{parent_branch}-{builder}-{item}"),
                PathBuf::from(format!("{}-{item}", wt.display())),
            )
        } else {
            (
                format!("{parent_branch}-{role}-{item}"),
                PathBuf::from(format!("{}-{role}-{item}", wt.display())),
            )
        };
        let clash = |v: &mut Verdicts| {
            Self::refuse(
                v,
                &format!("{branch} or {} already exists", wt.display()),
                &format!("an agent on item {item} already has a checkout at that path that is not its branch; leave that checkout as it is"),
            )
        };
        if on_branch(&wt, &branch) {
            v.ok(&format!(
                "worktree already done - {} is already on {branch}",
                wt.display()
            ));
            return Ok(Plan {
                wt,
                branch,
                base,
                new_branch: false,
                reuse: true,
            });
        }
        if has_branch(&self.checkout, &branch) {
            if exists_or_link(&wt) {
                return Err(clash(v));
            }
            v.ok(&format!(
                "worktree already done - branch {branch} already exists"
            ));
            // A Builder that goes on after its worktree was removed keeps the commit it began at.
            let began = self
                .site
                .for_shift(run)
                .path("shift-worktree")
                .filter(|file| records::field(file, "branch").as_ref() == Some(&branch))
                .and_then(|file| records::field(&file, "base"));
            return Ok(Plan {
                wt,
                branch,
                base: began.unwrap_or(base),
                new_branch: false,
                reuse: false,
            });
        }
        if exists_or_link(&wt) {
            return Err(clash(v));
        }
        Ok(Plan {
            wt,
            branch,
            base,
            new_branch: true,
            reuse: false,
        })
    }

    /// The worktree an agent already works in, as its record names it, still on the branch the
    /// record names: an agent that resumes keeps its worktree and branch, whatever the layout it
    /// was started in named them. `None` when the record names no such worktree.
    fn recorded(&self, v: &mut Verdicts, run: &str, base: &str) -> Option<Plan> {
        let file = self
            .site
            .for_shift(run)
            .path("shift-worktree")
            .filter(|p| p.is_file())?;
        let wt = PathBuf::from(records::field(&file, "path").filter(|p| !p.is_empty())?);
        let branch = records::field(&file, "branch").filter(|b| !b.is_empty())?;
        if !on_branch(&wt, &branch) {
            return None;
        }
        v.ok(&format!(
            "worktree already done - {} is already on {branch}",
            wt.display()
        ));
        Some(Plan {
            wt,
            branch,
            base: records::field(&file, "base").unwrap_or_else(|| base.to_owned()),
            new_branch: false,
            reuse: true,
        })
    }

    /// A shift that names its branch works on it: in the checkout when the checkout is on it, else
    /// in a new worktree of it, made from the remote's default branch or HEAD when it is new.
    fn chosen(&self, v: &mut Verdicts, branch: &str, wt: &Path) -> Result<Option<Plan>, u8> {
        if current_branch(&self.checkout) == branch {
            v.ok(&format!(
                "worktree none - the shift works on {branch} in the checkout itself"
            ));
            return Ok(None);
        }
        let all = Branches::of(&self.checkout);
        let there = all.find(branch);
        let branch = there.unwrap_or(branch);
        let exists = there.is_some();
        let base = if exists {
            git(
                &self.checkout,
                &["rev-parse", &format!("refs/heads/{branch}")],
            )
        } else {
            git(
                &self.checkout,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    "refs/remotes/origin/HEAD^{commit}",
                ],
            )
            .or_else(|| git(&self.checkout, &["rev-parse", "HEAD"]))
        }
        .unwrap_or_default();
        let mut plan = Plan {
            wt: wt.to_path_buf(),
            branch: branch.to_owned(),
            base,
            new_branch: !exists,
            reuse: false,
        };
        if exists_or_link(wt) {
            if on_branch(wt, branch) {
                plan.reuse = true;
                plan.new_branch = false;
            } else {
                let Some(free) = free_path(wt) else {
                    return Err(Self::refuse(
                        v,
                        &format!("{} already exists", wt.display()),
                        "free a name beside that folder without removing it, then run Start again",
                    ));
                };
                self.taken(
                    v,
                    &format!(
                        "{} already exists - using {} on {branch} and leaving the old work in place",
                        wt.display(),
                        free.display()
                    ),
                );
                plan.wt = free;
            }
        }
        Ok(Some(plan))
    }

    /// The shift's own branch, `shift/<date>-<name>`, on the next free name when another shift
    /// already uses it.
    fn named(&self, v: &mut Verdicts, wt: &Path) -> Result<Plan, u8> {
        let branch = default_branch(self.site, &self.shift_id);
        let base = git(&self.checkout, &["rev-parse", "HEAD"]).unwrap_or_default();
        if on_branch(wt, &branch) {
            let merged =
                git(&self.checkout, &["merge-base", "HEAD", &branch]).filter(|m| !m.is_empty());
            return Ok(Plan {
                wt: wt.to_path_buf(),
                base: merged.unwrap_or(base),
                branch,
                new_branch: false,
                reuse: true,
            });
        }
        let clashes = Branches::of(&self.checkout).clash(&branch);
        let branch_taken = clashes || has_branch(&self.checkout, &branch);
        let path_taken = exists_or_link(wt);
        if !branch_taken && !path_taken {
            return Ok(Plan {
                wt: wt.to_path_buf(),
                branch,
                base,
                new_branch: true,
                reuse: false,
            });
        }
        let clash = |v: &mut Verdicts| {
            Self::refuse(
                v,
                &format!("{branch} or {} already exists", wt.display()),
                "that branch may hold another shift's work: name this shift differently on the punch list's title line, then run Start again",
            )
        };
        let new_branch = if branch_taken {
            free_branch(std::slice::from_ref(&self.checkout), &branch).ok_or_else(|| clash(v))?
        } else {
            branch.clone()
        };
        let new_wt = if path_taken {
            free_path(wt).ok_or_else(|| clash(v))?
        } else {
            wt.to_path_buf()
        };
        let what = match (branch_taken, path_taken) {
            (true, true) => format!("{branch} or {}", wt.display()),
            (true, false) => branch.clone(),
            _ => wt.display().to_string(),
        };
        self.taken(
            v,
            &if clashes {
                format!(
                    "{branch} cannot stand beside a branch that has a part of its name - using {} on {new_branch}",
                    new_wt.display()
                )
            } else {
                format!(
                    "{what} already exists - using {} on {new_branch} and leaving the old work in place",
                    new_wt.display()
                )
            },
        );
        Ok(Plan {
            wt: new_wt,
            branch: new_branch,
            base,
            new_branch: true,
            reuse: false,
        })
    }

    /// Take back a worktree this phase just made, and its branch when it made that too.
    fn undo(&self, plan: &Plan) {
        if plan.reuse {
            return;
        }
        let wt = plan.wt.display().to_string();
        git(&self.checkout, &["worktree", "remove", "--force", &wt]);
        if plan.new_branch {
            git(&self.checkout, &["branch", "-D", &plan.branch]);
        }
    }

    /// Copy the owner's `shift.copyIn` files into the new worktree. Returns the ones copied.
    fn copy_in(&self, v: &mut Verdicts, plan: &Plan) -> Result<Vec<String>, u8> {
        let list = prefs::pref(self.site, "shift", "copyIn");
        let entries: Vec<String> = serde_json::from_str::<serde_json::Value>(&list)
            .ok()
            .and_then(|j| j.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|e| e.as_str().map(str::to_owned))
            .collect();
        let mut done = Vec::new();
        for entry in entries.iter().filter(|e| !e.is_empty()) {
            let framed = format!("/{entry}/");
            if framed.contains("/../") || framed.starts_with("//") {
                v.warn(&format!(
                    "worktree copyIn entry {entry} leaves the work target - not copied"
                ));
                continue;
            }
            let from = self.checkout.join(entry);
            if !nightshift_infra::state_dir::is_plain_file(&from) {
                v.warn(&format!(
                    "worktree copyIn entry {entry} is not a regular file in {} - not copied",
                    self.checkout.display()
                ));
                continue;
            }
            let to = plan.wt.join(entry);
            let copied = to.parent().is_some_and(|p| fs::create_dir_all(p).is_ok())
                && fs::copy(&from, &to).is_ok();
            if !copied {
                self.undo(plan);
                return Err(Self::refuse(
                    v,
                    &format!("could not copy {entry} into {}", plan.wt.display()),
                    "check the copyIn entry and the folder's permissions, then run Start again",
                ));
            }
            done.push(entry.clone());
        }
        Ok(done)
    }

    fn record(&self, plan: &Plan, copied: &[String]) -> std::io::Result<()> {
        let record = self
            .site
            .path("shift-worktree")
            .ok_or_else(|| std::io::Error::other("no worktree record in this layout"))?;
        if let Some(dir) = record.parent() {
            fs::create_dir_all(dir)?;
        }
        nightshift_infra::write::replace(
            &record,
            &format!(
                "path={}\nbranch={}\nbase={}\ncheckout={}\nshift={}\n",
                plan.wt.display(),
                plan.branch,
                plan.base,
                self.checkout.display(),
                self.shift_id
            ),
        )?;
        worktree_release::note_copied(&record, copied)
    }

    fn make(&self, v: &mut Verdicts, plan: &Plan, root: &Path) -> Result<(), u8> {
        if !plan.reuse {
            let wt = plan.wt.display().to_string();
            let mut args = vec!["worktree", "add", "-q"];
            if Branches::of(&self.checkout).held(&plan.branch, &plan.wt).1 {
                // Git still lists the folder that is gone.
                args.push("--force");
            }
            if plan.new_branch {
                args.extend(["-b", &plan.branch, &wt, &plan.base]);
            } else {
                args.extend([wt.as_str(), plan.branch.as_str()]);
            }
            let out = fs::create_dir_all(plan.wt.parent().unwrap_or(root))
                .map_err(|e| e.to_string())
                .and_then(|()| {
                    Command::new("git")
                        .arg("-C")
                        .arg(&self.checkout)
                        .args(&args)
                        .stdin(Stdio::null())
                        .output()
                        .map_err(|e| e.to_string())
                });
            let failed = match out {
                Ok(o) if o.status.success() => None,
                Ok(o) => {
                    let text = format!(
                        "{}{}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    );
                    Some(
                        text.trim_end_matches('\n')
                            .rsplit('\n')
                            .next()
                            .unwrap_or("")
                            .to_owned(),
                    )
                }
                Err(e) => Some(e),
            };
            if let Some(last) = failed {
                return Err(Self::refuse(
                    v,
                    &format!(
                        "git could not add {wt} on {} from {}: {last}",
                        plan.branch,
                        self.checkout.display()
                    ),
                    &format!(
                        "check that {} has a commit and that git worktree add works there, then run Start again",
                        self.checkout.display()
                    ),
                ));
            }
        }
        let copied = self.copy_in(v, plan)?;
        prepare(self.site, v, "", &plan.wt, false)?;
        if self.record(plan, &copied).is_err() {
            self.undo(plan);
            return Err(Self::refuse(
                v,
                &format!("could not record {}", plan.wt.display()),
                "check that .nightshift/ is writable, then run Start again",
            ));
        }
        Ok(())
    }
}

/// The worktree the shift already has, kept; `None` when it has none yet.
fn kept(site: &Site, o: &Opts, v: &mut Verdicts, shift_id: &str) -> Option<u8> {
    let path = work_target::shift_worktree_current(site)?;
    let record = site.path("shift-worktree").unwrap_or_default();
    if !o.dry_run
        && records::field(&record, "shift").as_deref() == Some(work_target::SHIFT_CONTINUED)
        && records::set(&record, "shift", shift_id).is_err()
    {
        v.refuse(&format!(
            "worktree the continued shift's worktree record could not take shift {shift_id}"
        ));
        v.repair(&format!(
            "check that {} is writable, then run Start again",
            site.name("shift-worktree")
        ));
        return Some(1);
    }
    if !o.dry_run {
        if let Err(code) = prepare(site, v, "", &path, true) {
            return Some(code);
        }
    }
    let run = super::super::named_shift().unwrap_or_default();
    if !run.is_empty() && site.layout().agent_field(&run, "item").is_some() {
        v.ok(&format!(
            "worktree already done - {} was already this agent's worktree",
            path.display()
        ));
    }
    v.ok(&format!(
        "worktree {} branch {} - this shift's worktree, kept",
        path.display(),
        records::field(&record, "branch").unwrap_or_default()
    ));
    Some(0)
}

pub(super) fn absolute_git_dir(checkout: &Path, flag: &str) -> Option<PathBuf> {
    let dir = git(checkout, &["rev-parse", flag])?;
    nightshift_infra::paths::resolved(checkout.join(dir)).ok()
}

/// The owner's checkout a new worktree is made from; `Err` carries the exit status when the
/// phase ends here: artifact mode, no isolation, a bad setting, no work target, or a session
/// already in its own worktree.
fn checkout(site: &Site, v: &mut Verdicts) -> Result<PathBuf, u8> {
    if work_target::work_mode(site) == Some(WorkMode::Artifact) {
        v.ok("worktree not-applicable - artifact mode works in its folder");
        return Err(0);
    }
    match prefs::pref(site, "shift", "isolation").as_str() {
        "" | "none" => {
            v.ok("worktree none - the shift works in the work target itself");
            return Err(0);
        }
        "worktree" => {}
        other => {
            v.refuse(&format!(
                "worktree shift.isolation is '{other}', not none or worktree"
            ));
            v.repair(&format!(
                "set shift.isolation in {} to none or worktree, then run Start again",
                site.name("rules")
            ));
            return Err(1);
        }
    }
    let Ok(checkout) = work_target::owner_work_target(site) else {
        v.refuse("worktree the work target cannot be resolved");
        v.repair("run Doctor, repair the work target, then run Start again");
        return Err(1);
    };
    let own = absolute_git_dir(&checkout, "--git-dir");
    if own.is_some() && own != absolute_git_dir(&checkout, "--git-common-dir") {
        v.ok(&format!(
            "worktree host {} - this session already works in its own worktree",
            checkout.display()
        ));
        return Err(0);
    }
    Ok(checkout)
}

/// Run the phase. Returns the exit status.
pub fn run(site: &Site, o: &Opts, v: &mut Verdicts) -> u8 {
    let code = prepared(site, o, v);
    if code == 0 && !o.dry_run {
        unnamed(site, v);
    }
    code
}

/// Leaves the name of the shift's own branch to its Coordinator, whichever way the shift was
/// started, and tells it so while the branch can still take one.
fn unnamed(site: &Site, v: &mut Verdicts) {
    let has_branch = checkouts::recorded(site).is_ok_and(|own| !own.is_empty());
    if !has_branch || site.parent_shift().is_some() {
        return;
    }
    if let Err(e) = shift_branch::by_coordinator(site, "") {
        v.warn(&format!(
            "worktree how its branch is named could not be kept: {e}"
        ));
    }
    if let Some(ask) = shift_branch::ask(site, "ns") {
        v.ok(&format!("branch-name {ask}"));
    }
}

/// Say what a dry run would do.
fn foretell(v: &mut Verdicts, plan: &Plan) {
    let verb = if plan.reuse { "reuse" } else { "add" };
    v.ok(&format!(
        "worktree dry-run - would {verb} {} on {}",
        plan.wt.display(),
        plan.branch
    ));
}

/// Everything of the phase but the branch's name.
fn prepared(site: &Site, o: &Opts, v: &mut Verdicts) -> u8 {
    let checkout = match checkout(site, v) {
        Ok(c) => c,
        Err(code) => return code,
    };
    let Some(shift_id) = work_target::policy_shift_id(site).filter(|s| !s.is_empty()) else {
        v.refuse("worktree no shift policy to name the worktree after");
        v.repair("run the snapshot phase first, then the worktree phase");
        return 1;
    };
    let _start = match super::held(site, o, v) {
        Ok(held) => held,
        Err(code) => return code,
    };
    if let Err(code) = super::worktrees::ours(site, v) {
        return code;
    }
    if !o.dry_run {
        if let Err(why) = shift_branch::keep_up(site) {
            v.refuse(&format!("worktree {why}"));
            v.repair("check that .nightshift/ is writable, then run this again");
            return 1;
        }
    }
    if work_target::work_mode(site) == Some(WorkMode::Workspace) {
        return super::worktrees::run(site, o, v, &shift_id);
    }
    if let Some(code) = kept(site, o, v, &shift_id) {
        return code;
    }
    if let Err(code) = super::worktrees::lost(site, v) {
        return code;
    }
    let root = worktree_root(site);
    let wt = root.join(&shift_id);
    let phase = Phase {
        site,
        dry_run: o.dry_run,
        checkout,
        shift_id,
    };
    let plan = match phase.again(v) {
        Some(p) => p,
        None => match phase.plan(v, &wt) {
            Ok(Some(p)) => p,
            Ok(None) => return 0,
            Err(code) => return code,
        },
    };
    if o.dry_run {
        foretell(v, &plan);
        return 0;
    }
    if let Err(code) = phase.make(v, &plan, &root) {
        return code;
    }
    let short: String = plan.base.chars().take(7).collect();
    v.ok(&format!(
        "worktree {} branch {} from {short} - work there; the owner's checkout stays untouched",
        plan.wt.display(),
        plan.branch
    ));
    0
}

/// The folder shift worktrees go in: the owner's `shift.worktreeRoot`, from the workspace when
/// it is relative, or the records' own worktrees folder.
pub(super) fn worktree_root(site: &Site) -> PathBuf {
    let mut root = prefs::pref(site, "shift", "worktreeRoot");
    if root.is_empty() {
        ".nightshift/worktrees".clone_into(&mut root);
    }
    if nightshift_domain::path_text::is_absolute(&root) {
        PathBuf::from(root)
    } else {
        site.workspace().join(root)
    }
}
