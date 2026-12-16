//! Parked decisions: one file per decision under the run's `inbox/decisions/`, named by its
//! title's slug and a fresh id. A bullet that answers an open decision settles it in place.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::decision::{
    decision_file, file_id, is_notice_title, notice_file, parse, prose, tags_of, title, Bullet,
    Context,
};
use nightshift_domain::naming::{number, slug, title as words_of};
use nightshift_domain::punch::items;
use nightshift_domain::record;

use crate::active;
use crate::clock::{local_now, Precision};
use crate::ids;
use crate::labels::{Labels, PRIORITIES, TAGS};
use crate::lock::PidLock;
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::write;

/// Why a bullet was not stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// It belongs back in the parking lot: no title, or it answers a title two open decisions share.
    Kept,
    /// The store could not be written.
    Failed(String),
}

fn failed(what: impl std::fmt::Display) -> StoreError {
    StoreError::Failed(what.to_string())
}

/// The open decision file `one` answered by `parsed`: its prose appended, then `by`, `answered`
/// and `status` set in the header.
fn answer(one: &Path, parsed: &Bullet) -> Result<(), StoreError> {
    let mut text = fs::read_to_string(one).map_err(failed)?;
    if !parsed.rest.is_empty() {
        text.push('\n');
        text.push_str(&parsed.rest);
        text.push('\n');
    }
    if !parsed.by.is_empty() {
        text = record::set(&text, "by", &parsed.by)
            .ok_or_else(|| failed("the header cannot take by"))?;
    }
    text = record::set(&text, "answered", &local_now(Precision::Minute))
        .ok_or_else(|| failed("no header"))?;
    text = record::set(&text, "status", &parsed.status).ok_or_else(|| failed("no header"))?;
    write::replace(one, &text).map_err(failed)
}

/// The run a decision file belongs to: a helper's parent, else the run itself.
#[must_use]
pub fn run_name(site: &Site) -> String {
    let Some(run) = site.selected_run() else {
        return String::new();
    };
    site.layout()
        .helper_field(&run, "parent")
        .filter(|p| nightshift_domain::layout::run_name_ok(p))
        .unwrap_or(run)
}

/// The item a decision belongs to, as a person reads it: `Item 11 — title`, or the label itself.
#[must_use]
pub fn item_label(site: &Site) -> String {
    let punch = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let list = items(&punch);
    let id = site
        .selected_run()
        .and_then(|run| site.layout().helper_field(&run, "item"))
        .or_else(|| {
            let label = active::item(site)?;
            list.iter().find(|i| i.label == label).map(|i| i.id.clone())
        })
        .unwrap_or_default();
    if id.is_empty() {
        return String::new();
    }
    let Some(label) = list.iter().find(|i| i.id == id).map(|i| i.label.clone()) else {
        return String::new();
    };
    let nn = number(&label);
    let words = Some(words_of(&label))
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| label.clone());
    if !nn.is_empty() && words != label {
        format!("Item {nn} — {words}")
    } else {
        label
    }
}

fn decision_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> =
        fs::read_dir(dir).map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    files.retain(|f| f.extension().is_some_and(|e| e == "md") && is_plain_file(f));
    files.sort();
    files
}

fn taken(dir: &Path) -> Vec<String> {
    decision_files(dir)
        .iter()
        .filter_map(|f| {
            let text = fs::read_to_string(f).ok()?;
            let id = record::get(&text, "id");
            if id.is_empty() {
                file_id(&f.file_name()?.to_string_lossy())
            } else {
                Some(id)
            }
        })
        .collect()
}

/// A new file in `dir` named by the title's slug and a fresh id.
fn new_file(site: &Site, dir: &Path, heading: &str) -> Result<PathBuf, StoreError> {
    let mut taken = taken(dir);
    for _ in 0..8 {
        let id = ids::fresh(site, &taken).ok_or_else(|| failed("no fresh id"))?;
        taken.push(id.clone());
        let s = slug(heading);
        let base = if s.is_empty() {
            format!("{id}.md")
        } else {
            format!("{s}-{id}.md")
        };
        let dest = dir.join(base);
        if fs::symlink_metadata(&dest).is_err() {
            return Ok(dest);
        }
    }
    Err(failed("no free file name"))
}

/// Put the keys of the catalogs where the bullet wrote a label's name. A label the catalogs do not
/// hold stays as written.
fn set_labels(site: &Site, bullet: &mut Bullet) {
    let keyed = |catalog: &str, said: &str| {
        Labels::of(Some(site), catalog)
            .key_of(said)
            .unwrap_or(said)
            .to_owned()
    };
    if !bullet.priority.is_empty() {
        bullet.priority = keyed(PRIORITIES, &bullet.priority);
    }
    if !bullet.tags.is_empty() {
        let tags: Vec<String> = tags_of(&bullet.tags)
            .iter()
            .map(|t| keyed(TAGS, t))
            .collect();
        bullet.tags = tags.join(", ");
    }
}

