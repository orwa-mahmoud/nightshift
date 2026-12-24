//! `ns share`: what the project shares through Git and what stays the person's, and the one way
//! Nightshift changes it. Each category of records is a set of layout keys; whether a path is
//! shared is what Git's ignore rules make of it, asked of Git itself, in the repository that holds
//! the records: the project's, the records folder's own, or another one around it. A change
//! rewrites only Nightshift's own block of that folder's `.gitignore`, keeps every line the person
//! wrote, and checks the index again afterwards. Nothing here stages, untracks, commits, pushes or
//! touches a remote. Shared rules, plans and catalogs that changed since the person accepted them
//! are data until `--accept` records their revisions in the person's room. A record that names this
//! computer, by a path of it or a conversation's id, is listed, and written without it only by
//! `--clean`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::fits::INSTRUCTION;
use nightshift_domain::layout::{layout_version, shift_of, RowKind};
use nightshift_domain::lifecycle::FileClass;
use nightshift_domain::sharing::{self, Category, Choice, Choices, Sensitive, Target};
use nightshift_infra::drafts;
use nightshift_infra::paths::tidy;
use nightshift_infra::shared_records::{self, Fixed, Holding};
use nightshift_infra::sharing::{self as git_sharing, OwnCommits, Repo, Tree};
use nightshift_infra::shifts::Brought;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use serde_json::{json, Value};

const USAGE: &str = include_str!("../../usage/share.txt");
/// The name a probe gives one instance of a `*` segment, for a key with no instance on disk yet.
const PROBE: &str = "_";
/// The layout key of the folder that holds the filed shifts.
const ARCHIVE: &str = "archive";

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("share: {message}");
    code
}

