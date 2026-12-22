//! A state folder on disk, read without following links.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::StateView;

/// The records folder of one workspace.
#[derive(Debug, Clone)]
pub struct StateDir {
    root: PathBuf,
}

impl StateDir {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn at(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
}

/// Whether `path` is a regular file and not a link.
#[must_use]
pub fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// Whether `path` is a folder and not a link.
#[must_use]
pub fn is_plain_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

impl StateView for StateDir {
    fn state_version_line(&self) -> Option<String> {
        let path = self.at("state-version");
        if !is_plain_file(&path) {
            return None;
        }
        let text = fs::read_to_string(path).ok()?;
        Some(text.lines().next().unwrap_or_default().to_owned())
    }

    fn folders(&self, rel: &str) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.at(rel)) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort();
        names
    }

    fn is_folder(&self, rel: &str) -> bool {
        is_plain_folder(&self.at(rel))
    }

    fn read_text(&self, rel: &str) -> Option<String> {
        let path = self.at(rel);
        if !is_plain_file(&path) {
            return None;
        }
        fs::read_to_string(path).ok()
    }
}

/// The record of the plugin copies that answered hooks, as an unmarked state folder names it.
pub const HOOK_COPIES_AT_TOP: &str = ".hook-copies";

/// Whether a state folder holds nothing but the hooks' own record: a host's hooks ran there, and
/// nobody set the project up.
fn only_hook_copies(root: &Path) -> bool {
    let Ok(entries) = fs::read_dir(root) else {
        return false;
    };
    let names: Vec<_> = entries.map(|e| e.map(|e| e.file_name())).collect();
    matches!(names.as_slice(), [Ok(name)] if name == HOOK_COPIES_AT_TOP)
}

/// How the state folder of `workspace` stands against this runtime's version.
#[must_use]
pub fn kind(workspace: &Path) -> nightshift_domain::state_kind::StateKind {
    kind_of(&crate::workspace::records_folder(workspace))
}

/// How the state folder `ns` stands against this runtime's version.
#[must_use]
pub fn kind_of(ns: &Path) -> nightshift_domain::state_kind::StateKind {
    use nightshift_domain::state_kind::{classify, StateKind};
    if !ns.is_dir() || only_hook_copies(ns) {
        return StateKind::Absent;
    }
    let marker = ns.join(nightshift_domain::layout::STATE_VERSION_FILE);
    if fs::symlink_metadata(&marker).is_err() {
        return classify(None);
    }
    let text = is_plain_file(&marker)
        .then(|| fs::read_to_string(&marker).ok())
        .flatten();
    classify(Some(text.as_deref()))
}

/// The state-version a workspace reports: this runtime's for a current folder, the marker's text
/// for an older or newer one (`0` for an older folder with no marker), `None` with no state folder
/// or a marker that cannot be read.
#[must_use]
pub fn version_text(site: &crate::site::Site) -> Option<String> {
    use nightshift_domain::state_kind::StateKind;
    let marker = || {
        site.path("state-version")
            .filter(|p| p.is_file())
            .and_then(|p| fs::read_to_string(p).ok())
            .map_or_default(|t| t.lines().next().unwrap_or("").replace('\r', ""))
    };
    match kind(site.workspace()) {
        StateKind::Current => Some(nightshift_domain::layout::LAYOUT_VERSION.to_string()),
        StateKind::Legacy => Some(
            Some(marker())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "0".to_owned()),
        ),
        StateKind::Future => Some(marker()),
        StateKind::Absent | StateKind::Malformed => None,
    }
}
