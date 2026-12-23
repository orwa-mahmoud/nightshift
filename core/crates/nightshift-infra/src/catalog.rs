//! Catalog folders and their entries: the shipped folder, the user's, the folders the owner
//! configured, then the project's, the later one winning for a key. Every folder is read as the
//! same tree: an entry's key is its path below the folder, and a folder may name its group.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog::{self as cat, Catalog};
use nightshift_domain::fits;

use crate::rules_loader::{load_read_only, NoNotice, Strictness};
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};

/// The catalog registry the plugin ships.
const REGISTRY: &str = include_str!("../../../../plugins/nightshift/lib/catalogs.tsv");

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

fn home() -> String {
    crate::paths::home().map_or_default(|h| h.display().to_string())
}

/// Where a configured path leads: from the home folder after a tilde, as it is when it is whole, and
/// else as the project reads the paths it keeps.
#[must_use]
pub fn resolve(site: Option<&Site>, path: &str) -> PathBuf {
    match path {
        "" => PathBuf::new(),
        "~" => home().into(),
        p if p.starts_with("~/") => format!("{}/{}", home(), &p[2..]).into(),
        p if nightshift_domain::path_text::is_absolute(p) => p.into(),
        p => site.map_or_else(|| p.into(), |site| site.stored_path(p)),
    }
}

