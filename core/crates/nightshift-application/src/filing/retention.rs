//! History retention on disk: what each category holds and its size, what the owner's policies
//! expire, what stays protected and why, and the one operation that removes approved candidates,
//! exports them to a verified archive, or restores one. Nothing is eligible until the owner sets a
//! limit, nothing is removed while any run is armed, and nothing here runs Git to change anything:
//! a removal is local, and Git history and other clones keep what they hold.

mod apply;
mod archive;
mod expiry;
mod protect;
mod records;
mod settings;
mod units;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{shifts, STATE_FOLDER};
use nightshift_domain::list_files::{CONTRACT_FILE, ONE_FILE_LIST};
use nightshift_domain::punch::count_boxes;
use nightshift_domain::retention::{self as rules, Category, Item, LogLine, Logged, LOG_FILE};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::said::{said, Said};
use expiry::{raw_expiry, Expiry, WRITTEN};
use protect::judge;
use records::records;
use units::{filed_paths, find, grouped_shifts, index_names, inside, rel_of};

pub use apply::{apply, apply_in, Applied};
pub use archive::{export, restore, Exported, Restored};
pub use expiry::{raw_bytes, Basis, RAW_LOGS};
pub use settings::{settings, Settings};
pub use units::{AgeFrom, Unit};

/// A path retention left as it was, and why.
pub type Left = (String, Said);

const DAY_SECONDS: i64 = 86_400;

/// The file inside an export that names each item it holds: its path, category and fingerprint.
const ITEMS_FILE: &str = "ITEMS.tsv";

/// What an armed shift is called in a layout that holds one shift, which has no name.
const WHOLE_WORKSPACE: &str = "workspace";

/// The run that is armed, `workspace` for a single-shift layout, `None` when nothing is.
#[must_use]
pub fn armed_shift(site: &Site) -> Option<String> {
    let rel = site.table().path_at(
        nightshift_domain::layout::layout_version(site.state()),
        "armed",
    )?;
    let ns = site.state().root();
    if let Some(rest) = nightshift_domain::layout::shift_tail(rel) {
        return shifts(site.state()).into_iter().find(|r| {
            nightshift_domain::layout::shift_dir(site.state(), r)
                .is_some_and(|d| ns.join(d).join(rest).holds_file())
        });
    }
    ns.join(rel)
        .holds_file()
        .then(|| WHOLE_WORKSPACE.to_owned())
}

/// Whether the plain file `list` holds an open box; one that cannot be read is taken to hold one,
/// so nothing is removed on a guess.
fn holds_open_box(list: &Path) -> bool {
    match crate::shift::punch_file::shown_if_there(list) {
        Ok(text) => text.is_some_and(|t| count_boxes(&t, ' ') > 0),
        Err(e) => {
            eprintln!("retain-history: {} cannot be read: {e}", list.display());
            true
        }
    }
}

/// Whether a filed folder still holds work: an armed marker, or, when no shift claimed it, an
/// open box in its punch list or shipped list.
#[must_use]
pub fn has_open_work(dir: &Path) -> bool {
    if !dir.holds_folder() {
        return false;
    }
    if dir.join(".shift-armed").is_named() {
        return true;
    }
    if is_plain_file(&dir.join(".shift-id")) {
        return false;
    }
    [CONTRACT_FILE, ONE_FILE_LIST, "shipped.md"]
        .iter()
        .any(|name| holds_open_box(&dir.join(name)))
}

/// Whether a filed shift folder still holds work: at its top as an older layout filed it, or in
/// a run filed inside it, an armed marker or, when no shift claimed it, an open box in a punch list.
fn shift_open_work(site: &Site, dir: &Path) -> bool {
    if has_open_work(dir) || !filed_paths(site, dir, "armed").is_empty() {
        return true;
    }
    !is_plain_file(&dir.join(".shift-id"))
        && filed_paths(site, dir, "punch-list")
            .iter()
            .any(|list| holds_open_box(list))
}

