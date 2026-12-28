//! Whether an entry can be made at a key, and what stands in its way.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog::{self as cat, Catalog};

use super::reading::{held, merged};
use super::{row, sources, Source};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_folder;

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
        if at.is_named() && !is_plain_folder(&at) {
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
    if to.is_named() {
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
