//! Catalog folders and their entries: the ready-made ones, the person's own and the folders they
//! named, which every project reads, then the folders the project's rules name and the project's
//! own, the later one winning for a key. Every folder is read as the
//! same tree: an entry's key is its path below the folder, and a folder may name its group.

pub mod copies;
pub mod for_all;
mod placement;
mod reading;
mod ready_made;
mod scopes;

use crate::project::paths::home_text;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog::{self as cat, Catalog};
use nightshift_domain::fits;

use crate::project::site::Site;
use crate::rules::rules_loader::{load_read_only, NoNotice, Strictness};
use reading::{held, merged, UNREADABLE};

pub(crate) use placement::blocked;
pub use placement::{placements, Placement};
pub use reading::keys_held;
pub use ready_made::{share, share_or_say};
pub use scopes::{hidden, hidden_in, hides, order_in, scope_dir, Scope, HIDDEN_FILE, ORDER_FILE};

/// The catalog registry the plugin ships.
const REGISTRY: &str = include_str!("../../../../../plugins/nightshift/lib/catalogs.tsv");

/// The catalog called `name`.
#[must_use]
pub fn row(name: &str) -> Option<Catalog> {
    cat::registry(REGISTRY).into_iter().find(|c| c.name == name)
}

/// Every catalog name, in registry order.
#[must_use]
pub fn names() -> Vec<String> {
    cat::registry(REGISTRY)
        .into_iter()
        .map(|c| c.name)
        .collect()
}

/// That no catalog is named `said`, and the ones there are.
#[must_use]
pub fn no_catalog(said: &str) -> String {
    fits::CATALOG.refusal(said, names())
}

/// Where a configured path leads: from the home folder after a tilde, as it is when it is whole, and
/// else as the project reads the paths it keeps.
#[must_use]
pub fn resolve(site: Option<&Site>, path: &str) -> PathBuf {
    match path {
        "" => PathBuf::new(),
        "~" => home_text().into(),
        p if p.starts_with("~/") => format!("{}/{}", home_text(), &p[2..]).into(),
        p if nightshift_domain::path_text::is_absolute(p) => p.into(),
        p => site.map_or_else(|| p.into(), |site| site.stored_path(p)),
    }
}

fn rules_value(site: &Site, dotted: &str) -> String {
    let (group, field) = dotted.split_once('.').unwrap_or((dotted, ""));
    if !site.path("rules").is_some_and(|r| r.holds_file()) {
        return String::new();
    }
    load_read_only(site, Strictness::Lenient, &NoNotice)
        .ok()
        .and_then(|r| r.get_in(group, field))
        .unwrap_or_default()
}

/// The owner's value for a catalog's `paths` or `template`, and the key that holds it:
/// `catalogs.<name>.<field>`, else the legacy key the registry names. It writes nothing, so a
/// preview that places catalog entries changes no file.
#[must_use]
pub fn setting(site: Option<&Site>, name: &str, field: &str) -> Option<(String, String)> {
    let site = site?;
    let c = row(name)?;
    let empty = |v: &str| matches!(v, "" | "null" | "[]");
    let v = crate::rules::prefs::pref_read_only(site, "catalogs", &format!("{name}.{field}"));
    if !empty(&v) {
        return Some((format!("catalogs.{name}.{field}"), v));
    }
    let legacy = if field == "paths" {
        c.legacy_paths
    } else {
        c.legacy_template
    };
    if legacy.is_empty() {
        return None;
    }
    let v = rules_value(site, &legacy);
    (!matches!(v.as_str(), "" | "null" | "[]")).then_some((legacy, v))
}

/// The rule that holds a catalog's `paths` or `template` for a project: the one in force, else the one
/// a first value is written to.
#[must_use]
pub fn setting_name(site: Option<&Site>, name: &str, field: &str) -> String {
    setting(site, name, field).map_or_else(|| format!("catalogs.{name}.{field}"), |(key, _)| key)
}

/// The template in force for a catalog: the project's, else the person's for every project, else the
/// ready-made one.
#[must_use]
pub fn template(plugin: &Path, site: Option<&Site>, name: &str) -> Option<PathBuf> {
    let c = row(name)?;
    if let Some((_, v)) = setting(site, name, "template") {
        return Some(resolve(site, &v));
    }
    Some(match for_all::read_or_say("ns catalog", name).template {
        Some(file) => resolve(None, &file),
        None => ready_made::template(plugin, &c),
    })
}

/// One folder a catalog reads: the folder, its label, whether its entries are checked, whether a
/// missing folder is reported, whether it is the owner's own folder in the project or the
/// user folder, which a migration may sort, and who reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub dir: PathBuf,
    pub label: String,
    pub check: bool,
    pub report: bool,
    pub owned: bool,
    pub readers: Readers,
}