fn rules_value(site: &Site, dotted: &str) -> String {
    let (group, field) = dotted.split_once('.').unwrap_or((dotted, ""));
    if !site.path("rules").is_some_and(|r| r.is_file()) {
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
    let v = crate::prefs::pref_read_only(site, "catalogs", &format!("{name}.{field}"));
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

/// The setting that holds a catalog's `paths` or `template`: the one in force, else the one a first
/// value is written to.
#[must_use]
pub fn setting_name(site: Option<&Site>, name: &str, field: &str) -> String {
    setting(site, name, field).map_or_else(|| format!("catalogs.{name}.{field}"), |(key, _)| key)
}

/// The template in force for a catalog.
#[must_use]
pub fn template(plugin: &Path, site: Option<&Site>, name: &str) -> Option<PathBuf> {
    let c = row(name)?;
    match setting(site, name, "template") {
        Some((_, v)) => Some(resolve(site, &v)),
        None => Some(plugin.join(c.template)),
    }
}

/// One folder a catalog reads: the folder, its label, whether its entries are checked, whether a
/// missing folder is reported, and whether it is the owner's own folder in the project or the
/// user folder, which a migration may sort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub dir: PathBuf,
    pub label: String,
    pub check: bool,
    pub report: bool,
    pub owned: bool,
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
        if !self.dir.exists() {
            Standing::Missing
        } else if !self.dir.is_dir() || fs::read_dir(&self.dir).is_err() {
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
        dir: plugin.join(&c.shipped),
        label: "plugin".into(),
        check: false,
        report: false,
        owned: false,
    }];
    if let Some(user) = crate::paths::user_folder() {
        if !c.legacy_user.is_empty() {
            out.push(Source {
                dir: user.join(&c.legacy_user),
                label: "user".into(),
                check: true,
                report: false,
                owned: true,
            });
        }
        out.push(Source {
            dir: user.join("catalogs").join(name),
            label: "user".into(),
            check: true,
            report: false,
            owned: true,
        });
    }
    if let Some((key, raw)) = setting(site, name, "paths") {
        match strings(&raw) {
            Some(list) => {
                for one in list.iter().rev().filter(|o| !o.trim().is_empty()) {
                    out.push(Source {
                        dir: resolve(site, one),
                        label: one.clone(),
                        check: true,
                        report: true,
                        owned: false,
                    });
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
        });
    }
    out
}

/// The folders the rules name for the catalog `name` whose entries cannot be read, a sentence each.
#[must_use]
pub fn closed_folders(site: &Site, name: &str) -> Vec<String> {
    sources("", Path::new(""), Some(site), name)
        .iter()
        .filter(|source| source.report)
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

/// An entry as one source holds it.
struct Found {
    key: String,
    title: String,
    description: String,
    file: PathBuf,
}

/// What one source holds: its entries, and its folders with the file that names each group.
#[derive(Default)]
struct Held {
    entries: Vec<Found>,
    groups: Vec<(String, Option<PathBuf>)>,
}

fn below(above: &str, name: &str) -> String {
    if above.is_empty() {
        name.to_owned()
    } else {
        format!("{above}/{name}")
    }
}

/// Read one folder of a source into `held`, its sub-folders after it. Hidden names, links and
/// files that are not Markdown are skipped; what a checked source gets wrong goes to `say`.
fn scan(
    s: &Source,
    rule: &str,
    dir: &Path,
    above: &str,
    held: &mut Held,
    say: &mut dyn FnMut(Problem),
) {
    let mut paths: Vec<PathBuf> =
        fs::read_dir(dir).map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    paths.sort();
    for path in paths {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if !is_plain_folder(&path) {
            scan_file(s, rule, path, above, held, say);
        } else if s.check && !cat::segment_valid(&name) {
            say(Problem::about(&path, "malformed folder name"));
        } else {
            let key = below(above, &name);
            held.groups.push((key.clone(), None));
            scan(s, rule, &path, &key, held, say);
        }
    }
}

/// What is told of an owner's entry nobody can read.
const UNREADABLE: &str = "cannot be read";

/// Read one Markdown file of a source folder `above` into `held`: a group's `README.md`, or an
/// entry.
fn scan_file(
    s: &Source,
    rule: &str,
    path: PathBuf,
    above: &str,
    held: &mut Held,
    say: &mut dyn FnMut(Problem),
) {
    if path.extension().is_none_or(|x| x != "md") || !is_plain_file(&path) {
        return;
    }
    let stem = path
        .file_stem()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    if cat::is_group_name(&stem) {
        if let Some(group) = held.groups.iter_mut().find(|g| g.0 == above) {
            group.1 = Some(path);
        }
        return;
    }
    let general = stem == cat::GENERAL;
    let Some(key) = entry_key(s, &path, &stem, above, say) else {
        return;
    };
    let read = fs::read(&path);
    if s.check && read.is_err() {
        say(Problem {
            file: Some(path),
            entry: Some((key, s.label.clone())),
            line: None,
            text: UNREADABLE.to_owned(),
        });
        return;
    }
    let text = read.map_or_default(|b| String::from_utf8_lossy(&b).into_owned());
    if s.check && reported(s, rule, (&text, &path), &key, say) {
        return;
    }
    let (title, description) = cat::heading(&text).unwrap_or_default();
    let found = Found {
        key,
        title,
        description,
        file: path,
    };
    hold(held, found, general, say);
}

/// The key of the entry file `path` named `stem` in folder `above`, or `None` with the problem
/// told when the name cannot be an entry.
fn entry_key(
    s: &Source,
    path: &Path,
    stem: &str,
    above: &str,
    say: &mut dyn FnMut(Problem),
) -> Option<String> {
    let general = stem == cat::GENERAL;
    if general && above.is_empty() {
        if s.check {
            say(Problem::about(
                path,
                "only a folder inside the catalog has a general file",
            ));
        }
        return None;
    }
    if !general && s.check && !cat::segment_valid(stem) {
        say(Problem::about(path, "malformed file name"));
        return None;
    }
    Some(if general {
        above.to_owned()
    } else {
        below(above, stem)
    })
}

/// Whether the entry `key`, read as `text` from `path`, breaks `rule`; each problem is told.
fn reported(
    s: &Source,
    rule: &str,
    (text, path): (&str, &Path),
    key: &str,
    say: &mut dyn FnMut(Problem),
) -> bool {
    let problems = cat::problems_at(text, rule);
    let any = !problems.is_empty();
    for (line, text) in problems {
        say(Problem {
            file: Some(path.to_path_buf()),
            entry: Some((key.to_owned(), s.label.clone())),
            line,
            text,
        });
    }
    any
}

/// `found` held as its key's entry. A folder's general file is its entry; a file of the same
/// name beside the folder is not.
fn hold(held: &mut Held, found: Found, general: bool, say: &mut dyn FnMut(Problem)) {
    match held.entries.iter_mut().find(|e| e.key == found.key) {
        Some(twin) if general => {
            say(Problem::about(
                &twin.file,
                format!(
                    "not read, {} is the entry {}",
                    found.file.display(),
                    found.key
                ),
            ));
            *twin = found;
        }
        Some(twin) => say(Problem::about(
            &found.file,
            format!(
                "not read, {} is the entry {}",
                twin.file.display(),
                found.key
            ),
        )),
        None => held.entries.push(found),
    }
}

/// The keys of the entries the folder `dir` of a catalog holds itself, one that fails its catalog's
/// rule among them; with `folders`, the keys of its folders instead.
#[must_use]
pub fn keys_held(dir: &Path, folders: bool) -> Vec<String> {
    let own = Source {
        dir: dir.to_path_buf(),
        label: String::new(),
        check: false,
        report: false,
        owned: true,
    };
    let mut held = Held::default();
    scan(&own, "-", dir, "", &mut held, &mut |_| {});
    if folders {
        held.groups.into_iter().map(|(key, _)| key).collect()
    } else {
        held.entries.into_iter().map(|e| e.key).collect()
    }
}

/// What each source holds, in the sources' order; a configured folder that is missing or
/// unreadable goes to `say`.
fn held(sources: &[Source], rule: &str, say: &mut dyn FnMut(Problem)) -> Vec<Held> {
    sources
        .iter()
        .map(|s| {
            let mut held = Held::default();
            let standing = s.standing();
            if standing == Standing::Readable {
                scan(s, rule, &s.dir, "", &mut held, say);
            } else if s.report {
                say(Problem::folder(format!(
                    "configured folder {}: {}",
                    standing.key(),
                    s.label
                )));
            }
            held
        })
        .collect()
}

/// `found` from the source `label` as an entry of `entries`, replacing the same key from an
/// earlier source.
fn merge_entry(entries: &mut Vec<Entry>, label: &str, found: &Found) {
    let title = if found.title.is_empty() {
        found.key.clone()
    } else {
        found.title.clone()
    };
    match entries.iter_mut().find(|e| e.key == found.key) {
        Some(e) => {
            e.replaced = if e.replaced.is_empty() {
                e.source.clone()
            } else {
                format!("{}, {}", e.source, e.replaced)
            };
            label.clone_into(&mut e.source);
            e.title = title;
            e.description.clone_from(&found.description);
            e.file.clone_from(&found.file);
        }
        None => entries.push(Entry {
            key: found.key.clone(),
            title,
            description: found.description.clone(),
            source: label.to_owned(),
            replaced: String::new(),
            file: found.file.clone(),
        }),
    }
}

/// The group `key` from the source `label` in `groups`: named by its `README.md` heading when it
/// has one, a later named source replacing an earlier one, else by its folder name.
fn merge_group(groups: &mut Vec<Group>, label: &str, key: &str, readme: Option<&Path>) {
    let named = readme
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|text| cat::heading(&text))
        .filter(|(title, _)| !title.is_empty());
    let at = groups.iter().position(|g| g.key == key);
    match (at, named) {
        (Some(at), Some((title, description))) => {
            groups[at] = Group {
                key: key.to_owned(),
                title,
                description,
                source: label.to_owned(),
            };
        }
        (Some(_), None) => {}
        (None, named) => {
            let (title, description) =
                named.unwrap_or_else(|| (cat::leaf(key).to_owned(), String::new()));
            groups.push(Group {
                key: key.to_owned(),
                title,
                description,
                source: label.to_owned(),
            });
        }
    }
}

/// The sources as one tree: a later source's entry replaces the same key from an earlier one, and
/// the latest `README.md` names a folder's group.
fn merged(sources: &[Source], held: &[Held], c: &Catalog) -> Tree {
    let mut tree = Tree::default();
    for (s, held) in sources.iter().zip(held) {
        for found in &held.entries {
            merge_entry(&mut tree.entries, &s.label, found);
        }
        for (key, readme) in &held.groups {
            merge_group(&mut tree.groups, &s.label, key, readme.as_deref());
        }
    }
    let listed = if c.order == "listed" {
        sources
            .iter()
            .rev()
            .find_map(|s| order_in(&s.dir))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut ranked: Vec<(usize, Entry)> = tree
        .entries
        .into_iter()
        .map(|e| {
            let rank = if c.order == "match" {
                usize::from(cat::rank(&fs::read_to_string(&e.file).unwrap_or_default()))
            } else {
                // An entry the list does not name follows the ones it does.
                listed
                    .iter()
                    .position(|k| *k == e.key)
                    .unwrap_or(listed.len())
            };
            (rank, e)
        })
        .collect();
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| cat::key_order(&a.1.key, &b.1.key))
    });
    tree.entries = ranked.into_iter().map(|(_, e)| e).collect();
    tree.groups.sort_by(|a, b| cat::key_order(&a.key, &b.key));
    tree
}