/// Store one bullet. The caller holds the site lock.
///
/// # Errors
/// A bullet that stays in the parking lot, or a write that failed.
pub fn store(site: &Site, bullet: &str) -> Result<(), StoreError> {
    if bullet.is_empty() {
        return Ok(());
    }
    let mut parsed = parse(bullet);
    if parsed.title.is_empty() {
        return Err(StoreError::Kept);
    }
    if !matches!(
        parsed.status.as_str(),
        "open" | "approved" | "rejected" | "ignored"
    ) {
        "open".clone_into(&mut parsed.status);
    }
    set_labels(site, &mut parsed);
    let dir = site
        .path("parked")
        .ok_or_else(|| failed("no decisions folder"))?;
    if fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(failed("the decisions folder is a link"));
    }
    let context = || Context {
        run: run_name(site),
        item: item_label(site),
        created: local_now(Precision::Minute),
    };
    if is_notice_title(&parsed.title) {
        fs::create_dir_all(&dir).map_err(failed)?;
        let dest = new_file(site, &dir, &parsed.title)?;
        return write::replace(&dest, &notice_file(&parsed, &context())).map_err(failed);
    }
    let known: Vec<PathBuf> = decision_files(&dir)
        .into_iter()
        .filter(|f| {
            fs::read_to_string(f)
                .is_ok_and(|t| record::get(&t, "status") == "open" && title(&t) == parsed.title)
        })
        .collect();
    if !known.is_empty() && parsed.status == "open" {
        let same = known
            .iter()
            .any(|f| fs::read_to_string(f).is_ok_and(|t| prose(&t) == parsed.rest));
        if same {
            return Ok(());
        }
    } else if !known.is_empty() {
        let [one] = known.as_slice() else {
            return Err(StoreError::Kept);
        };
        return answer(one, &parsed);
    }
    fs::create_dir_all(&dir).map_err(failed)?;
    if !is_plain_folder(&dir) {
        return Err(failed("the decisions folder is not a folder"));
    }
    let dest = new_file(site, &dir, &parsed.title)?;
    write::replace(&dest, &decision_file(&parsed, &context())).map_err(failed)?;
    // A run that asks live puts the new decision on the owner's screen, with its time to answer.
    crate::ask_owner::open_card(site, &dest).map_err(failed)
}

/// Park one bullet as its own file under the site lock, then rebuild the decision pages. A page
/// that cannot be rebuilt leaves the decision parked.
///
/// # Errors
/// The lock is held elsewhere, the bullet stays in the parking lot, or a write failed.
pub fn park(site: &Site, bullet: &str) -> Result<(), StoreError> {
    let lock = site.path("lock").ok_or_else(|| failed("no lock path"))?;
    let stored = {
        let _held = PidLock::acquire(&lock, 10).ok_or_else(|| failed("the site lock is held"))?;
        store(site, bullet)
    };
    match stored {
        Err(StoreError::Kept) => {
            eprintln!("ns: the decision was not parked: it has no title, or two open decisions share its title; answer it in its file or with ns decide <id>");
            Err(StoreError::Kept)
        }
        Err(e) => Err(e),
        Ok(()) => {
            if let Err(why) = crate::decision_pages::build(site) {
                eprintln!("ns: the decision pages were not rebuilt: {why}");
            }
            Ok(())
        }
    }
}

/// Add one bullet to the parking lot: its own decision file where the site keeps them, else a
/// line appended to the parking lot.
///
/// # Errors
/// The parking lot is a link or cannot be written, or the bullet could not be parked.
pub fn parking_add(site: &Site, bullet: &str) -> Result<(), StoreError> {
    if bullet.is_empty() {
        return Err(failed("no bullet to park"));
    }
    if site.path("parked").is_some() {
        return park(site, bullet);
    }
    let lot = site
        .path("parking-lot")
        .ok_or_else(|| failed("no parking lot path"))?;
    if let Some(parent) = lot.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    if fs::symlink_metadata(&lot).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(failed("the parking lot is a link"));
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&lot)
        .map_err(failed)?;
    std::io::Write::write_all(&mut file, format!("{bullet}\n").as_bytes()).map_err(failed)
}

/// The notice port that parks each notice for the owner, as the watchman parks one.
pub struct ParkNotice;

impl crate::rules_loader::Notice for ParkNotice {
    fn park(&self, site: &Site, message: &str) {
        let bullet = format!(
            "- [notice] {} — {message}",
            crate::clock::local_now(crate::clock::Precision::Second)
        );
        // A notice that cannot be parked is reported and costs the caller none of its work.
        if let Err(StoreError::Failed(why)) = parking_add(site, &bullet) {
            eprintln!("ns: the notice was not parked: {why}");
        }
    }
}