/// Whether a name under the archive root is one a shift is filed as: a date, a date with a shift
/// number, a name a layout gives it, or any folder a shift claimed or that still holds a group of
/// them.
fn filed_name(dir: &Path, name: &str) -> bool {
    let date = |s: &str| {
        let b = s.as_bytes();
        b.len() == 10
            && b.iter().enumerate().all(|(i, c)| {
                if i == 4 || i == 7 {
                    *c == b'-'
                } else {
                    c.is_ascii_digit()
                }
            })
    };
    if date(name) {
        return true;
    }
    if let Some((_, rest)) = name.split_at_checked(10).filter(|(day, _)| date(day)) {
        let numbered = rest.strip_prefix("-shift-").is_some_and(|n| {
            n.starts_with(|c: char| ('1'..='9').contains(&c))
                && n.bytes().all(|b| b.is_ascii_digit())
        });
        if numbered {
            return true;
        }
    }
    let claimed = |shift: &Path| is_plain_file(&shift.join(".shift-id"));
    claimed(dir)
        || grouped_shifts(dir).iter().any(|shift| {
            claimed(shift)
                || [CONTRACT_FILE, ONE_FILE_LIST]
                    .iter()
                    .any(|list| is_plain_file(&shift.join(list)))
        })
}

/// Why retention keeps an item a policy would expire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Active,
    Referenced,
    Disputed,
    RecoveryCritical,
    Signed,
    Pinned,
    /// Its delivery summary leaves out items it completed.
    NotCovered,
}

impl Why {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Referenced => "referenced",
            Self::Disputed => "disputed",
            Self::RecoveryCritical => "recoveryCritical",
            Self::Signed => "signed",
            Self::Pinned => "pinned",
            Self::NotCovered => "notCovered",
        }
    }
}

/// How one item stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// No policy expires it.
    Kept,
    /// An exclusion keeps it out of every policy.
    Excluded(String),
    /// A policy expires it.
    Candidate {
        rules: Vec<String>,
        reasons: Vec<Said>,
    },
    /// A policy expires it, and retention keeps it.
    Protected {
        why: Why,
        detail: Said,
        rules: Vec<String>,
    },
    /// It is inside a filed shift that is a candidate, and goes with it.
    GoesWith(String),
}

/// One item as retention judged it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    pub unit: Unit,
    pub standing: Standing,
    /// The records that link to it, from outside it.
    pub dependencies: Vec<String>,
}

/// A repository that holds part of the state folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    /// Which repository it is, as a person reads it.
    pub name: Said,
    pub remote: bool,
    /// The files it tracks, under the state folder.
    pub files: BTreeSet<String>,
    /// The ones among them its last commit holds as they are now: Git can give these back.
    pub committed: BTreeSet<String>,
}