/// Whose own folder of a catalog: the team's, in the project, or the person's, in their user
/// folder for every project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Team,
    Person,
}

impl Scope {
    /// The scope a command names: `team` or `me`.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "team" => Some(Self::Team),
            "me" => Some(Self::Person),
            _ => None,
        }
    }

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Team => "team",
            Self::Person => "me",
        }
    }

    /// The label the catalog's sources give this scope's folder.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Team => "project",
            Self::Person => "user",
        }
    }
}

/// The folder a scope keeps for one catalog; `None` when there is no project, or no user folder.
#[must_use]
pub fn scope_dir(site: Option<&Site>, name: &str, scope: Scope) -> Option<PathBuf> {
    row(name)?;
    match scope {
        Scope::Team => site?.path(&format!("catalog-{name}")),
        Scope::Person => crate::paths::user_folder().map(|u| u.join("catalogs").join(name)),
    }
}

/// The file in a scope's folder that lists the keys hidden there, one a line.
pub const HIDDEN_FILE: &str = ".hidden";

/// The file in a catalog's folder that gives its entries' order, one key a line.
pub const ORDER_FILE: &str = ".order";

/// The keys a list in a folder names, one a line; `None` when the folder keeps no such list. A
/// line that is not a key is passed over.
fn keys_in(dir: &Path, list: &str) -> Option<Vec<String>> {
    let text = fs::read_to_string(dir.join(list)).ok()?;
    Some(
        text.lines()
            .map(str::trim)
            .filter(|l| cat::key_valid(l))
            .map(str::to_owned)
            .collect(),
    )
}