/// Who reads a [`Source`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readers {
    /// Every project of the person.
    EveryProject,
    /// The project that holds it or names it, alone.
    OneProject,
}

/// How the folder of a [`Source`] stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Its entries can be read.
    Readable,
    /// Nothing is there.
    Missing,
    /// It is not a folder, or it cannot be opened.
    Unreadable,
}

impl Standing {
    /// Its name, as a report and the app's contract spell it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Readable => "readable",
            Self::Missing => "missing",
            Self::Unreadable => "unreadable",
        }
    }
}

impl Source {
    /// How its folder stands now.
    #[must_use]
    pub fn standing(&self) -> Standing {
        if !self.dir.is_there() {
            Standing::Missing
        } else if !self.dir.holds_folder() || fs::read_dir(&self.dir).is_err() {
            Standing::Unreadable
        } else {
            Standing::Readable
        }
    }
}

fn strings(json: &str) -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.as_array()?
        .iter()
        .map(|e| e.as_str().map(str::to_owned))
        .collect()
}

/// The folders a catalog reads, lowest precedence first; a configured list that cannot be read is
/// reported under `prefix`.
#[must_use]
pub fn sources(prefix: &str, plugin: &Path, site: Option<&Site>, name: &str) -> Vec<Source> {
    let Some(c) = row(name) else {
        return Vec::new();
    };
    let mut out = vec![Source {
        dir: ready_made::entries(plugin, &c),
        label: "plugin".into(),
        check: false,
        report: false,
        owned: false,
        readers: Readers::EveryProject,
    }];
    if let Some(user) = crate::project::paths::user_folder() {
        if !c.legacy_user.is_empty() {
            out.push(Source {
                dir: user.join(&c.legacy_user),
                label: "user".into(),
                check: true,
                report: false,
                owned: true,
                readers: Readers::EveryProject,
            });
        }
        out.push(Source {
            dir: user.join("catalogs").join(name),
            label: "user".into(),
            check: true,
            report: false,
            owned: true,
            readers: Readers::EveryProject,
        });
    }
    let named = |site: Option<&Site>, folder: &str| Source {
        dir: resolve(site, folder),
        label: folder.to_owned(),
        check: true,
        report: true,
        owned: false,
        readers: if site.is_none() {
            Readers::EveryProject
        } else {
            Readers::OneProject
        },
    };
    let shared = for_all::read_or_say(prefix, name).paths;
    out.extend(shared.iter().rev().map(|folder| named(None, folder)));
    if let Some((key, raw)) = setting(site, name, "paths") {
        match strings(&raw) {
            Some(list) => {
                for one in list.iter().rev().filter(|o| !o.trim().is_empty()) {
                    let own = named(site, one);
                    // A folder both name is the project's, where the project put it.
                    out.retain(|s| !(s.report && s.dir == own.dir));
                    out.push(own);
                }
            }
            None => eprintln!("{prefix}: {key} could not be read"),
        }
    }
    let Some(site) = site else { return out };
    if !c.legacy_project.is_empty() {
        if let Some(dir) = site.path(&c.legacy_project) {
            out.push(Source {
                dir,
                label: "project".into(),
                check: true,
                report: false,
                owned: true,
                readers: Readers::OneProject,
            });
        }
    }
    if let Some(dir) = site.path(&format!("catalog-{name}")) {
        out.push(Source {
            dir,
            label: "project".into(),
            check: true,
            report: false,
            owned: true,
            readers: Readers::OneProject,
        });
    }
    out
}

/// The folders the rules name for the catalog `name` whose entries cannot be read, a sentence each.
#[must_use]
pub fn closed_folders(site: &Site, name: &str) -> Vec<String> {
    sources("", Path::new(""), Some(site), name)
        .iter()
        .filter(|source| source.report && source.readers == Readers::OneProject)
        .filter_map(|source| {
            let why = match source.standing() {
                Standing::Readable => return None,
                Standing::Missing => "is not there",
                Standing::Unreadable => "is not a folder that can be opened",
            };
            Some(format!("{} {why}, so it adds no entries", source.label))
        })
        .collect()
}

/// One indexed entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub title: String,
    pub description: String,
    pub source: String,
    pub replaced: String,
    pub file: PathBuf,
}

/// One folder of a catalog's tree: its key, the title and description its `README.md` gives it
/// (the folder's name without one), and the source that names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub key: String,
    pub title: String,
    pub description: String,
    pub source: String,
}

