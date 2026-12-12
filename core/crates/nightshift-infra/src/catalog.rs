//! Catalog folders and their entries: the shipped folder, the user's, the folders the owner
//! configured, then the project's, the later one winning for a key.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog::{self as cat, Catalog};

use crate::rules_loader::{load, NoNotice, Strictness};
use crate::site::Site;
use crate::state_dir::is_plain_file;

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
    crate::paths::home()
        .map(|h| h.display().to_string())
        .unwrap_or_default()
}

/// The per-user Nightshift folder.
#[must_use]
pub fn user_root() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| format!("{}/.config", home()));
    PathBuf::from(base).join("nightshift")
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

/// One folder a catalog reads: the folder, its label, whether its entries are checked, and
/// whether a missing folder is reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub dir: PathBuf,
    pub label: String,
    pub check: bool,
    pub report: bool,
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
    }];
    if !c.legacy_user.is_empty() {
        out.push(Source {
            dir: user_root().join(&c.legacy_user),
            label: "user".into(),
            check: true,
            report: false,
        });
    }
    out.push(Source {
        dir: user_root().join("catalogs").join(name),
        label: "user".into(),
        check: true,
        report: false,
    });
    if let Some((key, raw)) = setting(site, name, "paths") {
        match strings(&raw) {
            Some(list) => {
                for one in list.iter().rev().filter(|o| !o.trim().is_empty()) {
                    out.push(Source {
                        dir: PathBuf::from(resolve(site.map(Site::workspace), one)),
                        label: one.clone(),
                        check: true,
                        report: true,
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
            });
        }
    }
    if let Some(dir) = site.path(&format!("catalog-{name}")) {
        out.push(Source {
            dir,
            label: "project".into(),
            check: true,
            report: false,
        });
    }
    out
}

/// The file in force for one key: `<key>.md` in the highest-precedence folder that holds a valid
/// one.
#[must_use]
pub fn file(
    prefix: &str,
    plugin: &Path,
    site: Option<&Site>,
    name: &str,
    key: &str,
) -> Option<PathBuf> {
    if !cat::key_valid(key) {
        return None;
    }
    let c = row(name)?;
    sources(prefix, plugin, site, name)
        .into_iter()
        .rev()
        .find_map(|s| {
            if !s.dir.is_dir() || fs::read_dir(&s.dir).is_err() {
                return None;
            }
            let f = s.dir.join(format!("{key}.md"));
            if !is_plain_file(&f) {
                return None;
            }
            let text = fs::read_to_string(&f).ok()?;
            let fine = !s.check || cat::problems(&text, &c.rule, false).is_empty();
            fine.then_some(f)
        })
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

/// Every entry once, in the catalog's order. Problems with an entry, a missing configured folder
/// or a malformed name are reported on stderr under `prefix`.
#[must_use]
pub fn index(prefix: &str, plugin: &Path, site: Option<&Site>, name: &str) -> Vec<Entry> {
    let Some(c) = row(name) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = Vec::new();
    for s in sources(prefix, plugin, site, name) {
        if !s.dir.exists() {
            if s.report {
                eprintln!("{prefix}: configured folder missing: {}", s.label);
            }
            continue;
        }
        if !s.dir.is_dir() || fs::read_dir(&s.dir).is_err() {
            if s.report {
                eprintln!("{prefix}: configured folder unreadable: {}", s.label);
            }
            continue;
        }
        ingest(prefix, &s, &c.rule, &mut entries);
    }
    let mut ranked: Vec<(u8, Entry)> = entries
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
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.key.cmp(&b.1.key)));
    ranked.into_iter().map(|(_, e)| e).collect()
}

fn ingest(prefix: &str, s: &Source, rule: &str, entries: &mut Vec<Entry>) {
    let mut files: Vec<PathBuf> = fs::read_dir(&s.dir)
        .map(|e| {
            e.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().is_some_and(|x| x == "md")
                        && !p
                            .file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    for f in files.into_iter().filter(|f| is_plain_file(f)) {
        let key = f
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = fs::read_to_string(&f).unwrap_or_default();
        if s.check && !cat::key_valid(&key) {
            eprintln!("{prefix}: {}: malformed file name", f.display());
            continue;
        }
        if s.check {
            let problems = cat::problems(&text, rule, false);
            if !problems.is_empty() {
                for p in problems {
                    eprintln!("{prefix}: {}: {p}", f.display());
                }
                continue;
            }
        }
        let (title, description) = cat::heading(&text).unwrap_or_default();
        let title = if title.is_empty() { key.clone() } else { title };
        match entries.iter_mut().find(|e| e.key == key) {
            Some(e) => {
                e.replaced = if e.replaced.is_empty() {
                    e.source.clone()
                } else {
                    format!("{}, {}", e.source, e.replaced)
                };
                e.source.clone_from(&s.label);
                e.title = title;
                e.description = description;
                e.file = f;
            }
            None => entries.push(Entry {
                key,
                title,
                description,
                source: s.label.clone(),
                replaced: String::new(),
                file: f,
            }),
        }
    }
}
