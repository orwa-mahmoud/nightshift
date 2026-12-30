//! Parked decisions: one file per decision under the shift's `inbox/decisions/`, named by its
//! title's slug and a fresh id. A bullet that answers an open decision settles it in place.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::decision::{
    decision_file, is_notice_title, notice_file, parse, prose, standing, title, Bullet, Context,
    Maker,
};
use nightshift_domain::naming::{number, title as words_of};
use nightshift_domain::punch::items;
use nightshift_domain::record;

use crate::filing::archive;
use crate::filing::filed_shift;
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::record::named_files;
use crate::record::record_files;
use crate::record::shared_text::kept;
use crate::rules::labels;
use crate::shift::active;
use crate::system::clock::{local_now, Precision};
use crate::system::lock::PidLock;
use crate::system::write;
use nightshift_domain::carry;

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
    if let Some(maker) =
        nightshift_domain::decision::after_person_answer(&text, &parsed.status, &parsed.by)
    {
        text = nightshift_domain::decision::with_maker(&text, &maker)
            .ok_or_else(|| failed("the header cannot take who decided"))?;
    }
    write::replace(one, &text).map_err(failed)
}

/// The shift a decision file belongs to: an agent's parent, else the shift itself.
#[must_use]
pub fn shift_name(site: &Site) -> String {
    let Some(run) = site.selected_shift() else {
        return String::new();
    };
    site.layout()
        .agent_field(&run, "parent")
        .filter(|p| nightshift_domain::layout::shift_name_ok(p))
        .unwrap_or(run)
}

/// The item a decision belongs to, as a person reads it: `Item 11 — title`, or the label itself.
#[must_use]
pub fn item_label(site: &Site) -> String {
    let punch = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .unwrap_or_default();
    let list = items(&punch);
    let id = site
        .selected_shift()
        .and_then(|run| site.layout().agent_field(&run, "item"))
        .or_else(|| {
            let label = active::item(site)?;
            list.iter().find(|i| i.label == label).map(|i| i.id.clone())
        })
        .unwrap_or_default();
    if id.is_empty() {
        return String::new();
    }
    list.iter()
        .find(|i| i.id == id)
        .map_or_default(|i| item_words(&i.label))
}

/// The item numbered `number` in the shift's list, as a decision names it.
#[must_use]
pub fn item_numbered(site: &Site, number: usize) -> Option<String> {
    let text = crate::shift::punch_file::read(&site.path("punch-list")?).ok()?;
    nightshift_domain::punch::numbered(&items(&text), number).map(|item| item_words(&item.label))
}

/// The item the shift's list gives the id or the number `called`, as a decision names it.
///
/// # Errors
/// The list has no such item.
pub fn item_called(site: &Site, called: &str) -> Result<String, String> {
    let list = site.path("punch-list");
    let text = list.and_then(|list| crate::shift::punch_file::read(&list).ok());
    let all = items(&text.unwrap_or_default());
    all.iter()
        .find(|item| item.id == called)
        .or_else(|| nightshift_domain::punch::numbered(&all, called.parse().ok()?))
        .map(|item| item_words(&item.label))
        .ok_or_else(|| format!("the list has no item {called}"))
}

/// The item labelled `label` as a decision names it.
pub(crate) fn item_words(label: &str) -> String {
    let nn = number(label);
    let words = Some(words_of(label))
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| label.to_owned());
    if !nn.is_empty() && words != label {
        format!("Item {nn} — {words}")
    } else {
        label.to_owned()
    }
}

/// A path for a new decision titled `heading`.
fn new_file(site: &Site, dir: &Path, heading: &str) -> Result<PathBuf, StoreError> {
    named_files::new_file(site, dir, heading).map_err(failed)
}

/// Whether a bullet asks for a decision: it has a title and no answer, and is no notice.
#[must_use]
pub fn asks(bullet: &str) -> bool {
    let parsed = parse(bullet);
    !parsed.title.is_empty()
        && !matches!(parsed.status.as_str(), "approved" | "rejected" | "ignored")
        && !is_notice_title(&parsed.title)
}

/// Store one bullet. The caller holds the site lock.
///
/// # Errors
/// A bullet that stays in the parking lot, or a write that failed.
pub fn store(site: &Site, bullet: &str) -> Result<(), StoreError> {
    store_about(site, None, bullet, &crate::host::who::parked(site))
}

/// Store one imported bullet with `maker`. The caller holds the site lock.
///
/// # Errors
/// A bullet that stays in the parking lot, or a write that failed.
pub fn store_imported(site: &Site, bullet: &str, maker: &Maker) -> Result<(), StoreError> {
    store_about(site, None, bullet, maker)
}