/// What Git tracks of the state folder: the receipts repository inside it, and the project's own.
fn repositories(site: &Site, problems: &mut Vec<Said>) -> Vec<Repo> {
    let ns = site.state().root();
    let mut out = Vec::new();
    let mut ask = |name: Said, root: &Path, pathspec: &str, prefix: &str| {
        let listed =
            crate::checkout::git::read(root, &["ls-files", "-z", "--", pathspec], usize::MAX);
        let text = match listed {
            Ok((t, _)) => t,
            Err(e) => {
                problems.push(said!(
                    "gitUnread",
                    "what {repository} tracks could not be read ({why}); each candidate reads as untracked there",
                    repository = name,
                    why = e
                ));
                return;
            }
        };
        let named = |text: &str| -> BTreeSet<String> {
            text.split('\0')
                .filter_map(|f| f.strip_prefix(prefix))
                .filter(|f| !f.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let files = named(&text);
        // With no commit yet, or none that can be compared with, Git holds nothing to give back.
        let changed = ["diff", "--name-only", "-z", "HEAD", "--", pathspec];
        let committed = crate::checkout::git::read(root, &changed, usize::MAX)
            .map_or_default(|(t, _)| files.difference(&named(&t)).cloned().collect());
        out.push(Repo {
            name,
            remote: crate::checkout::git::has_remote(root),
            files,
            committed,
        });
    };
    if site.path("receipts-repo").is_some_and(|p| p.is_named()) {
        ask(
            said!("repositoryReceipts", "the receipts repository"),
            ns,
            ".",
            "",
        );
    }
    if let Some(top) = crate::checkout::git::toplevel(site.workspace()) {
        let canon_ns = crate::system::fs::resolved_or_same(ns);
        let canon_top = crate::system::fs::resolved(&top).unwrap_or(top);
        if let Ok(rel) = canon_ns.strip_prefix(&canon_top) {
            let spec = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if !spec.is_empty() {
                let prefix = format!("{spec}/");
                let name = said!("repositoryProject", "the project repository");
                ask(name, &canon_top, &spec, &prefix);
            }
        }
    }
    out
}

/// A dangling link in a kept record: its target is gone, by retention or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub from: String,
    pub to: String,
    /// When retention expired it; `None` when it never did, so the evidence is missing.
    pub expired_on: Option<String>,
}

/// An export that holds an item as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub archive: String,
}

/// Everything a preview shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub settings: Settings,
    pub armed: Option<String>,
    pub archive: Option<String>,
    pub judged: Vec<Judged>,
    pub skipped: Vec<Left>,
    pub missing: Vec<Missing>,
    pub repos: Vec<Repo>,
    /// The export holding each item, by path and fingerprint.
    pub exports: BTreeMap<(String, String), Held>,
}