/// The keys a folder's hidden list names.
#[must_use]
pub fn hidden_in(dir: &Path) -> Vec<String> {
    keys_in(dir, HIDDEN_FILE).unwrap_or_default()
}

/// The order a folder gives its catalog's entries; `None` when it gives none.
#[must_use]
pub fn order_in(dir: &Path) -> Option<Vec<String>> {
    keys_in(dir, ORDER_FILE)
}

/// Whether `list` hides `key`: it names the key, or a folder above it.
#[must_use]
pub fn hides(list: &[String], key: &str) -> bool {
    list.iter().any(|h| {
        key == h
            || key
                .strip_prefix(h.as_str())
                .is_some_and(|r| r.starts_with('/'))
    })
}

/// The keys hidden for the team and for the person.
#[must_use]
pub fn hidden(site: Option<&Site>, name: &str) -> (Vec<String>, Vec<String>) {
    let of = |scope| scope_dir(site, name, scope).map_or_default(|d| hidden_in(&d));
    (of(Scope::Team), of(Scope::Person))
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
    let root = crate::plugin::root()?;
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

/// What a migration does with one top-level entry of an owner's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    /// The entry moves to `to`, where its key is `key`.
    Move {
        key: String,
        from: PathBuf,
        to: PathBuf,
    },
    /// The entry stays at the top level, and why.
    Stays { file: PathBuf, why: String },
}

