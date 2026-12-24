//! A catalog folder read from disk, and the entries of several laid over each other.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog::{self as cat, Catalog};

use super::scopes::order_in;
use super::{Entry, Group, Problem, Source, Standing, Tree};
use crate::state_dir::{is_plain_file, is_plain_folder};

/// An entry as one source holds it.
pub(super) struct Found {
    pub(super) key: String,
    pub(super) title: String,
    pub(super) description: String,
    pub(super) file: PathBuf,
}

/// What one source holds: its entries, and its folders with the file that names each group.
#[derive(Default)]
pub(super) struct Held {
    pub(super) entries: Vec<Found>,
    pub(super) groups: Vec<(String, Option<PathBuf>)>,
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
pub(super) const UNREADABLE: &str = "cannot be read";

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
pub(super) fn held(sources: &[Source], rule: &str, say: &mut dyn FnMut(Problem)) -> Vec<Held> {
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
pub(super) fn merged(sources: &[Source], held: &[Held], c: &Catalog) -> Tree {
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
