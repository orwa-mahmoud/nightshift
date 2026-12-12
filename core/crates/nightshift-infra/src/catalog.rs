//! Catalog folders and their entries: the shipped folder, the user's, the folders the owner
//! configured, then the project's, the later one winning for a key. Every folder is read as the
//! same tree: an entry's key is its path below the folder, and a folder may name its group.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog::{self as cat, Catalog};

use crate::rules_loader::{load, NoNotice, Strictness};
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

fn home() -> String {
    crate::paths::home().map_or_default(|h| h.display().to_string())
}

/// A configured path: a tilde, an absolute path, or one relative to the workspace.
#[must_use]
pub fn resolve(workspace: Option<&Path>, path: &str) -> String {
    match path {
        "" => String::new(),
        "~" => home(),
        p if p.starts_with("~/") => format!("{}/{}", home(), &p[2..]),
        p if nightshift_domain::path_text::is_absolute(p) => p.to_owned(),
        p => workspace.map_or_else(
            || p.to_owned(),
            |w| format!("{}/{p}", w.display().to_string().trim_end_matches('/')),
        ),
    }
}

fn rules_value(site: &Site, dotted: &str) -> String {
    let (group, field) = dotted.split_once('.').unwrap_or((dotted, ""));
    if !site.path("rules").is_some_and(|r| r.is_file()) {
        return String::new();
    }
    load(site, Strictness::Lenient, &NoNotice)
        .ok()
        .and_then(|r| r.get_in(group, field))
        .unwrap_or_default()
}