impl Preview {
    /// The archive folder of the filed shift `unit` is, or is a part of; `None` for anything else.
    #[must_use]
    pub fn folder_of<'a>(&self, unit: &'a Unit) -> Option<&'a str> {
        folder_in(unit, self.archive.as_deref()?)
    }

    /// The candidates, in path order.
    pub fn candidates(&self) -> impl Iterator<Item = &Judged> {
        self.judged
            .iter()
            .filter(|j| matches!(j.standing, Standing::Candidate { .. }))
    }

    /// The items an exclusion keeps out, each named once: a part of an excluded shift is not
    /// named again.
    pub fn excluded(&self) -> impl Iterator<Item = (&Judged, &str)> {
        self.judged.iter().filter_map(|j| match &j.standing {
            Standing::Excluded(p) => {
                let shift_out = j.unit.shift.as_ref().is_some_and(|s| {
                    self.judged
                        .iter()
                        .any(|o| o.unit.rel == *s && matches!(o.standing, Standing::Excluded(_)))
                });
                (!shift_out).then_some((j, p.as_str()))
            }
            _ => None,
        })
    }

    /// The repositories that track any of `unit`.
    #[must_use]
    pub fn tracked_in(&self, unit: &Unit) -> Vec<&Repo> {
        self.repos
            .iter()
            .filter(|r| {
                r.files.contains(&unit.rel)
                    || r.files
                        .range(format!("{}/", unit.rel)..)
                        .next()
                        .is_some_and(|f| unit.holds(f))
            })
            .collect()
    }

    /// What removing `unit` means for other clones: one sentence for each repository that tracks it,
    /// or that none does.
    #[must_use]
    pub fn collaborators(&self, unit: &Unit) -> Vec<Said> {
        let repos = self.tracked_in(unit);
        if repos.is_empty() {
            return vec![said!(
                "gitUntracked",
                "not tracked in Git: no other clone has it, and this copy is the only one unless it was exported"
            )];
        }
        repos
            .iter()
            .map(|r| {
                if r.remote {
                    said!(
                        "gitTrackedShared",
                        "tracked in {repository}, which has a remote: removing it here leaves it in Git history and in every clone that has it, until a commit of the removal, which Nightshift never makes, is pulled",
                        repository = r.name
                    )
                } else {
                    said!(
                        "gitTracked",
                        "tracked in {repository}: removing it here leaves it in Git history; Nightshift never runs git rm or rewrites history",
                        repository = r.name
                    )
                }
            })
            .collect()
    }

    /// What takes room in the filed shifts, the biggest first: each kind of raw data, and the
    /// written records, as what it is, its files and its bytes.
    #[must_use]
    pub fn room(&self, site: &Site) -> Vec<(String, usize, u64)> {
        let mut kinds: Vec<(String, usize, u64)> = Vec::new();
        let mut written = (0, 0);
        for j in &self.judged {
            let (files, bytes) = (j.unit.files.len(), j.unit.bytes);
            if j.unit.category == Category::FiledShifts {
                written = (written.0 + files, written.1 + bytes);
            }
            let Some(said) = raw_expiry(site, &j.unit).and_then(|e| e.reasons.into_iter().next())
            else {
                continue;
            };
            written = (written.0 - files, written.1 - bytes);
            match kinds.iter_mut().find(|(kind, _, _)| *kind == said.text) {
                Some(kind) => {
                    kind.1 += files;
                    kind.2 += bytes;
                }
                None => kinds.push((said.text, files, bytes)),
            }
        }
        if written.0 > 0 {
            kinds.push((WRITTEN.to_owned(), written.0, written.1));
        }
        kinds.sort_by_key(|(_, _, bytes)| std::cmp::Reverse(*bytes));
        kinds
    }

    /// How many of the files of `unit` a commit holds as they are now.
    #[must_use]
    pub fn in_history(&self, unit: &Unit) -> usize {
        unit.files
            .iter()
            .filter(|(rel, _, _)| self.repos.iter().any(|r| r.committed.contains(rel)))
            .count()
    }

    /// Whether `unit` can be brought back once it is removed, and from where, in words a person
    /// reads.
    #[must_use]
    pub fn recoverable(&self, unit: &Unit) -> String {
        if let Some(held) = self.export_of(unit) {
            return format!("yes: a checked copy is at {}", held.archive);
        }
        let (held, all) = (self.in_history(unit), unit.files.len());
        if all > 0 && held == all {
            return "only from a commit, by hand and for as long as Git keeps it".to_owned();
        }
        if held > 0 {
            return format!(
                "{held} of its {all} files only from a commit, by hand; the rest not at all"
            );
        }
        "no: nothing else holds it, so it is gone for good unless a copy is made first".to_owned()
    }

    /// The verified export that holds `unit` as it is now.
    #[must_use]
    pub fn export_of(&self, unit: &Unit) -> Option<&Held> {
        self.exports
            .get(&(unit.rel.clone(), unit.fingerprint.clone()))
    }
}

fn log_path(site: &Site, archive: Option<&str>) -> Option<PathBuf> {
    archive.map(|a| site.state().root().join(a).join(LOG_FILE))
}

fn read_log(site: &Site, archive: Option<&str>) -> Vec<LogLine> {
    log_path(site, archive)
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .map_or_default(|t| rules::read_log(&t))
}

/// The first of `patterns` that names `u` or a file inside it.
fn matching(patterns: &[String], u: &Unit) -> Option<String> {
    patterns
        .iter()
        .find(|p| rules::names(p, &u.rel) || u.files.iter().any(|f| rules::names(p, &f.0)))
        .cloned()
}

/// What the policies expire of the items no exclusion keeps out.
fn expiries(
    settings: &Settings,
    units: &[Unit],
    excluded: &[Option<String>],
) -> Vec<Option<Expiry>> {
    let open: Vec<usize> = (0..units.len())
        .filter(|&i| excluded[i].is_none())
        .collect();
    let items: Vec<Item<'_>> = open
        .iter()
        .map(|&i| Item {
            rel: &units[i].rel,
            category: units[i].category,
            bytes: units[i].bytes,
            age_days: units[i].age.map(|a| a.0),
        })
        .collect();
    let mut expiry: Vec<Option<Expiry>> = vec![None; units.len()];
    for (k, e) in rules::expire(&items, &settings.policies)
        .into_iter()
        .enumerate()
    {
        expiry[open[k]] = e.map(Expiry::from);
    }
    expiry
}

