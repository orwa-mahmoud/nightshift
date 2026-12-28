//! What Git shares of the project's records now, category by category, and what a link in one leads to.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::project::paths::tidy;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::record::shared_records;
use crate::record::shared_records::{Fixed, Holding};
use crate::record::sharing::{self as git_sharing, OwnCommits, Repo, Tree};
use nightshift_domain::layout::{layout_version, RowKind};
use nightshift_domain::lifecycle::FileClass;
use nightshift_domain::sharing;
use nightshift_domain::sharing::{Category, Choice, Choices, Sensitive, Target};
use serde_json::{json, Value};

use super::instructions::instructions;
use super::{ARCHIVE, PROBE};

/// A project as sharing reads it: its site, repository, tree and the shipped tables.
pub(in crate::verbs) struct Project {
    pub site: Site,
    pub repo: Repo,
    pub tree: Tree,
    classes: BTreeMap<String, FileClass>,
    version: u32,
}

impl Project {
    /// The project at `project` (any folder of it).
    ///
    /// # Errors
    /// The folder or its records cannot be read.
    pub fn open(project: &Path) -> Result<Self, String> {
        let host = crate::system::fs::resolved(project)
            .map_err(|e| format!("cannot cd to {}: {e}", project.display()))?;
        let workspace = workspace_root(&host).map_err(|e| e.to_string())?;
        let site = Site::open(&workspace, None).map_err(|e| e.to_string())?;
        if !site.state().root().holds_folder() {
            return Err(format!(
                "{} has no {}/ folder; run Setup first",
                workspace.display(),
                site.records_name()
            ));
        }
        let repo = Repo::of(&workspace);
        let tree = git_sharing::tree(site.state().root())?;
        let classes = crate::project::tables::lifecycle_table().map_err(|e| e.to_string())?;
        let version = layout_version(site.state());
        Ok(Self {
            site,
            repo,
            tree,
            classes,
            version,
        })
    }

    /// The path `key` has in this layout, without a trailing `/`, and whether it is a folder.
    pub(super) fn pattern(&self, key: &str) -> Option<(String, bool)> {
        let path = self.site.table().path_at(self.version, key)?;
        let dir = self
            .site
            .table()
            .rows()
            .iter()
            .filter(|r| r.key == key && r.since <= self.version && r.kind.resolves())
            .max_by_key(|r| r.since)
            .is_some_and(|r| matches!(r.kind, RowKind::Dir | RowKind::Group));
        Some((path.trim_end_matches('/').to_owned(), dir))
    }

    /// What `targets` mean to share: a named path as it is, a pattern as the paths it names on disk.
    pub(super) fn wanted_by(&self, targets: &[Target]) -> Vec<String> {
        targets
            .iter()
            .filter(|t| t.choice == Choice::Shared)
            .flat_map(|t| {
                if t.literal {
                    vec![t.path.clone()]
                } else {
                    self.instances(&t.path)
                }
            })
            .collect()
    }

    /// Every path on disk `pattern` names, a `*` matching one visible name.
    fn instances(&self, pattern: &str) -> Vec<String> {
        let want: Vec<&str> = pattern.split('/').collect();
        self.tree
            .files
            .iter()
            .chain(&self.tree.dirs)
            .filter(|p| {
                let got: Vec<&str> = p.split('/').collect();
                got.len() == want.len()
                    && want.iter().zip(&got).all(|(w, g)| {
                        if *w == "*" {
                            !g.starts_with('.')
                        } else {
                            w == g
                        }
                    })
            })
            .cloned()
            .collect()
    }

    /// A path the person typed, from the records folder.
    pub(super) fn typed(&self, named: &str) -> Result<String, String> {
        sharing::inside_path(self.site.below_records(named), &self.site.records_name())
    }

    pub(super) fn is_dir(&self, rel: &str) -> bool {
        self.tree.dirs.iter().any(|d| d == rel)
    }