/// A catalog as one tree: every entry once, in the catalog's order, and every folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tree {
    pub entries: Vec<Entry>,
    pub groups: Vec<Group>,
}

/// Something a catalog's folders get wrong: a configured folder that is not there, a name the
/// tree cannot use, or what an entry's text fails its catalog's rule on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The file or folder it is about; `None` for a configured folder named by its setting.
    pub file: Option<PathBuf>,
    /// The entry's key and its source's label, when the problem is in an entry's own text.
    pub entry: Option<(String, String)>,
    /// The line of the file, counted from 1, when the problem is on one.
    pub line: Option<usize>,
    pub text: String,
}

impl Problem {
    fn about(path: &Path, text: impl Into<String>) -> Self {
        Self {
            file: Some(path.to_path_buf()),
            entry: None,
            line: None,
            text: text.into(),
        }
    }

    fn folder(text: String) -> Self {
        Self {
            file: None,
            entry: None,
            line: None,
            text,
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.file {
            Some(file) => write!(f, "{}: {}", file.display(), self.text),
            None => f.write_str(&self.text),
        }
    }
}

/// Everything a catalog's folders hold, for a page that shows and shapes them: the folders read,
/// the whole tree with hidden entries still in it, the hidden lists, which sources hold each
/// folder, and what the folders get wrong.
#[derive(Debug, Clone, Default)]
pub struct Survey {
    pub sources: Vec<Source>,
    pub tree: Tree,
    pub hidden_team: Vec<String>,
    pub hidden_person: Vec<String>,
    /// Each folder's key with the labels of the sources that hold it.
    pub folders: Vec<(String, Vec<String>)>,
    pub problems: Vec<Problem>,
}

impl Survey {
    /// The source the entry `e` of the tree comes from.
    #[must_use]
    pub fn source_of(&self, e: &Entry) -> Option<&Source> {
        self.sources
            .iter()
            .rev()
            .find(|s| s.label == e.source && e.file.starts_with(&s.dir))
    }

    /// Whether the entry `e` comes from a folder of the project: its own, or one its rules name.
    #[must_use]
    pub fn is_projects(&self, e: &Entry) -> bool {
        self.source_of(e)
            .is_some_and(|s| s.readers == Readers::OneProject)
    }

    /// Whether the entry `e` is the person's own for every project.
    #[must_use]
    pub fn is_persons(&self, e: &Entry) -> bool {
        self.source_of(e)
            .is_some_and(|s| s.readers == Readers::EveryProject && s.check)
    }
}

/// The catalog as its folders hold it. Reads only.
#[must_use]
pub fn survey(plugin: &Path, site: Option<&Site>, name: &str) -> Survey {
    let Some(c) = row(name) else {
        return Survey::default();
    };
    let sources = sources("ns catalog", plugin, site, name);
    let mut problems = Vec::new();
    let held = held(&sources, &c.rule, &mut |p| problems.push(p));
    let mut folders: Vec<(String, Vec<String>)> = Vec::new();
    for (s, h) in sources.iter().zip(&held) {
        for (key, _) in &h.groups {
            match folders.iter_mut().find(|f| f.0 == *key) {
                Some(f) if !f.1.contains(&s.label) => f.1.push(s.label.clone()),
                Some(_) => {}
                None => folders.push((key.clone(), vec![s.label.clone()])),
            }
        }
    }
    let tree = merged(&sources, &held, &c);
    let (hidden_team, hidden_person) = hidden(site, name);
    Survey {
        sources,
        tree,
        hidden_team,
        hidden_person,
        folders,
        problems,
    }
}

/// That the catalog `name` holds no entry `key`, and those of `keys`, the ones it offers.
#[must_use]
pub fn none_named(name: &str, key: &str, keys: impl IntoIterator<Item = String>) -> String {
    format!("in the {name} catalog {}", fits::ENTRY.refusal(key, keys))
}

/// That the catalog `name` holds no entry `key` for `site`, and the ones it offers there.
#[must_use]
pub fn no_entry(plugin: &Path, site: Option<&Site>, name: &str, key: &str) -> String {
    let held = survey(plugin, site, name);
    let offered = held
        .tree
        .entries
        .into_iter()
        .map(|e| e.key)
        .filter(|k| !hides(&held.hidden_team, k) && !hides(&held.hidden_person, k));
    none_named(name, key, offered)
}

/// The file of the entry in force at `key` of the catalog `name` for `site`; `None` when no
/// plugin copy is installed or the catalog holds no such entry.
#[must_use]
pub fn entry_in_force(site: &Site, name: &str, key: &str) -> Option<PathBuf> {
    let root = crate::installed::plugin::root()?;
    survey(&root, Some(site), name)
        .tree
        .entries
        .into_iter()
        .find(|entry| entry.key == key)
        .map(|entry| entry.file)
}

/// The catalog of plan item templates.
pub const PLAN_ITEMS: &str = "plan-items";

/// The key of the plan item template in use, the one a new plan is offered first; the owner's own
/// entry at that key replaces the shipped one.
pub const PLAN_ITEM_IN_USE: &str = "recommended";

/// The catalog of plan contracts.
pub const PLAN_CONTRACTS: &str = "plan-contracts";

/// The key of the plan contract in use, the one a new plan is offered first; the owner's own entry
/// at that key replaces the shipped one.
pub const PLAN_CONTRACT_IN_USE: &str = "recommended";

/// The catalog as one tree, without the entries hidden for the team or for the person. Problems
/// with an entry, a missing configured folder or a malformed name are reported on stderr under
/// `prefix`.
#[must_use]
pub fn tree(prefix: &str, plugin: &Path, site: Option<&Site>, name: &str) -> Tree {
    let Some(c) = row(name) else {
        return Tree::default();
    };
    let sources = sources(prefix, plugin, site, name);
    let held = held(&sources, &c.rule, &mut |problem| {
        eprintln!("{prefix}: {problem}");
    });
    let mut tree = merged(&sources, &held, &c);
    let (team, person) = hidden(site, name);
    tree.entries
        .retain(|e| !hides(&team, &e.key) && !hides(&person, &e.key));
    tree
}

/// Every entry once, in the catalog's order: [`tree`]'s entries.
#[must_use]
pub fn index(prefix: &str, plugin: &Path, site: Option<&Site>, name: &str) -> Vec<Entry> {
    tree(prefix, plugin, site, name).entries
}

/// How far a lookup reaches for a key the catalog does not hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// The key itself, or the one key whose last segments spell it.
    Named,
    /// As `Named`, then the nearest entry above it in the tree.
    Nearest,
}

