//! Where an item's receipt lives: the file its id already names, an earlier shift's receipt found
//! by its label, or a new `<NN>-<slug>-<id>.md`.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::naming::{number, receipt_basename, receipt_basenames, slug, title};
use nightshift_domain::punch::{item_title_for, items};
use nightshift_domain::receipt_sessions;

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;

/// The receipts folder.
#[must_use]
pub fn dir(site: &Site) -> PathBuf {
    site.path("receipts").unwrap_or_default()
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir).map_or_default(|entries| {
        entries
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    });
    names.sort();
    names
}

/// Whether somebody wrote in the receipt at `file`; one that is absent, or holds only what the
/// runtime writes, has nobody's words.
#[must_use]
pub fn is_written(file: &Path) -> bool {
    fs::read(file).is_ok_and(|text| receipt_sessions::is_written(&String::from_utf8_lossy(&text)))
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
    receipt_basenames(label)
        .into_iter()
        .chain([number(label)])
        .filter(|base| !base.is_empty())
        .map(|base| dir.join(format!("{base}.md")))
        .find(|file| is_plain_file(file))
}

/// The receipt in `dir` of the item with this label and id, by its id, else by the name its label
/// gave it; `None` when it has none there.
#[must_use]
pub fn of_item(dir: &Path, label: &str, id: &str) -> Option<PathBuf> {
    (!id.is_empty())
        .then(|| find_id(dir, id))
        .flatten()
        .or_else(|| legacy_file(dir, label))
}

/// The name an item's receipt carries now: its number (two digits at least, or its place in the
/// list), its title's slug, then its id.
#[must_use]
pub fn want(site: &Site, label: &str, id: &str) -> String {
    let punch = crate::shift::punch_file::text(site);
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
            .map_or_default(|p| (p + 1).to_string());
    }
    if nightshift_domain::words::is_digits(&nn) {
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
            items(&crate::shift::punch_file::text(site))
                .into_iter()
                .find(|i| i.label == label)
                .map_or_default(|i| i.id)
        },
        str::to_owned,
    );
    let id = id.as_str();
    let dir = dir(site);
    if let Some(file) = of_item(&dir, label, id) {
        let name = file
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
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
    items(&crate::shift::punch_file::text(site))
        .into_iter()
        .filter(|i| !i.label.is_empty() && in_hand(i.state.as_str()))
        .map(|i| {
            let id = (!i.id.is_empty()).then_some(i.id.as_str());
            format!("{}.md", base(site, &i.label, id))
        })
        .collect()
}