    /// The layout key a state path is, or sits in: the most specific row that covers it.
    fn key_of(&self, rel: &str) -> Option<String> {
        self.classes
            .keys()
            .filter_map(|k| self.pattern(k).map(|(p, _)| (k, p)))
            .filter(|(_, p)| sharing::covers(p, rel))
            .max_by_key(|(_, p)| p.split('/').count())
            .map(|(k, _)| k.clone())
    }

    /// Why the state file `rel` should not leave the person's machine.
    pub(super) fn sensitive(&self, rel: &str) -> Option<Sensitive> {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let by_key = || {
            let key = self.key_of(rel)?;
            sharing::by_key(&key, self.classes.get(&key)?.lifecycle)
        };
        sharing::by_name(name).or_else(by_key).or_else(|| {
            let (archive, _) = self.pattern(ARCHIVE)?;
            sharing::is_filed_private(&archive, rel).then_some(Sensitive::Runtime)
        })
    }

    /// The choices Nightshift's block records now, and the person's own lines.
    pub(super) fn choices(&self) -> Result<(String, Choices, Vec<String>), String> {
        let text = git_sharing::ignore_text(self.site.state().root())?;
        let (_, block) = sharing::split(&text);
        Ok((text, sharing::recorded(&block), block))
    }

    /// The targets `choices` covers, in the order the block carries them out: categories first, then
    /// the raw data a shared archive keeps personal, then the paths the person named, shallowest
    /// first.
    pub(super) fn targets(&self, choices: &Choices) -> Vec<Target> {
        let mut out = Vec::new();
        let mut raw = Vec::new();
        for (category, choice) in &choices.categories {
            for key in category.keys() {
                if let Some((path, dir)) = self.pattern(key) {
                    if *key == ARCHIVE && *choice == Choice::Shared {
                        raw.extend(sharing::filed_private(&path));
                    }
                    out.push(Target {
                        path,
                        dir,
                        literal: false,
                        choice: *choice,
                    });
                }
            }
        }
        out.append(&mut raw);
        let mut named: Vec<(&String, &Choice)> = choices.paths.iter().collect();
        named.sort_by_key(|(p, _)| (p.split('/').count(), (*p).clone()));
        for (path, choice) in named {
            out.push(Target {
                path: path.clone(),
                dir: self.is_dir(path),
                literal: true,
                choice: *choice,
            });
        }
        out
    }

    /// The paths Git is asked about for `pattern`: what is on disk, else one probe instance.
    fn probes(&self, pattern: &str) -> Vec<String> {
        let found = self.instances(pattern);
        if found.is_empty() {
            vec![pattern.replace('*', PROBE)]
        } else {
            found
        }
    }

    /// Every path of the state folder, and the probes of every category's keys, named from the
    /// repository's top; and those of the probes that are folders.
    fn every_path(&self) -> (Vec<String>, Vec<String>) {
        let mut all: BTreeSet<String> = self
            .tree
            .files
            .iter()
            .chain(&self.tree.dirs)
            .cloned()
            .collect();
        let mut dirs = Vec::new();
        for category in Category::ALL {
            for key in category.keys() {
                if let Some((p, dir)) = self.pattern(key) {
                    let probes = self.probes(&p);
                    if dir {
                        dirs.extend(probes.iter().map(|x| self.repo.from_top(x)));
                    }
                    all.extend(probes);
                }
            }
        }
        (all.iter().map(|p| self.repo.from_top(p)).collect(), dirs)
    }

    fn strip(&self, from_top: &BTreeSet<String>) -> BTreeSet<String> {
        from_top
            .iter()
            .filter_map(|p| self.repo.in_state(p).map(str::to_owned))
            .collect()
    }

    /// The state paths Git ignores now, asked the same way as for another text so a probe of a
    /// key not on disk yet reads alike.
    pub(super) fn ignored_now(&self) -> Result<BTreeSet<String>, String> {
        let text = git_sharing::ignore_text(self.site.state().root())?;
        self.ignored_with(&text)
    }