/// The entry in force for `key`.
///
/// # Errors
/// The catalog holds no such entry (an empty list), or several whose keys end with `key` (their
/// keys).
pub fn lookup(
    prefix: &str,
    plugin: &Path,
    site: Option<&Site>,
    name: &str,
    key: &str,
    reach: Reach,
) -> Result<Entry, Vec<String>> {
    let c = row(name)
        .filter(|_| cat::key_valid(key))
        .ok_or_else(Vec::new)?;
    let sources = sources(prefix, plugin, site, name);
    let held = held(&sources, &c.rule, &mut |_| {});
    let entries = merged(&sources, &held, &c).entries;
    let keys: Vec<&str> = entries.iter().map(|e| e.key.as_str()).collect();
    let located = match reach {
        Reach::Named => cat::locate(&keys, key),
        Reach::Nearest => cat::nearest(&keys, key),
    };
    match located {
        cat::Located::Key(found) => entries
            .into_iter()
            .find(|e| e.key == found)
            .ok_or_else(Vec::new),
        cat::Located::Among(shared) => Err(shared),
        cat::Located::Missing => Err(Vec::new()),
    }
}

/// An owner's own file for the entry `key` that cannot be read, so another source's entry of that
/// name is not taken for it unsaid.
#[must_use]
pub fn unreadable(plugin: &Path, site: Option<&Site>, name: &str, key: &str) -> Option<PathBuf> {
    let c = row(name)?;
    let mut found = None;
    held(
        &sources("evidence-check", plugin, site, name),
        &c.rule,
        &mut |p| {
            let named = p
                .entry
                .is_some_and(|(k, _)| k == key || k.ends_with(&format!("/{key}")));
            if named && p.text == UNREADABLE {
                found = p.file;
            }
        },
    );
    found
}

/// The file in force for one key: the entry's file in the highest-precedence folder that holds a
/// valid one.
#[must_use]
pub fn file(
    prefix: &str,
    plugin: &Path,
    site: Option<&Site>,
    name: &str,
    key: &str,
) -> Option<PathBuf> {
    lookup(prefix, plugin, site, name, key, Reach::Named)
        .ok()
        .map(|e| e.file)
}

#[test]
fn shipped_catalog_entries_pass_validation() {
    let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    let mut failures = Vec::new();
    for catalog in cat::registry(REGISTRY) {
        let source = Source {
            dir: plugin.join(&catalog.shipped),
            label: catalog.name.clone(),
            check: true,
            report: true,
            owned: false,
            readers: Readers::EveryProject,
        };
        held(&[source], &catalog.rule, &mut |problem| {
            failures.push(format!("{}: {problem}", catalog.name));
        });
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