/// The first path from `dir` down to `to`'s folder that is there and is not a plain folder.
pub(crate) fn blocked(dir: &Path, to: &Path) -> Option<PathBuf> {
    let mut at = dir.to_path_buf();
    let inside = to.parent()?.strip_prefix(dir).ok()?;
    for part in inside.components() {
        at.push(part);
        if fs::symlink_metadata(&at).is_ok() && !is_plain_folder(&at) {
            return Some(at);
        }
    }
    None
}

fn placed(dir: &Path, file: PathBuf, to_key: String, folders: &[cat::Folder]) -> Placement {
    let inside: PathBuf = to_key.split('/').collect();
    let to = if folders.iter().any(|f| f.key == to_key) {
        dir.join(inside).join(format!("{}.md", cat::GENERAL))
    } else {
        dir.join(inside).with_extension("md")
    };
    if fs::symlink_metadata(&to).is_ok() {
        return Placement::Stays {
            file,
            why: format!("{} is already there", to.display()),
        };
    }
    if let Some(taken) = blocked(dir, &to) {
        return Placement::Stays {
            file,
            why: format!("{} is not a folder", taken.display()),
        };
    }
    Placement::Move {
        key: to_key,
        from: file,
        to,
    }
}

fn placements_in(sources: &[Source], c: &Catalog) -> Vec<Placement> {
    let held = held(sources, &c.rule, &mut |_| {});
    let tree = merged(sources, &held, c);
    if tree.groups.is_empty() {
        return Vec::new();
    }
    let flat = |key: &str| !key.contains('/');
    let nested: Vec<String> = tree
        .entries
        .iter()
        .filter(|e| !flat(&e.key))
        .map(|e| e.key.clone())
        .collect();
    let folders: Vec<cat::Folder> = tree
        .groups
        .iter()
        .map(|g| cat::Folder {
            key: g.key.clone(),
            title: g.title.clone(),
        })
        .collect();
    let shipped = |key: &str| {
        sources
            .iter()
            .zip(&held)
            .any(|(s, h)| !s.owned && h.entries.iter().any(|e| e.key == key))
    };
    let mut out = Vec::new();
    for (s, h) in sources.iter().zip(&held).filter(|(s, _)| s.owned) {
        for e in h
            .entries
            .iter()
            .filter(|e| flat(&e.key) && !shipped(&e.key))
        {
            let file = e.file.clone();
            out.push(match cat::place(&e.key, &e.title, &nested, &folders) {
                cat::Place::At(to_key) => placed(&s.dir, file, to_key, &folders),
                cat::Place::Among(several) => Placement::Stays {
                    file,
                    why: format!("it matches {}", several.join(" and ")),
                },
                cat::Place::Nowhere => Placement::Stays {
                    file,
                    why: "no folder of the catalog matches it".into(),
                },
            });
        }
    }
    out
}

/// Where each top-level entry of the owner's own folders goes once the catalog is a tree: into
/// the folder its name or title matches, or nowhere, with the reason. Empty while no source of
/// the catalog holds a folder, and for an entry that replaces a shipped one at the top level.
#[must_use]
pub fn placements(prefix: &str, plugin: &Path, site: Option<&Site>, name: &str) -> Vec<Placement> {
    row(name).map_or_default(|c| placements_in(&sources(prefix, plugin, site, name), &c))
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
        };
        held(&[source], &catalog.rule, &mut |problem| {
            failures.push(format!("{}: {problem}", catalog.name));
        });
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