    /// The state paths Git would ignore were the ignore file `text`.
    fn ignored_with(&self, text: &str) -> Result<BTreeSet<String>, String> {
        self.ignored_in(&self.repo, text)
    }

    /// As [`ignored_with`](Self::ignored_with), under the rules of `repo`.
    pub(super) fn ignored_in(&self, repo: &Repo, text: &str) -> Result<BTreeSet<String>, String> {
        let (paths, dirs) = self.every_path();
        Ok(self.strip(&git_sharing::ignored_with(repo, text, &paths, &dirs)?))
    }

    /// Whether Git sees every record of `category`, those that are not there yet included.
    pub(super) fn sees(&self, category: Category, ignored: &BTreeSet<String>) -> bool {
        category
            .keys()
            .iter()
            .filter_map(|key| self.pattern(key))
            .flat_map(|(pattern, _)| self.probes(&pattern))
            .all(|rel| !hidden(ignored, &rel))
    }

    /// The block that carries out `choices` over the person's own lines in `text`, under the rules
    /// of `repo`.
    pub(super) fn block(
        &self,
        repo: &Repo,
        text: &str,
        choices: &Choices,
    ) -> Result<Vec<String>, String> {
        let targets = self.targets(choices);
        let (person, _) = sharing::split(text);
        let person = person.join("\n");
        let mut folders: BTreeSet<String> = BTreeSet::new();
        for t in targets.iter().filter(|t| t.choice == Choice::Shared) {
            let segments: Vec<&str> = t.path.split('/').collect();
            for depth in 1..segments.len() {
                folders.insert(segments[..depth].join("/"));
            }
        }
        let probes: BTreeMap<String, Vec<String>> = folders
            .iter()
            .map(|f| (f.clone(), self.probes(f)))
            .collect();
        let asked: Vec<String> = probes
            .values()
            .flatten()
            .map(|p| self.repo.from_top(p))
            .collect();
        let closed = self.strip(&git_sharing::ignored_with(repo, &person, &asked, &asked)?);
        let is_closed = |folder: &str| {
            probes
                .get(folder)
                .is_some_and(|ps| ps.iter().any(|p| closed.contains(p)))
        };
        Ok(sharing::block(choices, &targets, &is_closed))
    }
}

/// Whether Git ignores the state path `rel`, itself or through a folder above it: `check-ignore`
/// answers for both.
pub(super) fn hidden(ignored: &BTreeSet<String>, rel: &str) -> bool {
    ignored.contains(rel)
}

/// What Git holds for a state path now.
fn git_state(
    p: &Project,
    tracked: &BTreeSet<String>,
    ignored: &BTreeSet<String>,
    rel: &str,
) -> &'static str {
    let exists = p.tree.files.iter().chain(&p.tree.dirs).any(|f| f == rel);
    let prefix = format!("{rel}/");
    if tracked.contains(rel) || tracked.iter().any(|t| t.starts_with(&prefix)) {
        "tracked"
    } else if !exists {
        "absent"
    } else if hidden(ignored, rel) {
        "ignored"
    } else {
        "untracked"
    }
}

fn choice_word(shared: bool) -> &'static str {
    if shared {
        Choice::Shared.word()
    } else {
        Choice::Personal.word()
    }
}

/// One link a shared record holds, resolved.
enum Resolved {
    Outside,
    Missing,
    /// A record, named from the state folder.
    Record(String),
    /// Another file of the workspace, named from the top of the repository the workspace is in.
    Beside(String),
}

/// `path` as Git spells it.
fn slashed(path: &Path) -> String {
    crate::project::paths::shown(path)
}