/// Store one bullet about the item labelled `label`, or about the one in hand.
fn store_about(
    site: &Site,
    label: Option<&str>,
    bullet: &str,
    maker: &Maker,
) -> Result<(), StoreError> {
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
    labels::set_keys(site, &mut parsed);
    let dir = site
        .path("parked")
        .ok_or_else(|| failed("no decisions folder"))?;
    if dir.is_link() {
        return Err(failed("the decisions folder is a link"));
    }
    let context = || Context {
        run: shift_name(site),
        item: label.map_or_else(|| item_label(site), item_words),
        created: local_now(Precision::Minute),
        maker: if parsed.status == "open" {
            maker.clone()
        } else {
            Maker::default()
        },
        ..Context::default()
    };
    if is_notice_title(&parsed.title) {
        fs::create_dir_all(&dir).map_err(failed)?;
        let dest = new_file(site, &dir, &parsed.title)?;
        return write::replace(&dest, &notice_file(&parsed, &context())).map_err(failed);
    }
    let known: Vec<PathBuf> = named_files::files(&dir)
        .into_iter()
        .filter(|f| {
            fs::read_to_string(f).is_ok_and(|t| standing(&t).is_open() && title(&t) == parsed.title)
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
    // A shift that asks live puts the new decision on the owner's screen, with its time to answer.
    crate::rules::ask_owner::open_card(site, &dest).map_err(failed)
}

/// Park one bullet as its own file under the site lock, then rebuild the decision pages. A page
/// that cannot be rebuilt leaves the decision parked.
///
/// # Errors
/// The lock is held elsewhere, the bullet stays in the parking lot, or a write failed.
pub fn park(site: &Site, bullet: &str) -> Result<(), StoreError> {
    park_one(site, None, bullet)
}

/// Park one bullet about the item labelled `label`, whichever item is in hand, as [`park`] does.
///
/// # Errors
/// As [`park`].
pub fn park_about(site: &Site, label: &str, bullet: &str) -> Result<(), StoreError> {
    park_one(site, Some(label), bullet)
}

fn park_one(site: &Site, label: Option<&str>, bullet: &str) -> Result<(), StoreError> {
    let lock = site.path("lock").ok_or_else(|| failed("no lock path"))?;
    // Git says who gets the record, and is asked before the lock.
    let bullet = site.path("parked").map_or_else(
        || bullet.to_owned(),
        |dir| kept(site, &dir.join("decision.md"), bullet),
    );
    let stored = {
        let _held = PidLock::acquire(&lock, 10).ok_or_else(|| failed("the site lock is held"))?;
        store_about(site, label, &bullet, &crate::host::who::parked(site))
    };
    match stored {
        Err(StoreError::Kept) => {
            eprintln!("ns: the decision was not parked: it has no title, or two open decisions share its title; answer it in its file or with ns decide <id>");
            Err(StoreError::Kept)
        }
        Err(e) => Err(e),
        Ok(()) => {
            if let Err(why) = crate::record::decision_pages::build(site) {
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
    if lot.is_link() {
        return Err(failed("the parking lot is a link"));
    }
    let bullet = kept(site, &lot, bullet);
    crate::system::write::append(&lot, &format!("{bullet}\n")).map_err(failed)
}

/// The notice port that parks each notice for the owner, as the watchman parks one.
pub struct ParkNotice;

impl crate::rules::rules_loader::Notice for ParkNotice {
    fn park(&self, site: &Site, message: &str) {
        let bullet = format!(
            "- [notice] {} — {message}",
            crate::system::clock::local_now(crate::system::clock::Precision::Second)
        );
        // A notice that cannot be parked is reported and costs the caller none of its work.
        if let Err(StoreError::Failed(why)) = parking_add(site, &bullet) {
            eprintln!("ns: the notice was not parked: {why}");
        }
    }
}

/// The folder of a shift, or of the project, that holds its decisions.
pub(crate) const DECISIONS: &str = "inbox/decisions";

/// The id `ns decide` matches: the header's, when an older file carries one, else the one at the
/// end of the file name. None for a notice, and for a file that only says where its decision went.
#[must_use]
pub(crate) fn id_of(file: &Path) -> Option<String> {
    let text = record_files::shown(file);
    if nightshift_domain::decision::is_notice(&text) || carry::is_reference(&text) {
        return None;
    }
    let header = record::get(&text, "id");
    if !header.is_empty() {
        return Some(header);
    }
    nightshift_domain::decision::file_id(&file.file_name()?.to_string_lossy())
}

/// The Markdown files of the folder `dir`, by name.
#[must_use]
pub(crate) fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|x| x == "md")
                    && is_plain_file(p)
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            })
            .collect()
    });
    files.sort();
    files
}

/// The decision files of live shifts and of the project.
#[must_use]
pub(crate) fn decision_files(ns: &Path) -> Vec<PathBuf> {
    let mut runs: Vec<PathBuf> = fs::read_dir(ns.join(nightshift_domain::layout::SHIFTS_FOLDER))
        .map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
    runs.sort();
    runs.iter()
        .flat_map(|run| files_in(&run.join(DECISIONS)))
        .chain(files_in(&ns.join(DECISIONS)))
        .collect()
}

/// The folder of every filed shift.
#[must_use]
pub(crate) fn filed_shifts(site: &Site) -> Vec<PathBuf> {
    let Some(root) = archive::root(site) else {
        return Vec::new();
    };
    filed_shift::folders(&root).unwrap_or_else(|e| {
        eprintln!("nightshift: the decisions of filed shifts were not looked at: {e}");
        Vec::new()
    })
}

/// The file of the decision `id`: a live one, else one filed with its shift.
#[must_use]
pub fn of_id(site: &Site, id: &str) -> Option<PathBuf> {
    if id.is_empty() {
        return None;
    }
    let ns = site.state().root();
    let has_it = |file: &PathBuf| {
        file.file_stem()
            .is_some_and(|s| s.to_string_lossy().ends_with(id))
            && id_of(file).as_deref() == Some(id)
    };
    let filed = || {
        filed_shifts(site)
            .iter()
            .flat_map(|shift| files_in(&shift.join(DECISIONS)))
            .find(has_it)
    };
    decision_files(ns).into_iter().find(has_it).or_else(filed)
}
