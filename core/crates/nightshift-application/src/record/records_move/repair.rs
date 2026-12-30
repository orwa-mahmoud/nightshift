//! What depends on the place of a records folder, written for the place it has now: the paths Git
//! keeps of the worktrees in it, the records and links that name it, and the other projects of the
//! person's list that keep their records there. What only its owner may change is named instead.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::relocation::{Relocation, Writes};
use nightshift_domain::sharing::covers;

use super::{list_name, Underway};
use crate::checkout::git::{self, GIT_FOLDER};
use crate::host::registrations;
use crate::project::paths::{project_names, shown, tidy};
use crate::project::projects;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::project::workspace::name_from;
use crate::receipt::receipt_files::revise_keeping_time;
use crate::record::revise::Revised;
use crate::record::shared_records;
use crate::record::sharing::tree;
use crate::shift::list_history::rewriting_paths;
use crate::system::fs::resolved;
use crate::system::write::replace;

/// What was written for the new place, and what could not be.
#[derive(Debug, Default)]
pub(super) struct Repaired {
    pub worktrees: usize,
    pub records: usize,
    /// The settings a person wrote that still name the earlier place, from the records folder.
    pub settings: Vec<String>,
    /// Each thing that still depends on the earlier place, with why.
    pub wrong: Vec<String>,
}

/// A checkout in the records whose repository keeps a path to it.
pub(crate) struct Checkout {
    pub at: PathBuf,
    /// The folder its repository keeps for it.
    own: PathBuf,
    /// The repository's Git folder.
    pub common: PathBuf,
}

impl Checkout {
    /// The checkout at `rel` in the records, which are in `now` and were in `was` when its link was
    /// written; `None` for a repository of its own, and for one its repository no longer has.
    fn read(now: &Path, was: &Path, rel: &str) -> Option<Self> {
        let at = now.join(rel);
        let link = fs::read_to_string(at.join(GIT_FOLDER)).ok()?;
        let to = link.trim_end().strip_prefix("gitdir: ")?;
        // A relative link counts from where the checkout was when it was written.
        [at.clone(), was.join(rel)].iter().find_map(|from| {
            let own = tidy(&from.join(to));
            let own = own
                .strip_prefix(was)
                .map_or_else(|_| own.clone(), |rest| now.join(rest));
            let common = fs::read_to_string(own.join("commondir")).ok()?;
            Some(Self {
                common: tidy(&own.join(common.trim_end())),
                own,
                at: at.clone(),
            })
        })
    }

    /// Whether it holds submodules, whose paths Git does not repair.
    pub fn holds_submodules(&self) -> bool {
        fs::read_dir(self.own.join("modules")).is_ok_and(|mut all| all.next().is_some())
    }

    /// The link file of the checkout by the path its repository keeps, wherever that leads now.
    fn known_link(&self) -> Option<PathBuf> {
        let said = fs::read_to_string(self.own.join("gitdir")).ok()?;
        Some(tidy(&self.own.join(said.trim_end())))
    }

    /// Where its repository says it is.
    pub fn known_at(&self) -> Option<PathBuf> {
        self.known_link()?.parent().map(Path::to_path_buf)
    }

    /// Write the two paths by which it and its repository find each other, for a Git older than
    /// 2.29, which has no command for it.
    fn connect(&self) -> std::io::Result<()> {
        let link = self.at.join(GIT_FOLDER);
        replace(&link, &format!("gitdir: {}\n", git_path(&self.own)))?;
        replace(&self.own.join("gitdir"), &format!("{}\n", git_path(&link)))
    }

    /// Whether its repository finds it where it is.
    fn is_known(&self) -> bool {
        let link = resolved(self.at.join(GIT_FOLDER)).ok();
        link.is_some() && self.known_link().and_then(|known| resolved(known).ok()) == link
    }
}