/// What the link `target` of `record` names; `around` is the repository the workspace is in. A
/// record is one of the project's wherever the project keeps its records.
fn resolve_link(p: &Project, around: &Repo, record: &str, target: &str) -> Resolved {
    let workspace = crate::system::fs::resolved(p.site.workspace())
        .unwrap_or_else(|_| p.site.workspace().to_path_buf());
    let state = p.site.state().root();
    let from = state.join(record);
    let base = from.parent().unwrap_or(state);
    let candidates = if nightshift_domain::path_text::is_absolute(target) {
        vec![tidy(Path::new(target))]
    } else {
        vec![tidy(&base.join(target)), tidy(&p.site.stored_path(target))]
    };
    let inside = |path: &Path| path.starts_with(&workspace) || path.starts_with(state);
    if candidates.iter().all(|c| !inside(c)) {
        return Resolved::Outside;
    }
    let Some(found) = candidates.iter().find(|c| inside(c) && c.is_named()) else {
        return if inside(&candidates[0]) {
            Resolved::Missing
        } else {
            Resolved::Outside
        };
    };
    if let Ok(rel) = found.strip_prefix(state) {
        return Resolved::Record(slashed(rel));
    }
    Resolved::Beside(
        found
            .strip_prefix(&around.top)
            .map_or_else(|_| found.display().to_string(), slashed),
    )
}

/// One category's sharing as it stands: every path its patterns reach, each path the person
/// chose that they cover, and the category's choice, or whether all of it is shared. `git` is
/// what Git tracks and what it ignores.
fn category_state(
    p: &Project,
    category: Category,
    choices: &Choices,
    (tracked, ignored): (&BTreeSet<String>, &BTreeSet<String>),
) -> Value {
    let mut paths: Vec<Value> = Vec::new();
    let mut patterns = Vec::new();
    for key in category.keys() {
        let Some((pattern, _)) = p.pattern(key) else {
            continue;
        };
        for rel in p.probes(&pattern) {
            let shared = !hidden(ignored, &rel);
            if !rel.split('/').any(|s| s == PROBE) {
                paths.push(json!({
                    "path": rel, "key": key, "choice": choice_word(shared),
                    "git": git_state(p, tracked, ignored, &rel),
                    "ownChoice": choices.paths.contains_key(&rel),
                }));
            }
        }
        patterns.push(pattern);
    }
    for named in choices.paths.keys() {
        let listed = paths.iter().any(|v| v["path"] == named.as_str());
        if !listed && patterns.iter().any(|pat| sharing::covers(pat, named)) {
            paths.push(json!({
                "path": named, "key": p.key_of(named).unwrap_or_default(),
                "choice": choice_word(!hidden(ignored, named)),
                "git": git_state(p, tracked, ignored, named), "ownChoice": true,
            }));
        }
    }
    let choice = choices
        .categories
        .get(&category)
        .map_or_else(|| choice_word(p.sees(category, ignored)), |c| c.word());
    json!({ "category": category.word(), "choice": choice, "paths": paths })
}

/// The project's sharing as it stands, as the contract's `SharingState`.
///
/// # Errors
/// Git or the records cannot be read.
pub(in crate::verbs) fn state(p: &Project) -> Result<Value, String> {
    let (_, choices, _) = p.choices()?;
    let tracked = git_sharing::tracked(&p.repo)?;
    let ignored = p.ignored_now()?;
    let git = (&tracked, &ignored);
    let categories: Vec<Value> = Category::ALL
        .into_iter()
        .map(|category| category_state(p, category, &choices, git))
        .collect();
    let visible: Vec<&String> = p
        .tree
        .files
        .iter()
        .filter(|f| !hidden(&ignored, f))
        .collect();
    let (unfollowable, reconstructable) = links(p, &visible, &ignored)?;
    let sensitive: Vec<Value> = visible
        .iter()
        .filter_map(|f| {
            p.sensitive(f)
                .map(|k| json!({ "path": f, "kind": k.word() }))
        })
        .collect();
    Ok(json!({
        "solo": choices.solo(),
        "repository": p.repo.online.then(|| p.repo.top.display().to_string()),
        "categories": categories,
        "unfollowable": unfollowable,
        "reconstructable": reconstructable,
        "sensitive": sensitive,
        "naming": naming(&shared_records::holding(&p.site, visible)?),
        "pulled": pulled(p, &tracked)?,
    }))
}

