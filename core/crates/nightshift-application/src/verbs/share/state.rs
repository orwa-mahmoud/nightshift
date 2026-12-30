//! What Git shares of the project's records now, category by category, and what a link in one leads to.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::app::records::has_extension;
use crate::checkout::project_disk::MEASURED as MEASURED_FILE;
use crate::filing::filed_shift::MORNING as MORNING_PREFIX;
use crate::filing::shift_folder::CLAIM;
use crate::host::conversation_size::AT_START as CONVERSATION_AT_START;
use crate::host::pulse::checks::STATE as CHECKS_DUE;
use crate::host::pulse::settings::TOLD as SETTINGS_TOLD;
use crate::host::usage::{CURSOR_TURN, ITEM_START, PAUSE_OPEN, TURNS as TURNS_FILE};
use crate::project::folder_move::JOURNAL_SUFFIX as MOVE_JOURNAL;
use crate::project::paths::tidy;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::receipt::computer_use::{
    COMPUTER as COMPUTER_FILE, READING as READING_FILE, SAMPLES as SAMPLES_FILE,
};
use crate::receipt::receipts_index::{
    DATABASE_FACTS, DATABASE_PICTURE, OWN_DATABASE_PICTURE, TIMELINE_FILE,
};
use crate::record::shared_records;
use crate::record::shared_records::{Fixed, Holding, Seeming};
use crate::record::sharing::{self as git_sharing, OwnCommits, Repo, Tree};
use nightshift_domain::catalog::{self, GENERAL};
use nightshift_domain::decision::file_id;
use nightshift_domain::layout::{
    agents_folder_at, layout_version, shift_name_ok, shift_tail, shifts_folder_at, RowKind,
    ACTIVE_FILE, HISTORY_INDEX_FILE, HISTORY_SUBJECTS_FOLDER, LEGACY_HISTORY_INDEX_FILE,
    MARKS_FILE, PAUSES_FILE, RESUMES_FILE, SEGMENTS_FILE,
};
use nightshift_domain::lifecycle::{FileClass, Lifecycle};
use nightshift_domain::list_files::{CONTRACT_FILE, ONE_FILE_LIST};
use nightshift_domain::naming::is_kept_original;
use nightshift_domain::sharing;
use nightshift_domain::sharing::{Category, Choice, Choices, Sensitive, Target};
use nightshift_domain::words::is_digits;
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
    /// Every layout key of this version, with its path and kind.
    paths: Vec<(String, String, RowKind)>,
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
        let site = Site::open(&workspace, None)
            .map_err(|e| e.to_string())?
            .of_project();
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
        let paths = current_paths(&site, version);
        Ok(Self {
            site,
            repo,
            tree,
            classes,
            version,
            paths,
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

    /// Whether `rel` is a page Nightshift draws from the records.
    fn drawn(&self, rel: &str) -> bool {
        if self.history_index(rel) {
            return true;
        }
        if let Some(key) = self.file_key(rel) {
            return page_key(&key, self.classes.get(&key));
        }
        self.archive_inner(rel)
            .is_some_and(|inner| self.drawn_as_shift(&inner))
    }

    /// The file key that names `rel`, when one does.
    fn file_key(&self, rel: &str) -> Option<String> {
        self.classes
            .keys()
            .filter_map(|key| self.pattern(key).map(|(pattern, dir)| (key, pattern, dir)))
            .filter(|(_, pattern, dir)| !dir && sharing::names(pattern, rel))
            .max_by_key(|(_, pattern, _)| pattern.split('/').count())
            .map(|(key, _, _)| key.clone())
    }

    /// The history index of the archive, current or the name an older archive kept.
    fn history_index(&self, rel: &str) -> bool {
        self.pattern(ARCHIVE).is_some_and(|(archive, _)| {
            rel == format!("{archive}/{HISTORY_INDEX_FILE}")
                || rel == format!("{archive}/{LEGACY_HISTORY_INDEX_FILE}")
        })
    }

    /// The path inside a filed shift's folder, when `rel` is one of its files.
    fn archive_inner(&self, rel: &str) -> Option<String> {
        let (archive, _) = self.pattern(ARCHIVE)?;
        let rest = rel.strip_prefix(&format!("{archive}/"))?;
        rest.split_once('/').map(|(_, inner)| inner.to_owned())
    }

    /// Whether `inner` of a filed shift is a page Nightshift draws in a live shift's folder.
    fn drawn_as_shift(&self, inner: &str) -> bool {
        self.paths.iter().any(|(key, pattern, kind)| {
            !matches!(kind, RowKind::Dir | RowKind::Group)
                && shift_tail(pattern) == Some(inner)
                && page_key(key, self.classes.get(key))
        })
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

/// Whether Git lets `rel` through, or already tracks it.
fn reaches(tracked: &BTreeSet<String>, ignored: &BTreeSet<String>, rel: &str) -> bool {
    tracked.contains(rel) || !hidden(ignored, rel)
}

/// Whether Git lets the folder `rel` through, or tracks a file in it.
fn reaches_dir(tracked: &BTreeSet<String>, ignored: &BTreeSet<String>, rel: &str) -> bool {
    let below = format!("{rel}/");
    tracked.iter().any(|t| t == rel || t.starts_with(&below)) || !hidden(ignored, rel)
}

/// Every layout key of `version`, with its path and kind.
fn current_paths(site: &Site, version: u32) -> Vec<(String, String, RowKind)> {
    let mut latest: BTreeMap<String, (u32, String, RowKind)> = BTreeMap::new();
    for row in site.table().rows() {
        if row.since <= version && row.kind.resolves() {
            latest
                .entry(row.key.clone())
                .and_modify(|held| {
                    if row.since >= held.0 {
                        *held = (
                            row.since,
                            row.path.trim_end_matches('/').to_owned(),
                            row.kind,
                        );
                    }
                })
                .or_insert((
                    row.since,
                    row.path.trim_end_matches('/').to_owned(),
                    row.kind,
                ));
        }
    }
    latest
        .into_iter()
        .map(|(key, (_, path, kind))| (key, path, kind))
        .collect()
}

/// What one listing needs to tell Nightshift's files from the person's, built once.
struct Listing {
    bags: Vec<(String, String)>,
    tails: Vec<(String, String, RowKind)>,
    tail_bags: Vec<(String, String)>,
    archive: Option<String>,
    filed: BTreeSet<String>,
    version: u32,
}

impl Listing {
    fn of(p: &Project) -> Self {
        let archive = p
            .paths
            .iter()
            .find(|(key, _, _)| key == ARCHIVE)
            .map(|(_, path, _)| path.clone());
        let bags = bags_of(&p.paths, archive.as_deref());
        let tails: Vec<(String, String, RowKind)> = p
            .paths
            .iter()
            .filter_map(|(key, path, kind)| {
                shift_tail(path).map(|tail| (key.clone(), tail.to_owned(), *kind))
            })
            .collect();
        let tail_bags = bags_of(&tails, None);
        let filed = filed_shifts(p, archive.as_deref());
        Self {
            bags,
            tails,
            tail_bags,
            archive,
            filed,
            version: p.version,
        }
    }

    /// Whether Nightshift writes the state path `rel`. A file in evidence, keep, characters, the
    /// provision baseline or the receipts repository cannot be told from an agent's, so it counts
    /// as Nightshift's.
    fn writes(&self, p: &Project, rel: &str) -> bool {
        if p.paths
            .iter()
            .any(|(_, pattern, _)| sharing::names(pattern, rel) || sharing::leads_to(rel, pattern))
        {
            return true;
        }
        if shift_parts(rel, self.version)
            .is_some_and(|(_, inner)| inner == CLAIM || agent_inner(inner, self.version))
        {
            return true;
        }
        self.archive_writes(p, rel) || bag_holds(&self.bags, rel)
    }

    /// Whether `rel` is in the archive and Nightshift wrote it: the history, a filed shift's
    /// folder, or a path that folder keeps as a live shift does.
    fn archive_writes(&self, p: &Project, rel: &str) -> bool {
        let Some(archive) = &self.archive else {
            return false;
        };
        if p.history_index(rel) {
            return true;
        }
        if let Some(history) = rel
            .strip_prefix(archive)
            .and_then(|rest| rest.strip_prefix('/'))
            .and_then(|rest| rest.strip_prefix(HISTORY_SUBJECTS_FOLDER))
        {
            if history.is_empty() || history.starts_with('/') {
                return true;
            }
        }
        let Some(rest) = rel
            .strip_prefix(archive)
            .and_then(|rest| rest.strip_prefix('/'))
        else {
            return false;
        };
        let (name, inner) = rest.split_once('/').unwrap_or((rest, ""));
        if !self.filed.contains(&format!("{archive}/{name}")) {
            return false;
        }
        inner.is_empty() || self.shift_writes(inner)
    }

    /// Whether `inner` of a filed shift is a path Nightshift writes in a live shift's folder.
    fn shift_writes(&self, inner: &str) -> bool {
        if inner == CLAIM || agent_inner(inner, self.version) {
            return true;
        }
        if self
            .tails
            .iter()
            .any(|(_, tail, _)| sharing::names(tail, inner) || sharing::leads_to(inner, tail))
        {
            return true;
        }
        bag_holds(&self.tail_bags, inner)
    }
}

/// Folders the layout keeps its own files in, other than `skip`.
fn bags_of(paths: &[(String, String, RowKind)], skip: Option<&str>) -> Vec<(String, String)> {
    let names: Vec<&str> = paths.iter().map(|(_, path, _)| path.as_str()).collect();
    paths
        .iter()
        .filter(|(_, path, kind)| {
            *kind == RowKind::Dir
                && skip != Some(path.as_str())
                && is_bag(path, names.iter().copied())
        })
        .map(|(key, path, _)| (key.clone(), path.clone()))
        .collect()
}

/// Whether `pattern` is a folder the layout keeps its own files in, rather than one that holds
/// only named keys.
fn is_bag<'a>(pattern: &str, paths: impl Iterator<Item = &'a str>) -> bool {
    let depth = pattern.split('/').count();
    !paths.into_iter().any(|other| {
        other.split('/').count() > depth
            && sharing::covers(pattern, other)
            && other
                .split('/')
                .nth(depth)
                .is_some_and(|part| part.contains('*'))
    })
}

/// The filed shift folders under `archive`: those that hold the id, the contract or the list of
/// an earlier layout.
fn filed_shifts(p: &Project, archive: Option<&str>) -> BTreeSet<String> {
    let Some(archive) = archive else {
        return BTreeSet::new();
    };
    let mut filed = BTreeSet::new();
    for file in &p.tree.files {
        let Some(rest) = file
            .strip_prefix(archive)
            .and_then(|rest| rest.strip_prefix('/'))
        else {
            continue;
        };
        let Some((name, inner)) = rest.split_once('/') else {
            continue;
        };
        if inner == CLAIM || inner == CONTRACT_FILE || inner == ONE_FILE_LIST {
            filed.insert(format!("{archive}/{name}"));
        }
    }
    filed
}

/// The shift folder and the path inside it, when `rel` is in a live shift.
fn shift_parts(rel: &str, version: u32) -> Option<(&str, &str)> {
    let rest = rel
        .strip_prefix(shifts_folder_at(version))?
        .strip_prefix('/')?;
    let (shift, inner) = rest.split_once('/').unwrap_or((rest, ""));
    shift_name_ok(shift).then_some((shift, inner))
}

/// Whether `inner` is an agent's folder of a shift, or something in it.
fn agent_inner(inner: &str, version: u32) -> bool {
    let agents = agents_folder_at(version);
    inner == agents
        || inner
            .strip_prefix(agents)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether a bag holds `rel` as a file Nightshift writes.
fn bag_holds(bags: &[(String, String)], rel: &str) -> bool {
    bags.iter()
        .filter(|(_, pattern)| sharing::inside(pattern, rel).is_some())
        .max_by_key(|(_, pattern)| pattern.split('/').count())
        .and_then(|(key, pattern)| sharing::inside(pattern, rel).map(|rest| holds(key, rest)))
        .unwrap_or(false)
}

/// Whether the path `rest` inside the bag of `key` is one Nightshift writes.
/// Evidence, keep, characters, the provision baseline and the receipts repository hold files an
/// agent's cannot be told from the person's, so every file in those folders counts as Nightshift's.
fn holds(key: &str, rest: &str) -> bool {
    let (name, nested) = rest
        .split_once('/')
        .map_or((rest, false), |(name, _)| (name, true));
    match key {
        "receipts" => receipts_hold(rest),
        "shift-items" | "plan-items" => !nested && item_file(name),
        "parked" | "project-decisions" | "decisions" | "plan-threads" | "shift-threads"
        | "snags" | "project-snags" | "drafts" | "shift-drafts" | "schedules" => {
            !nested && named_record(name)
        }
        "plan-records" => !nested && has_extension(name, "md"),
        "settings" => !nested && settings_file(name),
        "events" | "workspace-events" | "roster" => !nested && stream_file(name),
        "support" => !nested && support_bundle(name),
        "schedule-starts" => schedule_start(rest),
        "usage" | "usage-shift" => !nested && usage_file(name),
        "computer-use" => !nested && computer_use_file(name),
        "helpers" => !nested && helper_file(name),
        "project-disk" => project_disk_hold(rest),
        "item-sessions" => !nested && item_session(name),
        "open-calls" => !nested && call_file(name),
        "resources" => !nested && resource_file(name),
        "repository-worktrees" | "session-worktrees" => {
            !nested && nightshift_domain::repositories::is_name(name)
        }
        "owner-requests" => owner_request(rest),
        "sign-asks" => sign_ask(rest),
        "moves" => !nested && move_file(name),
        "starting" => starting_hold(rest),
        "lock" | "lease-lock" | "worktree-cleanup" => !nested && lock_file(name),
        key if catalog_key(key) => catalog_hold(rest),
        "evidence" | "keep" | "characters" | "provision-baseline" | "receipts-repo" => true,
        _ => false,
    }
}

/// Whether `rest` of a receipts folder is a receipt, a page Nightshift writes there, a receipt's
/// folder, or a file in that folder that Nightshift writes or that cannot be told from evidence.
fn receipts_hold(rest: &str) -> bool {
    let Some((name, inner)) = rest.split_once('/') else {
        return receipt_page(rest) || receipt_file(rest) || receipt_stem(rest);
    };
    receipt_stem(name) && receipt_nested(inner)
}

/// A file in an item's receipt folder: the database facts, the pictures, or an image or JSON
/// file of the kind evidence keeps, which cannot be told from the agent's.
fn receipt_nested(inner: &str) -> bool {
    let name = inner.rsplit('/').next().unwrap_or(inner);
    name == DATABASE_FACTS
        || name == DATABASE_PICTURE
        || name == OWN_DATABASE_PICTURE
        || matches!(nightshift_domain::evidence::type_of(name), "image" | "json")
}

/// A page or drawn file Nightshift writes in a receipts folder, beside the layout's own keys.
fn receipt_page(name: &str) -> bool {
    name == TIMELINE_FILE
        || name == DATABASE_PICTURE
        || name == OWN_DATABASE_PICTURE
        || (name.starts_with(MORNING_PREFIX) && has_extension(name, "md"))
        || name.starts_with(SIDECAR_PREFIX)
        || is_kept_original(name)
}

/// A receipt file: `…-<id>.md`, the id alone, or a name an earlier layout gave it.
fn receipt_file(name: &str) -> bool {
    name.strip_suffix(".md")
        .is_some_and(|stem| named_record(name) || legacy_receipt(stem))
}

/// An item's file, named as a receipt is.
fn item_file(name: &str) -> bool {
    receipt_file(name) || is_kept_original(name)
}

/// Whether `name` is a receipt's folder, named as the receipt beside it.
fn receipt_stem(name: &str) -> bool {
    named_record(name) || legacy_receipt(name)
}

/// A record whose file ends in `-<id>.md`, or is the id alone.
fn named_record(name: &str) -> bool {
    file_id(name).is_some()
}

/// A receipt an earlier layout named by its number, `NN.md` or `NN-slug.md`.
fn legacy_receipt(stem: &str) -> bool {
    let head = stem.split_once('-').map_or(stem, |(head, _)| head);
    is_digits(head)
}

/// A member's settings file, `settings/<name>.json`.
fn settings_file(name: &str) -> bool {
    name.strip_suffix(".json").is_some_and(|stem| {
        !stem.is_empty()
            && stem
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

/// Whether `key` is a catalog of Markdown entries.
fn catalog_key(key: &str) -> bool {
    key.starts_with("catalog-")
        || matches!(key, "evidence-kinds" | "gates-stacks" | "edge-case-packs")
}

/// Whether `rest` of a catalog is an entry, a group folder or a folder's own files.
fn catalog_hold(rest: &str) -> bool {
    let mut parts: Vec<&str> = rest.split('/').collect();
    let Some(last) = parts.pop() else {
        return false;
    };
    if !parts.iter().copied().all(catalog::segment_valid) {
        return false;
    }
    last.strip_suffix(".md").map_or_else(
        || catalog::segment_valid(last),
        |stem| catalog::segment_valid(stem) || catalog::is_group_name(stem) || stem == GENERAL,
    )
}

/// A writer's event or roster stream, `<writer>.jsonl`.
fn stream_file(name: &str) -> bool {
    has_extension(name, "jsonl")
}

/// A support bundle, named by the UTC stamp `ns export-support` writes.
fn support_bundle(name: &str) -> bool {
    name.strip_suffix(".txt").is_some_and(|stamp| {
        let b = stamp.as_bytes();
        b.len() == STAMP_LEN
            && b[STAMP_T] == b'T'
            && b[STAMP_LEN - 1] == b'Z'
            && b.iter()
                .enumerate()
                .all(|(i, c)| i == STAMP_T || i == STAMP_LEN - 1 || c.is_ascii_digit())
    })
}

/// A schedule's starts folder, or one start `…/<schedule-id>/<start-id>.md`.
fn schedule_start(rest: &str) -> bool {
    match rest.split_once('/') {
        None => nightshift_domain::schedule::id_ok(rest),
        Some((schedule, file)) => {
            nightshift_domain::schedule::id_ok(schedule)
                && file
                    .strip_suffix(".md")
                    .is_some_and(nightshift_domain::schedule::id_ok)
        }
    }
}

/// A file Nightshift writes in a usage folder.
fn usage_file(name: &str) -> bool {
    matches!(
        name,
        SEGMENTS_FILE
            | MARKS_FILE
            | ACTIVE_FILE
            | PAUSES_FILE
            | RESUMES_FILE
            | ITEM_START
            | SETTINGS_TOLD
            | TURNS_FILE
            | CURSOR_TURN
            | PAUSE_OPEN
            | CONVERSATION_AT_START
            | CHECKS_DUE
    )
}

/// The record of one agent that was noticed: its key, letters, digits and dashes.
fn helper_file(name: &str) -> bool {
    name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A file of the computer-use record.
fn computer_use_file(name: &str) -> bool {
    matches!(
        name,
        SAMPLES_FILE | READING_FILE | COMPUTER_FILE | RECORD_LOCK
    )
}

/// The project-disk figure, its lock, or a worktree record no shift claimed.
fn project_disk_hold(rest: &str) -> bool {
    match rest.split_once('/') {
        None => matches!(rest, MEASURED_FILE | RECORD_LOCK),
        Some((folder, name)) => {
            folder == UNCLAIMED_WORKTREES
                && !name.contains('/')
                && nightshift_domain::repositories::is_name(name)
        }
    }
}

/// An item's session ledger, or the journal beside it.
fn item_session(name: &str) -> bool {
    name.strip_suffix(".pending")
        .unwrap_or(name)
        .strip_suffix(".tsv")
        .is_some_and(receipt_file)
}

/// A tool call's file: the host's id with other characters taken out, or `call-<n>`.
fn call_file(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// A worktree's resource record, or the list of what its preparation made.
fn resource_file(name: &str) -> bool {
    let base = name.strip_suffix(".list").unwrap_or(name);
    base == ONLY_WORKTREE || nightshift_domain::repositories::is_name(base)
}

/// An owner request, a pass, or the folder's lock.
fn owner_request(rest: &str) -> bool {
    match rest.split_once('/') {
        None => rest == REQUEST_LOCK || owner_request_file(rest),
        Some((lock, inner)) => lock == REQUEST_LOCK && !inner.contains('/') && lock_file(inner),
    }
}

/// The lock and the shown, pass and used files of the signing asks.
fn sign_ask(rest: &str) -> bool {
    match rest.split_once('/') {
        None => rest == SIGN_ASK_LOCK || sign_ask_file(rest),
        Some(_) => false,
    }
}

/// `shown-<digest>.json`, `pass-<digest>.json` or `used-<digest>.json`.
fn sign_ask_file(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".json") else {
        return false;
    };
    let digest = stem
        .strip_prefix("shown-")
        .or_else(|| stem.strip_prefix("pass-"))
        .or_else(|| stem.strip_prefix("used-"));
    digest.is_some_and(|d| d.len() == REQUEST_DIGEST && d.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// `conversation-<digest>.json` or `pass-<digest>.json`.
fn owner_request_file(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".json") else {
        return false;
    };
    let digest = stem
        .strip_prefix("conversation-")
        .or_else(|| stem.strip_prefix("pass-"));
    digest.is_some_and(|d| d.len() == REQUEST_DIGEST && d.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A move's journal, or the note of a records-folder move under way.
fn move_file(name: &str) -> bool {
    name == RECORDS_MOVE || name.ends_with(MOVE_JOURNAL)
}

/// A Start's lock folder, or the process id in it. A file at the top of the folder is the person's.
fn starting_hold(rest: &str) -> bool {
    match rest.split_once('/') {
        None => shift_name_ok(rest) && !rest.contains('.'),
        Some((_, file)) => file == LOCK_PID,
    }
}

/// A lock folder's holder.
fn lock_file(name: &str) -> bool {
    matches!(name, LOCK_PID | LOCK_START)
}

/// How a receipt's usage sidecar opens.
const SIDECAR_PREFIX: &str = "x-";
/// A UTC stamp as a support bundle's file name holds it, `20261212T093755Z`.
const STAMP_LEN: usize = 16;
/// Where that stamp puts `T`.
const STAMP_T: usize = 8;
/// The lock of whoever writes a computer-use or project-disk record.
const RECORD_LOCK: &str = ".lock";
/// Worktree records no shift claimed, beside the project's disk figure.
const UNCLAIMED_WORKTREES: &str = "worktrees";
/// The resource record of a project with one worktree.
const ONLY_WORKTREE: &str = "worktree";
/// The lock of the owner-requests folder.
const REQUEST_LOCK: &str = "lock";
/// The lock of the sign-asks folder.
const SIGN_ASK_LOCK: &str = ".lock";
/// How many hex digits of a digest an owner-request file names.
const REQUEST_DIGEST: usize = 32;
/// The note of a records-folder move under way.
const RECORDS_MOVE: &str = "records-folder";
/// The file that holds a lock holder's process id.
const LOCK_PID: &str = "pid";
/// The file that holds when a lock holder's process started.
const LOCK_START: &str = "start";

/// The rebuilt pages whose layout lifecycle is not derived.
const PARKING_LOT: &str = "parking-lot";
const SNAG_LOG: &str = "snag-log";
const PROJECT_SNAG_LOG: &str = "project-snag-log";
const DRAFTING_TABLE: &str = "drafting-table";

/// Whether the layout key `key` is a page Nightshift draws.
fn page_key(key: &str, class: Option<&FileClass>) -> bool {
    class.is_some_and(|c| c.lifecycle == Lifecycle::Derived)
        || matches!(
            key,
            PARKING_LOT | SNAG_LOG | PROJECT_SNAG_LOG | DRAFTING_TABLE
        )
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
        .filter(|f| reaches(&tracked, &ignored, f))
        .collect();
    let (unfollowable, reconstructable) = links(p, &visible, &ignored)?;
    let own = own_files(p, &tracked, &ignored);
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
        "own": own,
        "sensitive": sensitive,
        "naming": naming(&shared_records::holding(&p.site, visible.iter().copied())?),
        "secrets": secrets(&shared_records::seeming(&p.site, visible.iter().copied())?),
        "secretProblem": shared_records::secret_problem(&p.site),
        "pulled": pulled(p, &tracked)?,
    }))
}

/// The files and folders the person put in the records folder that Git shares, of every kind
/// and place. A file in evidence, keep, characters, the provision baseline or the receipts
/// repository, and a screenshot or JSON file in an item's receipt folder, cannot be told from
/// the agent's, so they are not listed.
fn own_files(p: &Project, tracked: &BTreeSet<String>, ignored: &BTreeSet<String>) -> Vec<String> {
    let listing = Listing::of(p);
    let mut own: Vec<String> = p
        .tree
        .files
        .iter()
        .filter(|rel| reaches(tracked, ignored, rel) && !listing.writes(p, rel))
        .cloned()
        .chain(
            p.tree
                .dirs
                .iter()
                .filter(|rel| reaches_dir(tracked, ignored, rel) && !listing.writes(p, rel))
                .cloned(),
        )
        .collect();
    own.sort();
    own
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

/// The records whose text seems to hold a password, key or token, as the contract's
/// `SecretRecord`s. The finds name the kind and the line, never the value.
pub(super) fn secrets(files: &[Seeming]) -> Vec<Value> {
    files
        .iter()
        .map(|f| {
            json!({
                "path": f.path,
                "finds": f.finds.iter().map(|one| json!({ "kind": one.kind, "line": one.line })).collect::<Vec<_>>(),
                "fixed": f.fixed.map(Fixed::word),
            })
        })
        .collect()
}

/// The links in the shared Markdown records others cannot follow, and the pages Nightshift draws
/// whose every link resolves inside the shared tree.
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
        .filter(|r| !broken.contains(r) && p.drawn(r))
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