/// A project as sharing reads it: its site, repository, tree and the shipped tables.
pub(super) struct Project {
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
        let host = nightshift_infra::paths::resolved(project)
            .map_err(|e| format!("cannot cd to {}: {e}", project.display()))?;
        let workspace = workspace_root(&host).map_err(|e| e.to_string())?;
        let site = Site::open(&workspace, None).map_err(|e| e.to_string())?;
        if !site.state().root().is_dir() {
            return Err(format!(
                "{} has no {}/ folder; run Setup first",
                workspace.display(),
                site.records_name()
            ));
        }
        let repo = Repo::of(&workspace);
        let tree = git_sharing::tree(site.state().root())?;
        let classes = nightshift_infra::lifecycle_table().map_err(|e| e.to_string())?;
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
    fn pattern(&self, key: &str) -> Option<(String, bool)> {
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
    fn wanted_by(&self, targets: &[Target]) -> Vec<String> {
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
    fn typed(&self, named: &str) -> Result<String, String> {
        sharing::inside_path(self.site.below_records(named), &self.site.records_name())
    }

    fn is_dir(&self, rel: &str) -> bool {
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
    fn sensitive(&self, rel: &str) -> Option<Sensitive> {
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
    fn choices(&self) -> Result<(String, Choices, Vec<String>), String> {
        let text = git_sharing::ignore_text(self.site.state().root())?;
        let (_, block) = sharing::split(&text);
        Ok((text, sharing::recorded(&block), block))
    }

    /// The targets `choices` covers, in the order the block carries them out: categories first, then
    /// the raw data a shared archive keeps personal, then the paths the person named, shallowest
    /// first.
    fn targets(&self, choices: &Choices) -> Vec<Target> {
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
    fn ignored_now(&self) -> Result<BTreeSet<String>, String> {
        let text = git_sharing::ignore_text(self.site.state().root())?;
        self.ignored_with(&text)
    }

    /// The state paths Git would ignore were the ignore file `text`.
    fn ignored_with(&self, text: &str) -> Result<BTreeSet<String>, String> {
        self.ignored_in(&self.repo, text)
    }

    /// As [`ignored_with`](Self::ignored_with), under the rules of `repo`.
    fn ignored_in(&self, repo: &Repo, text: &str) -> Result<BTreeSet<String>, String> {
        let (paths, dirs) = self.every_path();
        Ok(self.strip(&git_sharing::ignored_with(repo, text, &paths, &dirs)?))
    }

    /// Whether Git sees every record of `category`, those that are not there yet included.
    fn sees(&self, category: Category, ignored: &BTreeSet<String>) -> bool {
        category
            .keys()
            .iter()
            .filter_map(|key| self.pattern(key))
            .flat_map(|(pattern, _)| self.probes(&pattern))
            .all(|rel| !hidden(ignored, &rel))
    }

    /// The block that carries out `choices` over the person's own lines in `text`, under the rules
    /// of `repo`.
    fn block(&self, repo: &Repo, text: &str, choices: &Choices) -> Result<Vec<String>, String> {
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
fn hidden(ignored: &BTreeSet<String>, rel: &str) -> bool {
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
    path.to_string_lossy().replace('\\', "/")
}

/// What the link `target` of `record` names; `around` is the repository the workspace is in. A
/// record is one of the project's wherever the project keeps its records.
fn resolve_link(p: &Project, around: &Repo, record: &str, target: &str) -> Resolved {
    let workspace = nightshift_infra::paths::resolved(p.site.workspace())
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
    let Some(found) = candidates
        .iter()
        .find(|c| inside(c) && fs::symlink_metadata(c).is_ok())
    else {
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
pub(super) fn state(p: &Project) -> Result<Value, String> {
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
fn naming(files: &[Holding]) -> Vec<Value> {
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
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
        records.push((*rel).clone());
        for target in sharing::links(&text) {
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

/// The shared rules, plans and catalogs that hold something from others the person has not accepted:
/// their content differs from the revision recorded in the person's room, and not by what was
/// written on this computer alone.
fn pulled(p: &Project, tracked: &BTreeSet<String>) -> Result<Vec<Value>, String> {
    let accepted = match nightshift_infra::room::folder(p.site.workspace()) {
        Some(room) => nightshift_infra::room::accepted(&room)?,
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
        let known = |text: &[u8]| before == Some(&sharing::revision(text));
        if !own.wrote(&p.repo, &rel, known)? {
            out.push(json!({ "path": rel, "category": category.word(), "revision": revision, "accepted": before }));
        }
    }
    Ok(out)
}

/// Whether a shift of this clone could ever follow the tracked file `rel`: not a plan's identity,
/// and nothing of a shift another clone started, which goes on only there.
fn is_followed(p: &Project, brought: &Brought, rel: &str) -> bool {
    let is = |key: &str| {
        p.pattern(key)
            .is_some_and(|(pat, _)| sharing::covers(&pat, rel))
    };
    !is("plan-identity")
        && !is("shift-identity")
        && !shift_of(rel).is_some_and(|name| brought.has(&p.site, name))
}

/// Every tracked file of a category that instructs a shift of this clone, with its category and
/// revision now. The drafting table is one once somebody typed in it; else it only lists the drafts.
fn instructions(
    p: &Project,
    tracked: &BTreeSet<String>,
) -> Result<Vec<(String, Category, String)>, String> {
    let brought = Brought::to(&p.site)?;
    let table = p.site.path("drafting-table");
    let mut out = Vec::new();
    for rel in tracked.iter().filter(|rel| is_followed(p, &brought, rel)) {
        let Some(category) = Category::ALL
            .into_iter()
            .filter(|c| c.instructs())
            .find(|c| {
                c.keys()
                    .iter()
                    .filter_map(|k| p.pattern(k))
                    .any(|(pat, _)| sharing::covers(&pat, rel))
            })
        else {
            continue;
        };
        let path = p.site.state().root().join(rel);
        if !path.is_file() {
            continue;
        }
        let bytes =
            fs::read(&path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
        if table.as_ref() == Some(&path) && !drafts::has_typed(&String::from_utf8_lossy(&bytes)) {
            continue;
        }
        out.push((rel.clone(), category, sharing::revision(&bytes)));
    }
    Ok(out)
}

/// The pulled instructions the start of a shift must not bind before the person accepts them:
/// each path and why.
///
/// # Errors
/// Git or the room cannot be read.
pub fn unaccepted(project: &Path) -> Result<Vec<String>, String> {
    if !Repo::of(project).online {
        return Ok(Vec::new());
    }
    let p = Project::open(project)?;
    let tracked = git_sharing::tracked(&p.repo)?;
    Ok(pulled(&p, &tracked)?
        .iter()
        .map(|v| v["path"].as_str().unwrap_or_default().to_owned())
        .collect())
}

/// Record the person's acceptance of the pulled instructions `named` (every one when none is
/// named), and answer the sharing that stands after it.
///
/// # Errors
/// A path named that is not a pulled instruction, or the room cannot be written.
pub(super) fn accept(p: &Project, named: &[String]) -> Result<Value, String> {
    let room = nightshift_infra::room::folder(p.site.workspace())
        .ok_or("the person has no Nightshift folder to keep a room in")?;
    let tracked = git_sharing::tracked(&p.repo)?;
    let now: BTreeMap<String, String> = instructions(p, &tracked)?
        .into_iter()
        .map(|(rel, _, rev)| (rel, rev))
        .collect();
    let mut accepted = nightshift_infra::room::accepted(&room)?;
    let wanted: Vec<String> = if named.is_empty() {
        now.keys().cloned().collect()
    } else {
        named.iter().map(|n| p.typed(n)).collect::<Result<_, _>>()?
    };
    for rel in wanted {
        let rev = now
            .get(&rel)
            .ok_or_else(|| INSTRUCTION.refusal(&rel, now.keys()))?;
        accepted.insert(rel, rev.clone());
    }
    nightshift_infra::room::record_accepted(&room, &accepted)?;
    state(p)
}

/// The first rules of a records folder, over what its ignore file says already: everything is private
/// but the kinds of record Git sees now, which `choices` then share.
fn first_rules(p: &Project, own: &str, seen: &BTreeSet<String>, choices: &mut Choices) -> String {
    for category in Category::ALL.into_iter().filter(|c| p.sees(*c, seen)) {
        choices.categories.entry(category).or_insert(Choice::Shared);
    }
    let gap = if own.is_empty() { "" } else { "\n" };
    format!("{}{gap}{own}", sharing::PRIVATE)
}

/// Writes the records' ignore rules, and what sharing needs besides; the tracked records those rules
/// keep out.
fn write_rules(p: &Project, ignore: &str, shares: bool) -> Result<Vec<String>, String> {
    let records = p.site.state().root();
    if p.repo.backup {
        return Err(format!(
            "{} keeps a repository of its own with no remote, a private backup the project's Git cannot see into; nothing was changed",
            records.display()
        ));
    }
    git_sharing::write_ignore(records, ignore)?;
    if shares {
        git_sharing::write_merges(records)?;
        git_sharing::shown_again(&p.repo)?;
    }
    Ok(git_sharing::tracked_ignored(&p.repo)?.into_iter().collect())
}

/// What setting `asked` would do, or did with `apply`, as the contract's `SharingChangeAnswer`.
///
/// # Errors
/// A target or choice that does not read, a state folder that keeps a private backup, or Git or the
/// ignore file that cannot be read or written.
pub(super) fn change(
    p: &Project,
    asked: &[(String, String)],
    apply: bool,
) -> Result<Value, String> {
    let (mut text, mut choices, before_block) = p.choices()?;
    let before = p.ignored_now()?;
    let first = !p.repo.has_rules() || git_sharing::is_open(&p.repo)?;
    if first {
        text = first_rules(p, &text, &before, &mut choices);
    }
    let records = p.site.records_name();
    for (target, choice) in asked {
        choices.set(p.site.below_records(target), choice, &records)?;
    }
    let targets = p.targets(&choices);
    let shares = targets.iter().any(|t| t.choice == Choice::Shared);
    let repo = if shares {
        p.repo.opened()
    } else {
        p.repo.clone()
    };
    let after_block = p.block(&repo, &text, &choices)?;
    let after_text = sharing::with_block(&text, &after_block);
    let after = p.ignored_in(&repo, &after_text)?;
    let tracked = git_sharing::tracked(&p.repo)?;
    let files = &p.tree.files;
    let sharing_now: Vec<&String> = files
        .iter()
        .filter(|f| hidden(&before, f) && !hidden(&after, f))
        .collect();
    let keeping: Vec<&String> = files
        .iter()
        .filter(|f| !hidden(&before, f) && hidden(&after, f))
        .collect();
    let still_tracked: Vec<&String> = keeping
        .iter()
        .copied()
        .filter(|f| tracked.contains(*f))
        .collect();
    let seen: Vec<&String> = files.iter().filter(|f| !hidden(&after, f)).collect();
    let sensitive: Vec<Value> = seen
        .iter()
        .filter_map(|f| {
            p.sensitive(f)
                .map(|k| json!({ "path": f, "kind": k.word() }))
        })
        .collect();
    let mut unshareable = p.wanted_by(&targets);
    unshareable.retain(|rel| hidden(&after, rel));
    let left_out = if unshareable.is_empty() {
        None
    } else {
        git_sharing::left_out_by(&p.repo)?
    };
    let named = shared_records::holding(&p.site, seen)?;
    let unexpected = if apply {
        write_rules(p, &after_text, shares)?
    } else {
        Vec::new()
    };
    Ok(json!({
        "managedBefore": before_block,
        "managedAfter": after_block,
        "sharing": sharing_now,
        "keeping": keeping,
        "stillTracked": still_tracked,
        "unexpected": unexpected,
        "unshareable": unshareable,
        "leftOutBy": left_out.map(|by| json!({ "file": by.file, "line": by.line })),
        "sensitive": sensitive,
        "naming": naming(&named),
        "applied": apply,
    }))
}

/// What writing the records `asked` names (files, or folders for all they hold) without this
/// computer's paths and conversation ids would do, or did with `apply`, as the contract's
/// `CleaningAnswer`. A record of a named folder that is not to be written again is left.
///
/// # Errors
/// A path named that is not a record, or one that is not to be written again; or a record that
/// cannot be read or written.
pub(super) fn clean(p: &Project, asked: &[String], apply: bool) -> Result<Value, String> {
    let mut files: BTreeSet<&String> = BTreeSet::new();
    let mut alone: BTreeSet<String> = BTreeSet::new();
    for raw in asked {
        let rel = p.typed(raw)?;
        let below = format!("{rel}/");
        let found = p
            .tree
            .files
            .iter()
            .filter(|f| **f == rel || f.starts_with(&below));
        let before = files.len();
        files.extend(found);
        if files.len() == before && !p.tree.files.contains(&rel) && !p.is_dir(&rel) {
            return Err(format!(
                "{rel} is not a file or folder in {}/",
                p.site.records_name()
            ));
        }
        alone.insert(rel);
    }
    let (left, cleaning): (Vec<Holding>, Vec<Holding>) = shared_records::holding(&p.site, files)?
        .into_iter()
        .partition(|f| f.fixed.is_some() && !alone.contains(&f.path));
    shared_records::check(&cleaning)?;
    if apply {
        let accepted = own_instructions(p)?;
        shared_records::clean(&p.site, &cleaning)?;
        keep_accepted(p, accepted)?;
    }
    Ok(json!({ "cleaning": naming(&cleaning), "left": naming(&left), "applied": apply }))
}

/// The shared instructions that stand at the revision the person accepted, and their room.
fn own_instructions(p: &Project) -> Result<Option<(PathBuf, Vec<String>)>, String> {
    let Some(room) = nightshift_infra::room::folder(p.site.workspace()) else {
        return Ok(None);
    };
    let accepted = nightshift_infra::room::accepted(&room)?;
    let own = instructions(p, &git_sharing::tracked(&p.repo)?)?
        .into_iter()
        .filter(|(rel, _, revision)| accepted.get(rel) == Some(revision))
        .map(|(rel, _, _)| rel)
        .collect();
    Ok(Some((room, own)))
}

/// Keep the person's acceptance of the instructions in `own`, which only they cleaned since.
fn keep_accepted(p: &Project, own: Option<(PathBuf, Vec<String>)>) -> Result<(), String> {
    let Some((room, own)) = own else {
        return Ok(());
    };
    let mut accepted = nightshift_infra::room::accepted(&room)?;
    let before = accepted.clone();
    for (rel, _, revision) in instructions(p, &git_sharing::tracked(&p.repo)?)? {
        if own.contains(&rel) {
            accepted.insert(rel, revision);
        }
    }
    if accepted == before {
        return Ok(());
    }
    nightshift_infra::room::record_accepted(&room, &accepted)
}

/// The lines `ns share` prints for a state.
fn print_state(v: &Value) {
    let list = |field: &str| v[field].as_array().cloned().unwrap_or_default();
    let s = |x: &Value| x.as_str().unwrap_or_default().to_owned();
    println!(
        "repository {}",
        v["repository"].as_str().unwrap_or("none: solo and offline")
    );
    println!("solo {}", v["solo"]);
    for c in list("categories") {
        println!("category {} {}", s(&c["category"]), s(&c["choice"]));
        for path in c["paths"].as_array().into_iter().flatten() {
            let own = if path["ownChoice"] == true {
                " own"
            } else {
                ""
            };
            println!(
                "path {} {}{own} {}",
                s(&path["choice"]),
                s(&path["git"]),
                s(&path["path"])
            );
        }
    }
    for l in list("unfollowable") {
        println!(
            "unfollowable {} {} -> {}",
            s(&l["why"]),
            s(&l["from"]),
            s(&l["to"])
        );
    }
    for r in list("reconstructable") {
        println!("reconstructable {}", s(&r));
    }
    for x in list("sensitive") {
        println!("sensitive {} {}", s(&x["kind"]), s(&x["path"]));
    }
    print_naming("names", &v["naming"]);
    for x in list("pulled") {
        let was = x["accepted"].as_str().unwrap_or("never");
        println!(
            "pulled {} {} accepted {was}",
            s(&x["path"]),
            s(&x["revision"])
        );
    }
}

/// One line for each record that names this computer: what it names, and why it is not one
/// `--clean` writes again.
fn print_naming(word: &str, records: &Value) {
    for x in records.as_array().into_iter().flatten() {
        let mut what = Vec::new();
        if x["paths"] == true {
            what.push("a path".to_owned());
        }
        match x["conversations"].as_u64().unwrap_or_default() {
            0 => {}
            1 => what.push("1 conversation".to_owned()),
            n => what.push(format!("{n} conversations")),
        }
        let fixed = x["fixed"]
            .as_str()
            .map_or_default(|why| format!(" ({why}, never cleaned)"));
        println!(
            "{word} {}: {}{fixed}",
            x["path"].as_str().unwrap_or_default(),
            what.join(" and ")
        );
    }
}

fn print_clean(v: &Value) {
    let applied = v["applied"] == true;
    print_naming(if applied { "cleaned" } else { "cleans" }, &v["cleaning"]);
    print_naming("leaves", &v["left"]);
    if applied {
        println!("applied paths and conversation ids of this computer were written out of these records; nothing was staged");
    } else {
        println!("preview nothing was changed: --apply writes these records");
    }
}

/// The lines `ns share --set` prints for a change of the block in `ignore_file`.
fn print_change(v: &Value, ignore_file: &str) {
    let list = |field: &str| -> Vec<String> {
        v[field]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_owned))
            .collect()
    };
    for l in list("managedBefore") {
        println!("before {l}");
    }
    for l in list("managedAfter") {
        println!("after {l}");
    }
    for (field, word) in [
        ("sharing", "shares"),
        ("keeping", "keeps"),
        ("stillTracked", "still-tracked"),
        ("unexpected", "unexpected"),
        ("unshareable", "unshareable"),
    ] {
        for path in list(field) {
            println!("{word} {path}");
        }
    }
    for x in v["sensitive"].as_array().into_iter().flatten() {
        println!(
            "sensitive {} {}",
            x["kind"].as_str().unwrap_or_default(),
            x["path"].as_str().unwrap_or_default()
        );
    }
    if let (Some(file), Some(line)) = (
        v["leftOutBy"]["file"].as_str(),
        v["leftOutBy"]["line"].as_str(),
    ) {
        println!("explain the line {line} in {file} leaves the whole storage location out of Git: once your choice is applied, take that line out to share these");
    }
    print_naming("names", &v["naming"]);
    if !list("stillTracked").is_empty() || !list("unexpected").is_empty() {
        println!("explain ignoring a tracked file does not withdraw it: Git keeps the copies already committed, and the file stays tracked until you untrack it yourself");
    }
    if v["applied"] == true {
        println!("applied {ignore_file}: only Nightshift's own lines changed; nothing was staged");
    } else {
        println!("preview nothing was changed: --apply writes Nightshift's block");
    }
}

/// What `ns share` was asked.
#[derive(Default)]
struct Asked {
    project: Option<PathBuf>,
    json: bool,
    set: Vec<(String, String)>,
    apply: bool,
    /// The paths `--accept` or `--clean` names, and which of them was asked.
    paths: Option<(PathsVerb, Vec<String>)>,
}

impl Asked {
    /// Why what was asked does not go together, when it does not.
    fn conflict(&self) -> Option<&'static str> {
        match &self.paths {
            Some((PathsVerb::Accept, _)) if !self.set.is_empty() || self.apply => {
                Some("--accept takes no --set or --apply")
            }
            Some((PathsVerb::Clean, _)) if !self.set.is_empty() => Some("--clean takes no --set"),
            Some((PathsVerb::Clean, paths)) if paths.is_empty() => {
                Some("--clean needs the files or folders to clean")
            }
            None if self.apply && self.set.is_empty() => {
                Some("--apply needs a --set or a --clean to carry out")
            }
            _ => None,
        }
    }
}

/// The two requests that take paths.
enum PathsVerb {
    Accept,
    Clean,
}

fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(fail("--project needs a value", 2));
                };
                asked.project = Some(v.into());
                i += 1;
            }
            "--json" => asked.json = true,
            "--apply" => asked.apply = true,
            "--accept" | "--clean" => {
                if asked.paths.is_some() {
                    return Err(fail("--accept and --clean are asked one at a time", 2));
                }
                let verb = if a == "--clean" {
                    PathsVerb::Clean
                } else {
                    PathsVerb::Accept
                };
                asked.paths = Some((verb, Vec::new()));
            }
            "--set" => {
                let Some((target, choice)) = args.get(i + 1).and_then(|v| v.split_once('=')) else {
                    return Err(fail(
                        "--set needs <category|path>=shared|personal|category",
                        2,
                    ));
                };
                asked.set.push((target.to_owned(), choice.to_owned()));
                i += 1;
            }
            "-h" | "--help" => {
                print!("{}", super::help(USAGE));
                return Err(2);
            }
            other if other.starts_with('-') => {
                return Err(fail(&format!("unknown argument: {other}"), 2))
            }
            path => match asked.paths.as_mut() {
                Some((_, paths)) => paths.push(path.to_owned()),
                None => return Err(fail(&format!("unknown argument: {path}"), 2)),
            },
        }
        i += 1;
    }
    match asked.conflict() {
        Some(why) => Err(fail(why, 2)),
        None => Ok(asked),
    }
}

/// Says of each path `set` names that the records folder holds nothing there: the choice waits for
/// it, and a category written wrong reads as such a path.
fn note_absent(p: &Project, set: &[(String, String)]) {
    for (target, _) in set.iter().filter(|(t, _)| Category::parse(t).is_none()) {
        let Ok(rel) = p.typed(target) else {
            continue;
        };
        if !p.tree.files.contains(&rel) && !p.is_dir(&rel) {
            super::note(&format!(
                "{}/ has no {rel} yet, so the choice waits for it; categories: {}",
                p.site.records_name(),
                Category::ALL.map(Category::word).join(", ")
            ));
        }
    }
}

/// `ns share [--project DIR] [--json] [--set <target>=<choice>]... [--apply] | --accept [PATH]... |
/// --clean PATH... [--apply]`.
/// Exit: 0 done · 1 refused · 2 usage.
pub fn run(args: &[String]) -> u8 {
    let asked = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let project = asked.project.clone().unwrap_or_else(super::default_project);
    let p = match Project::open(&project) {
        Ok(p) => p,
        Err(e) => return fail(&e, 1),
    };
    let answer = match &asked.paths {
        Some((PathsVerb::Accept, named)) => accept(&p, named),
        Some((PathsVerb::Clean, named)) => clean(&p, named, asked.apply),
        None if asked.set.is_empty() => state(&p),
        None => {
            note_absent(&p, &asked.set);
            change(&p, &asked.set, asked.apply)
        }
    };
    let v = match answer {
        Ok(v) => v,
        Err(e) => return fail(&e, 1),
    };
    match &asked.paths {
        _ if asked.json => println!("{v}"),
        Some((PathsVerb::Clean, _)) => print_clean(&v),
        None if !asked.set.is_empty() => {
            let ignore_file = p.site.state().root().join(git_sharing::IGNORE_FILE);
            print_change(&v, &super::shown(&p.site, &ignore_file));
        }
        _ => print_state(&v),
    }
    0
}