/// The filed folders a live shift files into, each with the shift it belongs to. One that has ended
/// and waits to be filed has its policy in there already, so its ending names it too.
fn live_folders(site: &Site) -> Vec<(String, String)> {
    let ns = site.state().root();
    let mut out: Vec<(String, String)> = shifts(site.state())
        .into_iter()
        .flat_map(|name| {
            let own = site.for_shift(&name);
            let ended = own
                .path("ended")
                .and_then(|e| crate::record::records::field(&e, "shiftId"));
            [crate::checkout::work_target::policy_shift_id(&own), ended]
                .into_iter()
                .flatten()
                .filter_map(|id| rel_of(ns, &crate::filing::archive::folder_of(site, &id)?))
                .map(|folder| (folder, name.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    if !site.keeps_shifts() {
        out.extend(
            crate::checkout::work_target::policy_shift_id(site)
                .and_then(|id| crate::filing::archive::folder_of(site, &id))
                .and_then(|f| rel_of(ns, &f))
                .map(|f| (f, "the workspace".to_owned())),
        );
    }
    out
}

fn dangling(site: &Site, log: &[LogLine]) -> Vec<Missing> {
    let ns = site.state().root();
    let recs = records(site, &index_names(site));
    let mut out: Vec<Missing> = Vec::new();
    for (from, to, _) in &recs.links {
        if ns.join(to).is_named() || out.iter().any(|m| m.from == *from && m.to == *to) {
            continue;
        }
        let expired_on = log
            .iter()
            .rev()
            .find(|l| matches!(l.what, Logged::Expired | Logged::Restored) && inside(&l.path, to))
            .filter(|l| l.what == Logged::Expired)
            .map(|l| l.at.clone());
        out.push(Missing {
            from: from.clone(),
            to: to.clone(),
            expired_on,
        });
    }
    out
}

/// The folder, below the archive `root`, of the filed shift `unit` is or is a part of.
fn folder_in<'a>(unit: &'a Unit, root: &str) -> Option<&'a str> {
    let shift = unit.shift.as_deref().unwrap_or(&unit.rel);
    let folder = shift.strip_prefix(root)?.strip_prefix('/')?;
    (!folder.is_empty() && !folder.contains('/')).then_some(folder)
}

/// What the owner's rules make of the history: every item judged, what is skipped and why, the
/// links whose targets are gone, Git tracking and the exports that hold each item. Writes nothing.
#[must_use]
pub fn preview(site: &Site, basis: Basis) -> Preview {
    preview_in(site, basis, None)
}

/// The same preview, limited to one filed shift's archive folder when `shift` names one.
#[must_use]
pub fn preview_in(site: &Site, basis: Basis, shift: Option<&str>) -> Preview {
    preview_of(site, basis, shift, &|_| true)
}

pub(super) fn preview_of(
    site: &Site,
    basis: Basis,
    shift: Option<&str>,
    considered: &dyn Fn(&Unit) -> bool,
) -> Preview {
    let settings = settings(site);
    let found = find(site);
    let mut problems = Vec::new();
    let repos = repositories(site, &mut problems);
    let log = read_log(site, found.archive.as_deref());
    let mut exports = BTreeMap::new();
    for l in log.iter().filter(|l| l.what == Logged::Exported) {
        if let Some((fp, bytes, _, archive)) = rules::read_export_detail(&l.detail) {
            let present =
                fs::symlink_metadata(archive).is_ok_and(|m| m.is_file() && m.len() == bytes);
            if present {
                exports.insert(
                    (l.path.clone(), fp.to_owned()),
                    Held {
                        archive: archive.to_owned(),
                    },
                );
            }
        }
    }
    let archive = found.archive.clone();
    let judged = judge(
        site,
        &settings,
        found.units,
        (basis, &|u| {
            considered(u)
                && shift.is_none_or(|folder| {
                    archive.as_deref().and_then(|root| folder_in(u, root)) == Some(folder)
                })
        }),
    );
    let mut settings = settings;
    settings.problems.extend(problems);
    Preview {
        armed: armed_shift(site),
        missing: dangling(site, &log),
        archive: found.archive,
        skipped: found.skipped,
        judged,
        repos,
        exports,
        settings,
    }
}

/// A path the person names, from inside the records folder: one that opens with the folder's own or
/// default name, one relative to it, or an absolute one in it.
#[must_use]
pub fn state_rel(site: &Site, path: &str) -> Option<String> {
    let ns = site.state().root();
    let p = Path::new(path);
    let rel = if p.is_absolute() {
        let canon_ns = crate::system::fs::resolved(ns).ok()?;
        p.strip_prefix(ns)
            .ok()
            .or_else(|| p.strip_prefix(&canon_ns).ok())?
            .to_path_buf()
    } else {
        let named = site.below_records(path);
        PathBuf::from(
            named
                .strip_prefix(&format!("{STATE_FOLDER}/"))
                .unwrap_or(named),
        )
    };
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty() && parts.iter().all(|p| !p.is_empty() && p != ".." && p != "."))
        .then(|| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::units::{walk_with, Nested};
    use super::*;

    #[test]
    fn a_filed_folder_may_have_a_name_in_any_letters() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let name = "修复登录页面的错误";
        let shift = scratch.path().join(name);
        fs::create_dir(&shift).expect("the filed shift");
        assert!(!filed_name(&shift, name));
        fs::write(shift.join(".shift-id"), "a1\n").expect("its id");
        assert!(filed_name(&shift, name));
    }

    #[test]
    fn a_filed_list_with_a_damaged_byte_still_holds_its_open_work() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let list = scratch.path().join("punch-list.md");
        fs::write(&list, b"## Items\n\n- [ ] **1. Caf\xe9.**\n").expect("the damaged list");
        assert!(has_open_work(scratch.path()));
        fs::write(&list, b"## Items\n\n- [x] **1. Caf\xe9.**\n").expect("the damaged list");
        assert!(!has_open_work(scratch.path()));
    }

    #[test]
    fn the_record_walk_passes_a_worktree_and_the_size_walk_counts_it() {
        let ns = std::env::temp_dir().join(format!("ns-retention-walk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&ns);
        fs::create_dir_all(ns.join("shifts/r1")).expect("the run folder is made");
        fs::write(ns.join("shifts/r1/punch-list.md"), "# r1\n").expect("the punch list is written");
        fs::create_dir_all(ns.join("worktrees/w1/docs")).expect("the worktree is made");
        fs::write(ns.join("worktrees/w1/.git"), "gitdir: elsewhere\n")
            .expect("the worktree's link is written");
        fs::write(
            ns.join("worktrees/w1/docs/readme.md"),
            "# The code's own docs\n",
        )
        .expect("a worktree file is written");
        let read = |nested| {
            let (mut files, mut links) = (Vec::new(), Vec::new());
            walk_with(&ns, &ns, nested, &mut files, &mut links);
            files.into_iter().map(|(rel, _, _)| rel).collect::<Vec<_>>()
        };

        let records = read(Nested::Skipped);
        let sized = read(Nested::Walked);
        fs::remove_dir_all(&ns).expect("the scratch folder is removed");

        assert_eq!(records, ["shifts/r1/punch-list.md"]);
        assert_eq!(
            sized,
            [
                "shifts/r1/punch-list.md",
                "worktrees/w1/.git",
                "worktrees/w1/docs/readme.md"
            ]
        );
    }
}