/// The records that name this computer, as the contract's `NamingRecord`s.
pub(super) fn naming(files: &[Holding]) -> Vec<Value> {
    files
        .iter()
        .map(|f| {
            json!({
                "path": f.path, "paths": f.paths, "conversations": f.conversations,
                "fixed": f.fixed.map(Fixed::word),
            })
        })
        .collect()
}

/// The links in the shared Markdown records others cannot follow, and the records whose every
/// link resolves inside the shared tree.
fn links(
    p: &Project,
    visible: &[&String],
    ignored: &BTreeSet<String>,
) -> Result<(Vec<Value>, Vec<String>), String> {
    let around = Repo::around(p.site.workspace());
    let mut found: Vec<(String, String, Resolved)> = Vec::new();
    let mut records = Vec::new();
    for rel in visible.iter().filter(|f| {
        Path::new(f)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
    }) {
        let path = p.site.state().root().join(rel);
        let bytes = match fs::read(&path) {
            // Gone since the folder was read, or a link that leads nowhere: it holds no links.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            read => read.map_err(|e| format!("{} cannot be read: {e}", path.display()))?,
        };
        records.push((*rel).clone());
        // One in another encoding, as Windows PowerShell writes its output, holds none either.
        for target in sharing::links(&String::from_utf8_lossy(&bytes)) {
            let resolved = resolve_link(p, &around, rel, &target);
            found.push(((*rel).clone(), target, resolved));
        }
    }
    let beside: Vec<String> = found
        .iter()
        .filter_map(|(_, _, r)| match r {
            Resolved::Beside(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    let ignored_beside = if around.online {
        git_sharing::ignored_now(&around, &beside)?
    } else {
        beside.iter().cloned().collect()
    };
    let mut unfollowable = Vec::new();
    let mut broken: BTreeSet<String> = BTreeSet::new();
    for (from, to, resolved) in found {
        let why = match resolved {
            Resolved::Outside => Some("outside"),
            Resolved::Missing => Some("missing"),
            Resolved::Record(rel) => hidden(ignored, &rel).then_some("personal"),
            Resolved::Beside(t) => ignored_beside.contains(&t).then_some("personal"),
        };
        if let Some(why) = why {
            broken.insert(from.clone());
            unfollowable.push(json!({ "from": from, "to": to, "why": why }));
        }
    }
    let reconstructable = records
        .into_iter()
        .filter(|r| !broken.contains(r))
        .collect();
    Ok((unfollowable, reconstructable))
}

/// The shared rules, plans and catalogs that hold something from others that no start of the person's here
/// has named: their content differs from the revision recorded in the person's room, and not by what was
/// written on this computer alone.
pub(super) fn pulled(p: &Project, tracked: &BTreeSet<String>) -> Result<Vec<Value>, String> {
    let accepted = match crate::planning::room::folder(p.site.workspace()) {
        Some(room) => crate::planning::room::accepted(&room)?,
        None => BTreeMap::new(),
    };
    let changed: Vec<_> = instructions(p, tracked)?
        .into_iter()
        .filter(|(rel, _, revision)| accepted.get(rel) != Some(revision))
        .collect();
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    let own = OwnCommits::of(&p.repo)?;
    let mut out = Vec::new();
    for (rel, category, revision) in changed {
        let before = accepted.get(&rel);
        let known = |text: &[u8]| before == Some(&nightshift_domain::digest::sha256_hex(text));
        if !own.wrote(&p.repo, &rel, known)? {
            out.push(json!({ "path": rel, "category": category.word(), "revision": revision, "before": before }));
        }
    }
    Ok(out)
}