/// `path` the way Git writes one in its own files.
fn git_path(path: &Path) -> String {
    let shown = path.display().to_string();
    if cfg!(windows) {
        shown.replace('\\', "/")
    } else {
        shown
    }
}

/// Every checkout in the records folder `now`, which was at `was` when their links were written.
///
/// # Errors
/// A folder that cannot be read.
pub(crate) fn checkouts(now: &Path, was: &Path) -> Result<Vec<Checkout>, String> {
    Ok(tree(now)?
        .dirs
        .iter()
        .filter_map(|rel| Checkout::read(now, was, rel))
        .collect())
}

/// Every entry the system's own schedulers hold that names a place in `folder`, or that could not
/// be read, as a line says it.
pub(super) fn schedules(folder: &Path) -> Vec<String> {
    let (found, problems) = registrations::naming(&[folder]);
    found
        .iter()
        .map(|entry| {
            format!(
                "{} names a place in {}. Register it again, so it uses the folder the project has now.",
                entry.kept,
                shown(folder)
            )
        })
        .chain(
            problems
                .into_iter()
                .map(|why| format!("A schedule was not checked: {why}")),
        )
        .collect()
}

/// Write everything that depends on the place of the records of `site`, which were in `was`, for
/// the place they are in now. What is written already stays as it is, so this can be done again.
pub(super) fn all(site: &Site, was: &Path) -> Repaired {
    let mut done = Repaired::default();
    worktrees(site, was, &mut done);
    records(site, was, &mut done);
    followers(site, was, &mut done);
    done
}

/// Tell each repository where its worktrees in the records are.
fn worktrees(site: &Site, was: &Path, done: &mut Repaired) {
    let found = match checkouts(site.state().root(), was) {
        Ok(found) => found,
        Err(why) => return done.wrong.push(why),
    };
    let mut by_repository: BTreeMap<&Path, Vec<&Checkout>> = BTreeMap::new();
    for checkout in found.iter().filter(|checkout| !checkout.is_known()) {
        by_repository
            .entry(&checkout.common)
            .or_default()
            .push(checkout);
    }
    for (common, moved) in by_repository {
        let paths: Vec<String> = moved.iter().map(|c| c.at.display().to_string()).collect();
        let mut args = vec!["worktree", "repair"];
        args.extend(paths.iter().map(String::as_str));
        let mut why = "Git said nothing".to_owned();
        if let Err(refused) = git::exchange(common, &args, b"", |code| code == 0) {
            why = refused;
            for checkout in moved.iter().filter(|checkout| !checkout.is_known()) {
                if let Err(e) = checkout.connect() {
                    why = format!("{why}; its link could not be written: {e}");
                }
            }
        }
        let (known, lost): (Vec<&Checkout>, Vec<&Checkout>) =
            moved.into_iter().partition(|checkout| checkout.is_known());
        done.worktrees += known.len();
        done.wrong.extend(lost.iter().map(|checkout| {
            format!(
                "Git does not find the worktree {}: {why}",
                shown(&checkout.at)
            )
        }));
    }
}

/// Every way the folder that was at `was` is written whole: through each name of the folder it was
/// in.
fn written(was: &Path) -> Vec<String> {
    let mut all = vec![was.display().to_string()];
    if let (Some(up), Some(name)) = (was.parent(), was.file_name()) {
        all.extend(
            project_names(up)
                .iter()
                .map(|up| Path::new(up).join(name).display().to_string()),
        );
    }
    all
}

/// Write the paths in the records for the place the folder has now.
fn records(site: &Site, was: &Path, done: &mut Repaired) {
    let now = site.state().root();
    let place = Relocation::new(
        &written(was),
        &shown(now),
        (name_from(site.workspace(), was), site.records_name()),
    );
    let files = match tree(now) {
        Ok(found) => found.files,
        Err(why) => return done.wrong.push(why),
    };
    let note = Underway::file(site);
    for rel in files.iter().filter(|rel| note != Some(now.join(rel))) {
        match rewrite(site, &place, rel) {
            Ok(Rewritten::Written) => done.records += 1,
            Ok(Rewritten::Stale) => done.settings.push(rel.clone()),
            Ok(Rewritten::Same) => {}
            Err(why) => done.wrong.push(format!(
                "{} still names the earlier place: {why}",
                shown(&now.join(rel))
            )),
        }
    }
}

