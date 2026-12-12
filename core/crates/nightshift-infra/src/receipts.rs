//! Where an item's receipt lives: the file its id already names, an earlier shift's receipt found
//! by its label, or a new `<NN>-<slug>-<id>.md`.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::naming::{number, receipt_basename, slug, title};
use nightshift_domain::punch::{item_title_for, items};

use crate::site::Site;
use crate::state_dir::is_plain_file;

/// The receipts folder.
#[must_use]
pub fn dir(site: &Site) -> PathBuf {
    site.path("receipts").unwrap_or_default()
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The receipt an id already names: `*-<id>.md`, `<id>.md`, then `<id>-*.md`.
#[must_use]
pub fn find_id(dir: &Path, id: &str) -> Option<PathBuf> {
    let names = names_in(dir);
    let tail = format!("-{id}.md");
    let exact = format!("{id}.md");
    let head = format!("{id}-");
    let candidates = names
        .iter()
        .filter(|n| n.ends_with(&tail) && !n.starts_with('.'))
        .chain(names.iter().filter(|n| **n == exact))
        .chain(names.iter().filter(|n| {
            n.starts_with(&head) && Path::new(n).extension().is_some_and(|e| e == "md")
        }));
    candidates.map(|n| dir.join(n)).find(|p| is_plain_file(p))
}

/// A receipt named by label before items had ids: `NN-slug.md`, or the bare `NN.md`.
#[must_use]
pub fn legacy_file(dir: &Path, label: &str) -> Option<PathBuf> {
    let base = receipt_basename(label);
    if !base.is_empty() {
        let file = dir.join(format!("{base}.md"));
        if is_plain_file(&file) {
            return Some(file);
        }
    }
    let nn = number(label);
    let file = dir.join(format!("{nn}.md"));
    (!nn.is_empty() && is_plain_file(&file)).then_some(file)
}

fn punch_text(site: &Site) -> String {
    site.path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default()
}

/// The name an item's receipt carries now: its number (two digits at least, or its place in the
/// list), its title's slug, then its id.
#[must_use]
pub fn want(site: &Site, label: &str, id: &str) -> String {
    let punch = punch_text(site);
    let mut nn = number(label);
    let mut words = title(label);
    if !nn.is_empty() && words == label {
        let full = item_title_for(&punch, id).unwrap_or_default();
        words = title(&full);
        if words == full {
            words.clear();
        }
    }
    if nn.is_empty() {
        nn = items(&punch)
            .iter()
            .position(|i| i.label == label)
            .map(|p| (p + 1).to_string())
            .unwrap_or_default();
    }
    if !nn.is_empty() && nn.bytes().all(|b| b.is_ascii_digit()) {
        nn = format!(
            "{:02}",
            nn.trim_start_matches('0').parse::<u64>().unwrap_or(0)
        );
    }
    let s = slug(&words);
    let mut out = nn;
    if !s.is_empty() {
        out = if out.is_empty() {
            s
        } else {
            format!("{out}-{s}")
        };
    }
    if out.is_empty() {
        id.to_owned()
    } else {
        format!("{out}-{id}")
    }
}

/// The receipt file stem of an item; the id is looked up in the punch list when not given.
#[must_use]
pub fn base(site: &Site, label: &str, id: Option<&str>) -> String {
    let id = id.map_or_else(
        || {
            items(&punch_text(site))
                .into_iter()
                .find(|i| i.label == label)
                .map(|i| i.id)
                .unwrap_or_default()
        },
        str::to_owned,
    );
    let id = id.as_str();
    let dir = dir(site);
    let found = (!id.is_empty())
        .then(|| find_id(&dir, id))
        .flatten()
        .or_else(|| legacy_file(&dir, label));
    if let Some(file) = found {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        return name.strip_suffix(".md").unwrap_or(&name).to_owned();
    }
    if id.is_empty() {
        return receipt_basename(label);
    }
    want(site, label, id)
}

/// The receipt file of an item.
#[must_use]
pub fn path(site: &Site, label: &str, id: Option<&str>) -> PathBuf {
    dir(site).join(format!("{}.md", base(site, label, id)))
}

/// The receipt file names of the items that are ticked, or with `ticked` false of those still in
/// hand: open and stopped alike, since a stopped item is not done.
#[must_use]
pub fn item_names(site: &Site, ticked: bool) -> Vec<String> {
    let in_hand = |s: &str| if ticked { s == "ticked" } else { s != "ticked" };
    items(&punch_text(site))
        .into_iter()
        .filter(|i| !i.label.is_empty() && in_hand(i.state.as_str()))
        .map(|i| {
            let id = (!i.id.is_empty()).then_some(i.id.as_str());
            format!("{}.md", base(site, &i.label, id))
        })
        .collect()
}
