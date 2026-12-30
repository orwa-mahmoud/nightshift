//! Where a change to a catalog is written, and which entries a folder hides or puts in order.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog as cat;

use super::row;
use crate::project::site::Site;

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
        Scope::Person => {
            crate::project::paths::user_folder().map(|u| u.join("catalogs").join(name))
        }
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