/// What became of a record whose folder moved.
enum Rewritten {
    /// It names nothing that moved.
    Same,
    Written,
    /// It holds settings that name the earlier place.
    Stale,
}

/// Write the record `rel` for the place its folder has now.
fn rewrite(site: &Site, place: &Relocation, rel: &str) -> Result<Rewritten, String> {
    let path = site.state().root().join(rel);
    let writes = Writes::of(site.table(), rel);
    let archive = site.table().path_at(LAYOUT_VERSION, "archive");
    // A filed shift keeps its rules as they were.
    let filed = archive.is_some_and(|archive| covers(archive.trim_end_matches('/'), rel));
    let settings = !filed && shared_records::is_settings(site, rel);
    if !settings && writes == Writes::History || !is_plain_file(&path) {
        return Ok(Rewritten::Same);
    }
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(Rewritten::Same);
    };
    if settings {
        return Ok(if place.leaves_behind(&text) {
            Rewritten::Stale
        } else {
            Rewritten::Same
        });
    }
    let is_there = |path: &str| Path::new(path).is_there();
    let next = match writes {
        Writes::Fields => place.fields(&text),
        Writes::Orders => place.orders(&place.page(rel, &text, &is_there)),
        Writes::Links => place.page(rel, &text, &is_there),
        Writes::History => return Ok(Rewritten::Same),
    };
    if next == text {
        return Ok(Rewritten::Same);
    }
    let about = fs::metadata(&path).map_err(|e| e.to_string())?;
    rewriting_paths(site, rel, || {
        match revise_keeping_time(&path, &text, &next) {
            Ok(Revised::Done) => Ok(true),
            Ok(Revised::Changed) => Err("something else was writing to it".to_owned()),
            Err(e) => Err(e.to_string()),
        }
    })?;
    fs::set_permissions(&path, about.permissions()).map_err(|e| e.to_string())?;
    Ok(Rewritten::Written)
}

/// Name the new place for every other project of the person's list that keeps its records in the
/// folder.
fn followers(site: &Site, was: &Path, done: &mut Repaired) {
    let now = site.state().root();
    for (project, records) in projects::records_by_project() {
        if records != was || project == site.workspace() {
            continue;
        }
        if let Err(why) = projects::keep_records(&project, list_name(&project, now), None) {
            done.wrong.push(why);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::scratch::Scratch;

    #[test]
    fn a_worktree_and_its_repository_find_each_other_where_both_were_moved() {
        let scratch = Scratch::new(&std::env::temp_dir()).expect("a scratch folder");
        let root = resolved(scratch.path()).expect("it resolves");
        let (was, now) = (root.join("was"), root.join("now"));
        fs::create_dir_all(&was).expect("the folder is made");
        let person = ["-c", "user.name=B", "-c", "user.email=b@example.com"];
        let git = |dir: &Path, args: &[&str]| {
            git::read(dir, &[&person[..], args].concat(), usize::MAX).expect("git answers")
        };
        git(&was, &["init", "-q", "repo"]);
        let repo = was.join("repo");
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&repo, &["worktree", "add", "-q", "-b", "side", "../wt"]);
        fs::rename(&was, &now).expect("both move");

        let checkout = Checkout::read(&now, &was, "wt").expect("the checkout");
        assert!(!checkout.is_known());
        checkout.connect().expect("they are written");
        assert!(checkout.is_known());
        let (branch, _) = git(&now.join("wt"), &["rev-parse", "--abbrev-ref", "HEAD"]);
        assert_eq!(branch.trim(), "side");
    }
}