/// The owner's value for a catalog's `paths` or `template`, and the key that holds it:
/// `catalogs.<name>.<field>`, else the legacy key the registry names.
#[must_use]
pub fn setting(site: Option<&Site>, name: &str, field: &str) -> Option<(String, String)> {
    let site = site?;
    let c = row(name)?;
    let empty = |v: &str| matches!(v, "" | "null" | "[]");
    let v = crate::prefs::pref(site, "catalogs", &format!("{name}.{field}"));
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

/// The template in force for a catalog.
#[must_use]
pub fn template(plugin: &Path, site: Option<&Site>, name: &str) -> Option<PathBuf> {
    let c = row(name)?;
    match setting(site, name, "template") {
        Some((_, v)) => Some(PathBuf::from(resolve(site.map(Site::workspace), &v))),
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
                        dir: PathBuf::from(resolve(site.map(Site::workspace), one)),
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
    say: &mut dyn FnMut(String),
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
        if is_plain_folder(&path) {
            if s.check && !cat::segment_valid(&name) {
                say(format!("{}: malformed folder name", path.display()));
                continue;
            }
            let key = below(above, &name);
            held.groups.push((key.clone(), None));
            scan(s, rule, &path, &key, held, say);
            continue;
        }
        if path.extension().is_none_or(|x| x != "md") || !is_plain_file(&path) {
            continue;
        }
        let stem = path
            .file_stem()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        if cat::is_group_name(&stem) {
            if let Some(group) = held.groups.iter_mut().find(|g| g.0 == above) {
                group.1 = Some(path);
            }
            continue;
        }
        let general = stem == cat::GENERAL;
        if general && above.is_empty() {
            if s.check {
                say(format!(
                    "{}: only a folder inside the catalog has a general file",
                    path.display()
                ));
            }
            continue;
        }
        if !general && s.check && !cat::segment_valid(&stem) {
            say(format!("{}: malformed file name", path.display()));
            continue;
        }
        let text = fs::read_to_string(&path).unwrap_or_default();
        if s.check {
            let problems = cat::problems(&text, rule, false);
            if !problems.is_empty() {
                for p in problems {
                    say(format!("{}: {p}", path.display()));
                }
                continue;
            }
        }
        let (title, description) = cat::heading(&text).unwrap_or_default();
        let found = Found {
            key: if general {
                above.to_owned()
            } else {
                below(above, &stem)
            },
            title,
            description,
            file: path,
        };
        // A folder's general file is its entry; a file of the same name beside the folder is not.
        match held.entries.iter_mut().find(|e| e.key == found.key) {
            Some(twin) if general => {
                say(format!(
                    "{}: not read, {} is the entry {}",
                    twin.file.display(),
                    found.file.display(),
                    found.key
                ));
                *twin = found;
            }
            Some(twin) => say(format!(
                "{}: not read, {} is the entry {}",
                found.file.display(),
                twin.file.display(),
                found.key
            )),
            None => held.entries.push(found),
        }
    }
}

/// What each source holds, in the sources' order; a configured folder that is missing or
/// unreadable goes to `say`.
fn held(sources: &[Source], rule: &str, say: &mut dyn FnMut(String)) -> Vec<Held> {
    sources
        .iter()
        .map(|s| {
            let mut held = Held::default();
            if !s.dir.exists() {
                if s.report {
                    say(format!("configured folder missing: {}", s.label));
                }
            } else if !s.dir.is_dir() || fs::read_dir(&s.dir).is_err() {
                if s.report {
                    say(format!("configured folder unreadable: {}", s.label));
                }
            } else {
                scan(s, rule, &s.dir, "", &mut held, say);
            }
            held
        })
        .collect()
}

/// The sources as one tree: a later source's entry replaces the same key from an earlier one, and
/// the latest `README.md` names a folder's group.
fn merged(sources: &[Source], held: &[Held], c: &Catalog) -> Tree {
    let mut tree = Tree::default();
    for (s, held) in sources.iter().zip(held) {
        for found in &held.entries {
            let title = if found.title.is_empty() {
                found.key.clone()
            } else {
                found.title.clone()
            };
            match tree.entries.iter_mut().find(|e| e.key == found.key) {
                Some(e) => {
                    e.replaced = if e.replaced.is_empty() {
                        e.source.clone()
                    } else {
                        format!("{}, {}", e.source, e.replaced)
                    };
                    e.source.clone_from(&s.label);
                    e.title = title;
                    e.description.clone_from(&found.description);
                    e.file.clone_from(&found.file);
                }
                None => tree.entries.push(Entry {
                    key: found.key.clone(),
                    title,
                    description: found.description.clone(),
                    source: s.label.clone(),
                    replaced: String::new(),
                    file: found.file.clone(),
                }),
            }
        }
        for (key, readme) in &held.groups {
            let named = readme
                .as_ref()
                .and_then(|f| fs::read_to_string(f).ok())
                .and_then(|text| cat::heading(&text))
                .filter(|(title, _)| !title.is_empty());
            let at = tree.groups.iter().position(|g| g.key == *key);
            match (at, named) {
                (Some(at), Some((title, description))) => {
                    tree.groups[at] = Group {
                        key: key.clone(),
                        title,
                        description,
                        source: s.label.clone(),
                    };
                }
                (Some(_), None) => {}
                (None, named) => {
                    let (title, description) =
                        named.unwrap_or_else(|| (cat::leaf(key).to_owned(), String::new()));
                    tree.groups.push(Group {
                        key: key.clone(),
                        title,
                        description,
                        source: s.label.clone(),
                    });
                }
            }
        }
    }
    let mut ranked: Vec<(u8, Entry)> = tree
        .entries
        .into_iter()
        .map(|e| {
            let rank = if c.order == "match" {
                cat::rank(&fs::read_to_string(&e.file).unwrap_or_default())
            } else {
                0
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

/// The catalog as one tree. Problems with an entry, a missing configured folder or a malformed
/// name are reported on stderr under `prefix`.
#[must_use]
pub fn tree(prefix: &str, plugin: &Path, site: Option<&Site>, name: &str) -> Tree {
    let Some(c) = row(name) else {
        return Tree::default();
    };
    let sources = sources(prefix, plugin, site, name);
    let held = held(&sources, &c.rule, &mut |problem| {
        eprintln!("{prefix}: {problem}");
    });
    merged(&sources, &held, &c)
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
fn blocked(dir: &Path, to: &Path) -> Option<PathBuf> {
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
