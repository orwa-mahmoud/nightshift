//! A punch list on disk, the one place that knows how it is kept: its text, its boxes counted the
//! way the gate counts it, and every change of it.
//!
//! A list goes by the path of its first file. In the current layout that is `contract.md`, with the
//! gates in `gates.md`, who works it in `rules.json` and a file for each item in `items/` beside it; the layout before kept the whole list in the one file
//! `punch-list.md`. Either way a reader gets the list as one text, and a writer gives the text it
//! read with the text it wants: only the files of what changed between the two are written, so two
//! agents that change different items never undo each other.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use nightshift_domain::archive::links;
use nightshift_domain::carry::{self, Block};
use nightshift_domain::item_closing::{self, Closing};
use nightshift_domain::layout::{PLANS_FOLDER, RECEIPTS_FOLDER, SHIFTS_FOLDER};
use nightshift_domain::list_files::{
    by_place, composed, damage, has_items_heading, is_pasted, page, parts, split, ItemFile,
    ListFiles, Page, CONTRACT_FILE, HOME_FILE, ITEMS_FOLDER,
};
use nightshift_domain::naming::is_kept_original;
use nightshift_domain::own_parts::{
    gates_file, gates_read, put_together, taken_apart, OwnParts, GATES_FILE,
};
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::{line_ends, nav};
use regex::Regex;

use crate::project::paths::shown as shown_path;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipt_files::rewrite_keeping_time;
use crate::record::record_files::pages_under;
use crate::record::revise::{self, attempted, Attempt, Revised, ATTEMPTS};
use crate::rules::own_rules;
use crate::system::write;

/// Whether the list whose first file is `path` is kept with a file for each item.
#[must_use]
pub fn has_item_files(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == CONTRACT_FILE)
}

/// The folder with the files of the items of the list at `path`.
#[must_use]
pub fn items_folder(path: &Path) -> PathBuf {
    path.with_file_name(ITEMS_FOLDER)
}

/// The names of the items' files in `folder`, in the order of the list. One that is being written
/// at this moment is there under its own name.
fn item_names(folder: &Path) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut names = Vec::new();
    for entry in entries {
        let name = entry?.file_name().to_string_lossy().into_owned();
        let name = revise::aside_of(&name).map_or(name.clone(), |(record, _)| record.to_owned());
        let is_item = Path::new(&name).extension().is_some_and(|x| x == "md")
            && !name.starts_with('.')
            && !is_kept_original(&name)
            && !name.eq_ignore_ascii_case(HOME_FILE);
        if is_item && !names.contains(&name) {
            names.push(name);
        }
    }
    names.sort_by(|a, b| by_place(a, b));
    Ok(names)
}

/// Every file the list at `path` is kept in, its first one at the head; none when it is not there.
#[must_use]
pub fn files(path: &Path) -> Vec<PathBuf> {
    if !path.holds_file() {
        return Vec::new();
    }
    let mut out = vec![path.to_path_buf()];
    if has_item_files(path) {
        out.extend(Some(gates_path(path)).filter(|gates| gates.holds_file()));
    }
    out.extend(item_files(path));
    out
}

/// When a file of the list at `path` was last written, or an item's file last added or taken out, in
/// seconds since 1970.
#[must_use]
pub fn written_at(path: &Path) -> Option<i64> {
    files(path)
        .into_iter()
        .chain(has_item_files(path).then(|| items_folder(path)))
        .filter_map(fs::written_at)
        .max()
}

/// The file of each item of the list at `path`, in the order of the items; none for a list that is one
/// file.
#[must_use]
pub fn item_files(path: &Path) -> Vec<PathBuf> {
    if !has_item_files(path) {
        return Vec::new();
    }
    let folder = items_folder(path);
    item_names(&folder)
        .unwrap_or_default()
        .iter()
        .map(|name| folder.join(name))
        .collect()
}

/// How a list is read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// Whole, or not at all: a change starts from it.
    Strict,
    /// For somebody to look at: damaged characters are replaced, and rules that cannot be read name
    /// nobody.
    Shown,
}

impl Reading {
    fn text(self, file: &Path) -> io::Result<String> {
        match self {
            Self::Strict => fs::read_to_string(file),
            Self::Shown => lossy(file),
        }
    }

    fn team(self, path: &Path) -> io::Result<Option<Vec<(String, String)>>> {
        match own_rules::team(&own_rules::beside(path)) {
            Err(_) if self == Self::Shown => Ok(None),
            said => said.map_err(|why| io::Error::new(ErrorKind::InvalidData, why)),
        }
    }
}

/// The files of the list at `path` with their texts.
fn load(path: &Path, reading: Reading) -> io::Result<ListFiles> {
    // An item that is renamed or written while the list is read is found the next time.
    let mut tries = 50_u8;
    loop {
        tries -= 1;
        match load_once(path, reading) {
            Err(e) if e.kind() == ErrorKind::NotFound && tries > 0 && path.holds_file() => {
                crate::system::clock::sleep(std::time::Duration::from_millis(10));
            }
            read => return read,
        }
    }
}

/// The file with the gates of the list at `path`, whether or not it is there.
fn gates_path(path: &Path) -> PathBuf {
    path.with_file_name(GATES_FILE)
}

/// The gates of the list at `path` and who works it, each from its own file; `None` for a list that
/// has them in its contract, as one written earlier does.
fn own_parts(path: &Path, reading: Reading) -> io::Result<Option<OwnParts>> {
    let gates = match reading.text(&gates_path(path)) {
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(io::Error::new(e.kind(), format!("{GATES_FILE}: {e}"))),
        Ok(gates) => Some(gates_read(&gates)),
    };
    let team = reading.team(path)?;
    Ok((gates.is_some() || team.is_some()).then(|| OwnParts {
        team: team.unwrap_or_default(),
        gates: gates.unwrap_or_default(),
    }))
}

fn load_once(path: &Path, reading: Reading) -> io::Result<ListFiles> {
    let contract = reading.text(path)?;
    let own = own_parts(path, reading)?;
    let folder = items_folder(path);
    let items = item_names(&folder)?
        .into_iter()
        .map(|name| {
            reading.text(&folder.join(&name)).map(|text| ItemFile {
                name: name.clone(),
                text,
            })
        })
        .collect::<io::Result<_>>()?;
    Ok(ListFiles {
        contract,
        own,
        items,
    })
}

/// The list at `path` as one text.
///
/// # Errors
/// It is not there, or a file of it cannot be read as text.
pub fn read(path: &Path) -> io::Result<String> {
    if has_item_files(path) {
        load(path, Reading::Strict).map(|files| composed(&files))
    } else {
        fs::read_to_string(path)
    }
}

/// The list at `path` as one text, `None` when there is none.
///
/// # Errors
/// A file of it is there and cannot be read as text.
pub fn read_if_there(path: &Path) -> io::Result<Option<String>> {
    match read(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    }
}

/// As [`shown`], `None` when there is no plain file at `path`.
///
/// # Errors
/// A file of it is there and cannot be opened.
pub fn shown_if_there(path: &Path) -> io::Result<Option<String>> {
    if !has_item_files(path) {
        return crate::record::record_files::text(path);
    }
    if !is_plain_file(path) {
        return Ok(None);
    }
    load(path, Reading::Shown).map(|files| Some(composed(&files)))
}

/// The text of the file `path`, damaged characters replaced.
fn lossy(path: &Path) -> io::Result<String> {
    fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The boxes in `state` (`' '` open, `'x'` ticked, `'-'` stopped) of the list's items: zero for a
/// list that is not there, `None` for one [`unread`] tells of. A count that failed is never zero.
#[must_use]
pub fn count(path: &Path, state: char) -> Option<usize> {
    match read(path) {
        Ok(text) => unread(path)
            .is_none()
            .then(|| punch::count_boxes(&text, state)),
        Err(e) if e.kind() == ErrorKind::NotFound && !path.is_there() => Some(0),
        Err(_) => None,
    }
}

/// Why a list that is there cannot be read, and how its items are kept while that is put right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub why: String,
    pub repair: &'static str,
}

/// What keeps the list at `path` from being read; `None` for one that reads or is not there.
#[must_use]
pub fn unread(path: &Path) -> Option<Unread> {
    if !has_item_files(path) {
        return match file_text(path)? {
            Ok(text) => without_heading(&text),
            Err(damaged) => Some(damaged),
        };
    }
    let contract = match file_text(path)? {
        Ok(text) => text,
        Err(damaged) => return Some(damaged),
    };
    if let Err(e) = own_parts(path, Reading::Strict) {
        return Some(Unread {
            why: e.to_string(),
            repair: "mend that file in place, and write no new list in its place",
        });
    }
    let folder = items_folder(path);
    let names = match item_names(&folder) {
        Ok(names) => names,
        Err(e) => {
            return Some(Unread {
                why: format!("{ITEMS_FOLDER}/: {e}"),
                repair: "make the folder readable again, and write no new items in its place",
            })
        }
    };
    if names.is_empty() {
        return without_heading(&contract);
    }
    names.iter().find_map(|name| {
        let (why, repair) = match file_text(&folder.join(name))? {
            Ok(text) => damage(name, &text)?,
            Err(damaged) => (
                format!("{ITEMS_FOLDER}/{name}: {}", damaged.why),
                damaged.repair,
            ),
        };
        Some(Unread { why, repair })
    })
}

/// The text of the file `path`, or what keeps it from being read; `None` when it is not there.
fn file_text(path: &Path) -> Option<Result<String, Unread>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => {
            return Some(Err(Unread {
                why: e.to_string(),
                repair: "make the file readable again, and write no new list in its place",
            }))
        }
    };
    Some(String::from_utf8(bytes).map_err(|e| {
        let good = e.utf8_error().valid_up_to();
        let line = e.as_bytes()[..good].split(|byte| *byte == b'\n').count();
        Unread {
            why: format!("line {line} holds bytes that are not UTF-8 text"),
            repair: "mend those bytes in place and leave every other line as it is, and write no new list in its place",
        }
    }))
}

/// The damage of a list whose open boxes stand under no `## Items` heading, so none is an item.
fn without_heading(text: &str) -> Option<Unread> {
    let boxes = punch::boxes_without_heading(text);
    (boxes > 0).then(|| Unread {
        why: format!("no `## Items` heading stands above its open boxes ({boxes})"),
        repair: "write the heading `## Items` on a line of its own above the first item",
    })
}

/// The list at `path` for a page or a count to show, damaged characters replaced; empty when it is
/// not there or cannot be opened, which [`unread`] tells apart. Never for a change of the list to
/// start from, or for deciding that nothing is left to do.
#[must_use]
pub fn shown(path: &Path) -> String {
    if has_item_files(path) {
        load(path, Reading::Shown).map_or_default(|files| composed(&files))
    } else {
        lossy(path).unwrap_or_default()
    }
}

/// Where the items of the site's punch list are, as a message names it: their folder, or the one file
/// that holds the whole list.
#[must_use]
pub fn items_name(site: &Site) -> String {
    let name = site.name("punch-list");
    match name.strip_suffix(CONTRACT_FILE) {
        Some(folder) => format!("{folder}{ITEMS_FOLDER}"),
        None => name,
    }
}

/// The site's punch list as text; empty when the site has none or it cannot be read.
#[must_use]
pub fn text(site: &Site) -> String {
    site.path("punch-list")
        .and_then(|p| read(&p).ok())
        .unwrap_or_default()
}

/// Write the list `text` where there is none, at `path`.
///
/// # Errors
/// A file could not be written.
pub fn create(path: &Path, text: &str) -> io::Result<()> {
    if !has_item_files(path) {
        return write::replace(path, text);
    }
    let files = split(text);
    let folder = items_folder(path);
    fs::create_dir_all(&folder)?;
    for item in &files.items {
        write::replace(&folder.join(&item.name), &item.text)?;
    }
    if let Some(own) = &files.own {
        write::replace(&gates_path(path), &gates_file(&own.gates))?;
        own_rules::set_team(&own_rules::beside(path), &own.team)?;
    }
    // The contract is what makes the folder a list, so it stands once every item does.
    write::replace(path, &files.contract)?;
    link(path)
}

/// Change the list at `path`, read as `before`, to `after`. Only what differs between the two is
/// written; `Changed` when one of those parts no longer reads as it did in `before`, and that part is
/// as its other writer left it.
///
/// # Errors
/// A file could not be read, written or renamed.
pub fn revise(path: &Path, before: &str, after: &str) -> io::Result<Revised> {
    if before == after {
        return Ok(Revised::Done);
    }
    if !has_item_files(path) {
        return revise::revise(path, before.as_bytes(), Some(after.as_bytes()));
    }
    if [before, after].iter().any(|text| !has_items_heading(text)) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "{} was given as one file and not as the whole list, so nothing was written",
                path.display()
            ),
        ));
    }
    let now = load(path, Reading::Strict)?;
    Change::of(&now, before, after).map_or(Ok(Revised::Changed), |change| change.make(path, &now))
}

/// Write `after` over the file `path` in one step, unless it no longer reads as `before`. The file is
/// there at every moment, so nobody who looks for it finds it missing.
fn swap(path: &Path, before: &str, after: &str) -> io::Result<Revised> {
    if fs::read(path)? != before.as_bytes() {
        return Ok(Revised::Changed);
    }
    write::replace(path, after).map(|()| Revised::Done)
}

/// As [`revise`], for a caller whose list others look at all the time, such as the gate: it is never
/// missing in between.
///
/// # Errors
/// A file could not be read, written or renamed.
pub fn put(path: &Path, before: &str, after: &str) -> io::Result<Revised> {
    if has_item_files(path) {
        revise(path, before, after)
    } else {
        swap(path, before, after)
    }
}

/// As [`put`], for a caller that holds what keeps others from the list.
///
/// # Errors
/// The list was changed meanwhile, or a file could not be read or written.
pub fn change(path: &Path, before: &str, after: &str) -> io::Result<()> {
    match put(path, before, after)? {
        Revised::Done => Ok(()),
        Revised::Changed => Err(io::Error::other(format!(
            "{} was changed by somebody else at the same moment",
            path.display()
        ))),
    }
}

/// The place among `all` of the item that `item` is: the one with its id, else, for an item without
/// one, the first of its title that `taken` does not hold.
fn same(item: &Page, all: &[Page], taken: &[usize]) -> Option<usize> {
    let free = |at: &usize| !taken.contains(at);
    (0..all.len())
        .filter(free)
        .find(|&at| !item.id.is_empty() && all[at].id == item.id)
        .or_else(|| {
            (0..all.len()).filter(free).find(|&at| {
                (item.id.is_empty() || all[at].id.is_empty()) && all[at].title == item.title
            })
        })
}

/// For each item of `from`, the item of `to` that it is.
fn matched(from: &[Page], to: &[Page]) -> Vec<Option<usize>> {
    let mut taken = Vec::new();
    from.iter()
        .map(|item| {
            let at = same(item, to, &taken);
            taken.extend(at);
            at
        })
        .collect()
}

/// What a change of a list does to its files.
#[derive(Default)]
struct Change {
    contract: Option<String>,
    gates: Option<String>,
    team: Option<Vec<(String, String)>>,
    /// Each item's file that gets another text: its name and the text.
    texts: Vec<(String, String)>,
    /// Each item's file that gets another name.
    names: Vec<(String, String)>,
    new: Vec<ItemFile>,
    gone: Vec<String>,
}

/// `text` as the file that reads `old` gets it: with that file's navigation and line ends.
fn dressed(old: &str, text: &str) -> String {
    let text = nav::line(old).map_or_else(|| text.to_owned(), |line| nav::set(text, &line));
    line_ends::kept(old, &text)
}

impl Change {
    /// The change from `before` to `after`, for files that read `now`; `None` when one that changes
    /// is not as `before` has it.
    fn of(now: &ListFiles, before: &str, after: &str) -> Option<Self> {
        let (was, items_were) = parts(before);
        let (is, items_are) = parts(after);
        let (contract, held) = parts(&composed(now));
        let mut out = Self::default();
        match &now.own {
            None if was != is => {
                if contract != was {
                    return None;
                }
                out.contract = Some(dressed(&now.contract, &is));
            }
            None => {}
            Some(held) => out.parts_of(now, held, &was, &is)?,
        }
        let files = matched(&items_were, &held);
        let earlier = matched(&items_are, &items_were);
        let mut kept = Vec::new();
        // The files in the order they have after the change, each with its item.
        let mut order: Vec<(Option<usize>, &Page)> = Vec::new();
        for (item, before) in items_are.iter().zip(&earlier) {
            let Some(before) = *before else {
                order.push((None, item));
                continue;
            };
            let file = files[before];
            if *item != items_were[before] {
                let file = file.filter(|&at| held[at] == items_were[before])?;
                out.texts.push((
                    now.items[file].name.clone(),
                    dressed(&now.items[file].text, &item.text()),
                ));
            }
            // One that somebody took out meanwhile stays out.
            if let Some(file) = file {
                kept.push(file);
                order.push((Some(file), item));
            }
        }
        for (before, file) in files.iter().enumerate() {
            let Some(file) = *file else { continue };
            if earlier.contains(&Some(before)) {
                continue;
            }
            if held[file] != items_were[before] {
                return None;
            }
            kept.push(file);
            out.gone.push(now.items[file].name.clone());
        }
        let shape = |items: &[Page]| -> Vec<(String, String)> {
            items
                .iter()
                .map(|i| (i.title.clone(), i.id.clone()))
                .collect()
        };
        if shape(&items_were) == shape(&items_are) {
            return Some(out);
        }
        // One that somebody added meanwhile follows the others.
        let added = held.iter().enumerate().filter(|(at, _)| !kept.contains(at));
        order.extend(added.map(|(at, item)| (Some(at), item)));
        out.name_in_order(now, &order);
        Some(out)
    }

    /// What changes in the contract, the gates and who works the list, which each have a file of their
    /// own and are as `own` holds them now; `None` when one that changes is not as `was` has it.
    fn parts_of(&mut self, now: &ListFiles, own: &OwnParts, was: &str, is: &str) -> Option<()> {
        let (words_were, own_was) = taken_apart(was);
        let (words_are, own_is) = taken_apart(is);
        // Read back as `was` was, since the files keep no order of their lines about who works.
        let (words, own) = taken_apart(&put_together(&now.contract, own));
        if words_were != words_are {
            if nav::without(&words).trim_end() != nav::without(&words_were).trim_end() {
                return None;
            }
            self.contract = Some(dressed(&now.contract, &words_are));
        }
        if own_was.gates != own_is.gates {
            if own.gates != own_was.gates {
                return None;
            }
            self.gates = Some(own_is.gates);
        }
        if own_was.team != own_is.team {
            if own.team != own_was.team {
                return None;
            }
            self.team = Some(own_is.team);
        }
        Some(())
    }

    /// The names the files get in `order`, each with its item; an item with no file yet gets one.
    fn name_in_order(&mut self, now: &ListFiles, order: &[(Option<usize>, &Page)]) {
        for (place, (file, item)) in order.iter().enumerate() {
            let name = item.file_name(place + 1);
            match file.map(|at| &now.items[at].name) {
                Some(old) if *old != name => self.names.push((old.clone(), name)),
                Some(_) => {}
                None => self.new.push(ItemFile {
                    name,
                    text: item.text(),
                }),
            }
        }
    }

    /// Writes the text of each item that changed into its file, unless somebody changed one meanwhile.
    fn write_items(&self, folder: &Path, now: &ListFiles) -> io::Result<Revised> {
        for (name, text) in &self.texts {
            let old = now.items.iter().find(|i| i.name == *name);
            let old = old.map_or("", |i| &i.text);
            match revise::revise(&folder.join(name), old.as_bytes(), Some(text.as_bytes())) {
                Ok(Revised::Done) => {}
                Ok(Revised::Changed) => return Ok(Revised::Changed),
                // Somebody gave the item another place meanwhile.
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Revised::Changed),
                Err(e) => return Err(e),
            }
        }
        Ok(Revised::Done)
    }

    fn make(self, path: &Path, now: &ListFiles) -> io::Result<Revised> {
        let folder = items_folder(path);
        if let Some(contract) = &self.contract {
            if swap(path, &now.contract, contract)? == Revised::Changed {
                return Ok(Revised::Changed);
            }
        }
        if let Some(gates) = &self.gates {
            let file = gates_path(path);
            let old = fs::read_to_string(&file).unwrap_or_default();
            write::replace(&file, &dressed(&old, &gates_file(gates)))?;
        }
        if let Some(team) = &self.team {
            // A list with neither file would read its contract for both.
            if !gates_path(path).holds_file() {
                write::replace(&gates_path(path), &gates_file(""))?;
            }
            own_rules::set_team(&own_rules::beside(path), team)?;
        }
        if self.write_items(&folder, now)? == Revised::Changed {
            return Ok(Revised::Changed);
        }
        let shaped = !(self.names.is_empty() && self.new.is_empty() && self.gone.is_empty());
        for name in &self.gone {
            fs::remove_file(folder.join(name))?;
        }
        rename(&folder, self.names.clone())?;
        if !self.new.is_empty() {
            fs::create_dir_all(&folder)?;
        }
        for item in &self.new {
            write::replace(&folder.join(&item.name), &item.text)?;
        }
        if shaped || now.items.iter().any(|i| nav::line(&i.text).is_none()) {
            follow(path, &self.names)?;
            link(path)?;
        } else {
            home(path)?;
        }
        Ok(Revised::Done)
    }
}

/// Give each file in `folder` its new name, those whose new name is still another's last.
fn rename(folder: &Path, mut names: Vec<(String, String)>) -> io::Result<()> {
    while !names.is_empty() {
        let is_free = |to: &str| !folder.join(to).is_named();
        let at = names.iter().position(|(_, to)| is_free(to));
        let (from, to) = if let Some(at) = at {
            names.remove(at)
        } else {
            // Items without ids that trade places: one waits beside the others.
            let waits = format!("{}-moving.md", names[0].0.trim_end_matches(".md"));
            let from = std::mem::replace(&mut names[0].0, waits.clone());
            (from, waits)
        };
        fs::rename(folder.join(from), folder.join(to))?;
    }
    Ok(())
}

/// The pages that may link to an item of the list at `path`: every one beside it, and for a plan or a
/// live shift the project's own, such as its drafts and its decisions.
fn pages_around(path: &Path) -> io::Result<Vec<PathBuf>> {
    let Some(folder) = path.parent() else {
        return Ok(Vec::new());
    };
    let mut pages = pages_under(folder)?;
    let root = folder.parent().filter(|all| {
        all.file_name()
            .is_some_and(|name| name == PLANS_FOLDER || name == SHIFTS_FOLDER)
    });
    if let Some(root) = root.and_then(Path::parent) {
        for own in ["staging", "inbox"] {
            pages.extend(pages_under(&root.join(own))?);
        }
    }
    Ok(pages)
}

/// Point every link to an item's file of the list at `path` at the name it has now.
fn follow(path: &Path, names: &[(String, String)]) -> io::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    let folder = shown_path(&items_folder(path));
    for page in pages_around(path)? {
        let Ok(text) = fs::read_to_string(&page) else {
            // One that is no text holds no link; Doctor names it.
            continue;
        };
        let here = page.parent().map_or_default(shown_path);
        let mut moved = false;
        let now = links(&text, |target| {
            let (file, fragment) = target
                .find('#')
                .map_or((target, ""), |at| target.split_at(at));
            let (dir, name) = file.rsplit_once('/').unwrap_or(("", file));
            let new = names.iter().find(|(old, _)| old == name);
            let Some((_, new)) = new.filter(|_| resolved(&here, dir) == folder) else {
                return target.to_owned();
            };
            moved = true;
            if dir.is_empty() {
                format!("{new}{fragment}")
            } else {
                format!("{dir}/{new}{fragment}")
            }
        });
        if moved {
            keep_time(&page, &text, &line_ends::kept(&text, &now))?;
        }
    }
    Ok(())
}

/// The folder that the link `dir` of a page in the folder `here` names, both with `/`.
fn resolved(here: &str, dir: &str) -> String {
    let mut parts: Vec<&str> = here.split('/').collect();
    for part in dir.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    parts.join("/")
}

/// The file of the item `id` of the list at `path`: its own, or the list's where the list is one file
/// or holds no item of that id.
#[must_use]
pub fn item_file(path: &Path, id: &str) -> PathBuf {
    file_of(&item_files(path), id).map_or_else(|| path.to_path_buf(), Path::to_path_buf)
}

/// The one of `files`, a list's item files, that is of the item `id`.
#[must_use]
pub fn file_of<'a>(files: &'a [PathBuf], id: &str) -> Option<&'a Path> {
    let named = |file: &&PathBuf| {
        file.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| is_named_by(name, id))
    };
    (!id.is_empty())
        .then(|| files.iter().find(named))
        .flatten()
        .map(PathBuf::as_path)
}

/// Where the item `id` of the list at `path` is, for a link: its own file, or its place in the one
/// file that holds the whole list.
#[must_use]
pub fn item_place(path: &Path, id: &str) -> String {
    let own = item_file(path, id);
    let shown = own.display();
    if own != path || id.is_empty() {
        shown.to_string()
    } else {
        format!("{shown}#{id}")
    }
}

/// Whether the file `name` is the one of the item `id`.
fn is_named_by(name: &str, id: &str) -> bool {
    name.strip_suffix(".md")
        .and_then(|name| name.strip_suffix(id))
        .is_some_and(|rest| rest.ends_with('-'))
}

/// The first file of the list that `file` belongs to: `file` itself, unless it is an item's or the
/// gates'.
#[must_use]
pub fn list_of(file: &Path) -> PathBuf {
    if file.file_name().is_some_and(|name| name == GATES_FILE) {
        return file.with_file_name(CONTRACT_FILE);
    }
    let folder = file
        .parent()
        .filter(|dir| dir.file_name().is_some_and(|name| name == ITEMS_FOLDER));
    folder.map_or_else(
        || file.to_path_buf(),
        |items| items.with_file_name(CONTRACT_FILE),
    )
}

/// Take the list at `path`, which read `text`, away. `Changed` when it was edited since.
///
/// # Errors
/// A file could not be read or removed.
pub fn remove(path: &Path, text: &str) -> io::Result<Revised> {
    if !has_item_files(path) {
        return revise::revise(path, text.as_bytes(), None);
    }
    if read(path)? != text {
        return Ok(Revised::Changed);
    }
    // The contract goes first: what is left without it is no list, and never one with nothing to do.
    for file in files(path) {
        fs::remove_file(file)?;
    }
    match fs::remove_dir(items_folder(path)) {
        // Something else is kept in the folder.
        Err(e) if !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty) => Err(e),
        _ => Ok(Revised::Done),
    }
}

/// `title` as the text of a link: its words alone.
fn plain_title(title: &str) -> String {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").expect("a fixed pattern"));
    LINK.replace_all(title, "$1")
        .replace(['*', '`', '[', ']'], "")
}

/// The receipts kept beside the list at `path`, by their files' names.
fn receipts_beside(path: &Path) -> Vec<String> {
    fs::read_dir(path.with_file_name(RECEIPTS_FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect()
}

/// The way to the receipt of the item `id` from the folder of its list.
fn receipt_of(receipts: &[String], id: &str) -> Option<String> {
    receipts
        .iter()
        .find(|name| !id.is_empty() && is_named_by(name, id))
        .map(|name| format!("{RECEIPTS_FOLDER}/{name}"))
}

/// The items of the list at `path` as its home page shows them: how many are done, and each with
/// its state and its receipt. A closed item shows how it was closed, and one that became a draft
/// shows that. `None` for a list that has no file for each item.
///
/// # Errors
/// A file of the list cannot be read.
pub fn overview(path: &Path) -> io::Result<Option<Overview>> {
    if !has_item_files(path) {
        return Ok(None);
    }
    let files = load(path, Reading::Shown)?;
    let receipts = receipts_beside(path);
    let mut out = Overview {
        name: punch::shift_name(&files.contract),
        ..Overview::default()
    };
    let mut rows = String::new();
    let mut done = 0;
    let records = nightshift_domain::shift_records::items(Some(&composed(&files)));
    for (item, record) in files.items.iter().zip(&records) {
        let page = page(&item.name, &item.text);
        let box_state = page.state.unwrap_or(ItemState::Open);
        if box_state == ItemState::Ticked {
            done += 1;
        }
        let state = record.home_state("done");
        let receipt =
            receipt_of(&receipts, &page.id).map_or_default(|to| nav::link("receipt", &to));
        let title = nav::link(
            &plain_title(&page.title).replace('|', "\\|"),
            &format!("{ITEMS_FOLDER}/{}", item.name),
        );
        put!(rows, "| {title} | {state} | {receipt} |\n");
    }
    out.count = format!("- Items: {done} done, {} total\n", files.items.len());
    out.items = if files.own.is_some() {
        format!(
            "\n[Contract]({CONTRACT_FILE}): the rules. [Gates]({GATES_FILE}): what is checked.\n"
        )
    } else {
        format!("\n[Contract]({CONTRACT_FILE}): the rules, the settings and the gates.\n")
    };
    if !rows.is_empty() {
        out.items
            .push_str("\n## Items\n\n| Item | State | Receipt |\n| --- | --- | --- |\n");
        out.items.push_str(&rows);
    }
    Ok(Some(out))
}

/// What a home page says of its list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overview {
    pub name: String,
    /// The line that counts the items.
    pub count: String,
    /// The link to the contract, and the table of the items.
    pub items: String,
}

impl Overview {
    /// The home page of a plan, or of a shift nobody has written one for yet.
    fn page(&self) -> String {
        format!("# {}\n\n{}{}", self.name, self.count, self.items)
    }

    /// `page`, a home page written earlier, with what it says of the list as that is now.
    fn over(&self, page: &str) -> String {
        if page.trim().is_empty() {
            return self.page();
        }
        let mut now = page.to_owned();
        let items = ["\n[Contract](", "\n## Items\n"]
            .iter()
            .filter_map(|opens| now.find(opens))
            .min();
        match items {
            Some(at) => now.replace_range(at..at + section_end(&now[at..]), &self.items),
            None => now = format!("{}\n{}", now.trim_end(), self.items),
        }
        let count = now.find("\n- Items: ").map(|at| at + 1);
        if let Some(at) = count {
            let line = now[at..].find('\n').map_or(now.len(), |end| at + end + 1);
            now.replace_range(at..line, &self.count);
        }
        now
    }
}

/// Where the contract's link and the table of the items, which `text` opens with, end.
fn section_end(text: &str) -> usize {
    let (mut at, mut end, mut in_table) = (0, 0, false);
    for line in text.split_inclusive('\n') {
        at += line.len();
        let row = line.starts_with('|');
        if row || line.starts_with("[Contract](") || line.trim_end() == "## Items" {
            end = at;
            in_table |= row;
        } else if in_table || !line.trim().is_empty() {
            break;
        }
    }
    end
}

/// Bring the home page of the list at `path` up to date with its files.
///
/// # Errors
/// A file could not be read or written.
pub fn home(path: &Path) -> io::Result<()> {
    // Two that finish items at once each write it; the last one reads what both did.
    for _ in 0..ATTEMPTS {
        let Some(text) = home_due(path)? else {
            return Ok(());
        };
        write::replace(&path.with_file_name(HOME_FILE), &text)?;
    }
    Ok(())
}

/// What the home page of the list at `path` is to read; `None` while it reads so already, or is no
/// page to write.
///
/// # Errors
/// A file could not be read.
pub fn home_due(path: &Path) -> io::Result<Option<String>> {
    let page = path.with_file_name(HOME_FILE);
    if page.is_there() && !is_plain_file(&page) {
        return Ok(None);
    }
    let old = fs::read_to_string(&page).unwrap_or_default();
    let text = if let Some(now) = overview(path)? {
        now.over(&old)
    } else if path.holds_file() && is_plain_file(&page) {
        one_file_home(path, &old)?
    } else {
        return Ok(None);
    };
    Ok((text != old).then_some(text))
}

/// The home page of a list kept in one file, with each item's state as the list has it now.
fn one_file_home(path: &Path, page: &str) -> io::Result<String> {
    let text = lossy(path)?;
    let listed = punch::items(&text);
    let records = nightshift_domain::shift_records::items(Some(&text));
    let done = listed
        .iter()
        .filter(|item| item.state == ItemState::Ticked)
        .count();
    let states: Vec<&str> = listed
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let record = records.get(at);
            nightshift_domain::shift_records::home_state(
                item.state,
                record.and_then(|r| r.closing),
                record.is_some_and(|r| r.moved.is_some()),
                "ticked",
            )
        })
        .collect();
    Ok(patch_item_states(page, done, listed.len(), &states))
}

/// `page` with its items count and the state of each item in its table as `states` gives them.
fn patch_item_states(page: &str, done: usize, total: usize, states: &[&str]) -> String {
    let mut out = String::new();
    let mut in_table = false;
    let mut row = 0;
    for line in page.split_inclusive('\n') {
        let mut patched = None;
        if line.starts_with("- Items: ") {
            let ending = if line.ends_with('\n') { "\n" } else { "" };
            patched = Some(format!("- Items: {done} done, {total} total{ending}"));
        } else if line.starts_with("| --- |") {
            in_table = true;
        } else if in_table && line.starts_with('|') {
            patched = states.get(row).map(|state| state_cell(line, state));
            row += 1;
        } else if !line.trim().is_empty() {
            in_table = false;
        }
        out.push_str(patched.as_deref().unwrap_or(line));
    }
    out
}

/// The cells of a table row, split on `|` that a `\` does not escape.
fn table_cells(line: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let mut start = 0;
    let bytes = line.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'|' && (at == 0 || bytes[at - 1] != b'\\') {
            cells.push(&line[start..at]);
            start = at + 1;
        }
    }
    cells.push(&line[start..]);
    cells
}

/// The table row `line` with its state cell set to `state`.
fn state_cell(line: &str, state: &str) -> String {
    let ending = if line.ends_with('\n') { "\n" } else { "" };
    let bare = line.trim_end_matches(['\r', '\n']);
    let parts = table_cells(bare);
    if parts.len() < 5 {
        return line.to_owned();
    }
    format!(
        "|{}| {state} |{}|{ending}",
        parts[1],
        parts[3..parts.len() - 1].join("|")
    )
}

/// Write the way through the list into its files: from the contract to the first item, from each
/// item to the one before it, the one after it and its receipt, from that receipt back to it, and
/// from all of them home.
///
/// # Errors
/// A file could not be read or written.
pub fn link(path: &Path) -> io::Result<()> {
    if !path.holds_file() {
        return Ok(());
    }
    if !has_item_files(path) {
        return home(path);
    }
    let folder = items_folder(path);
    let names = item_names(&folder)?;
    let receipts = receipts_beside(path);
    let texts = names
        .iter()
        .map(|name| fs::read_to_string(folder.join(name)))
        .collect::<io::Result<Vec<_>>>()?;
    let pages: Vec<Page> = names.iter().zip(&texts).map(|(n, t)| page(n, t)).collect();
    let titled = |at: usize| plain_title(&pages[at].title);
    let mut line = vec![nav::link("Home", HOME_FILE)];
    if let Some(first) = names.first() {
        let to = format!("{ITEMS_FOLDER}/{first}");
        line.push(nav::link(&format!("First item: {}", titled(0)), &to));
    }
    set_line(path, &fs::read_to_string(path)?, &line.join(" · "))?;
    for (at, name) in names.iter().enumerate() {
        let mut line = vec![
            nav::link("Home", &format!("../{HOME_FILE}")),
            nav::link("Contract", &format!("../{CONTRACT_FILE}")),
        ];
        if at > 0 {
            line.push(nav::link(&format!("← {}", titled(at - 1)), &names[at - 1]));
        }
        if let Some(next) = names.get(at + 1) {
            line.push(nav::link(&format!("{} →", titled(at + 1)), next));
        }
        if let Some(receipt) = receipt_of(&receipts, &pages[at].id) {
            line.push(nav::link("Receipt", &format!("../{receipt}")));
            lead_back(&path.with_file_name(&receipt), name)?;
        }
        set_line(&folder.join(name), &texts[at], &line.join(" · "))?;
    }
    home(path)
}

/// Give the navigation of `receipt` the way back to its item's file, `name`, in the place of the one
/// it has. A receipt with a byte that is no text is left as it is.
fn lead_back(receipt: &Path, name: &str) -> io::Result<()> {
    let text = match fs::read_to_string(receipt) {
        Err(e) if e.kind() == io::ErrorKind::InvalidData => return Ok(()),
        read => read?,
    };
    let folder = format!("](../{ITEMS_FOLDER}/");
    let own = nav::link("Item", &format!("../{ITEMS_FOLDER}/{name}"));
    let now = nav::line(&text).unwrap_or_default();
    let mut links: Vec<&str> = now.split(" · ").filter(|l| !l.is_empty()).collect();
    match links.iter().position(|l| l.contains(&folder)) {
        Some(at) => links[at] = &own,
        None => links.push(&own),
    }
    set_line(receipt, &text, &links.join(" · "))
}

/// Give the file `path`, which reads `text`, the navigation `line`. One that was edited meanwhile is
/// left for the next time.
fn set_line(path: &Path, text: &str, line: &str) -> io::Result<()> {
    let now = line_ends::kept(text, &nav::set(&text.replace("\r\n", "\n"), line));
    keep_time(path, text, &now)
}

/// Write `now` in the page `path`, which reads `text`, and leave it the time it was changed at. One
/// that was edited meanwhile stays as it is.
fn keep_time(path: &Path, text: &str, now: &str) -> io::Result<()> {
    if now != text && is_plain_file(path) && fs::read_to_string(path)? == text {
        rewrite_keeping_time(path, now)?;
    }
    Ok(())
}

/// Give every item's file its shape and the name its place, title and id give it, and write the links
/// anew: for a list somebody wrote by hand.
///
/// # Errors
/// A file could not be read, written or renamed.
pub fn tidy(path: &Path) -> io::Result<()> {
    if !has_item_files(path) || !path.holds_file() {
        return Ok(());
    }
    let folder = items_folder(path);
    let now = load(path, Reading::Strict)?;
    let (contract, written) = parts(&now.contract);
    if !written.is_empty() {
        // Items somebody wrote in the contract become files like the others, after them.
        fs::create_dir_all(&folder)?;
        for (at, item) in written.iter().enumerate() {
            let item_file = folder.join(item.file_name(now.items.len() + at + 1));
            write::replace(&item_file, &item.text())?;
        }
        write::replace(path, &dressed(&now.contract, &contract))?;
    }
    for item in now.items.iter().filter(|i| is_pasted(&i.text)) {
        write::replace(
            &folder.join(&item.name),
            &page(&item.name, &item.text).text(),
        )?;
    }
    let names: Vec<(String, String)> = now
        .items
        .iter()
        .enumerate()
        .map(|(at, i)| (i.name.clone(), page(&i.name, &i.text).file_name(at + 1)))
        .filter(|(old, new)| old != new)
        .collect();
    rename(&folder, names.clone())?;
    follow(path, &names)?;
    link(path)
}

/// The item of `all` that `want` names by its id, its number or its whole label; `None` when none
/// does.
fn named<'a>(all: &'a [Block], want: &str) -> Result<Option<&'a Block>, String> {
    let mut found = all.iter().filter(|b| punch::names(&b.label, &b.id, want));
    let first = found.next();
    if found.next().is_some() {
        return Err(format!(
            "{want} names more than one item of the list; name the item by its id"
        ));
    }
    Ok(first)
}

/// That `want` names one item of the list `text`.
///
/// # Errors
/// It names none, with the items there are, or more than one.
pub fn names_one(text: &str, want: &str) -> Result<(), String> {
    match named(&carry::blocks(text), want)? {
        Some(_) => Ok(()),
        None => Err(punch::no_item(text, want)),
    }
}

/// Close the item `want` names in the list at `path` without it being worked, as of the day `date`:
/// its label, or `None` when there is nothing to close, because the list has no such item any more or
/// the item is done or closed already.
///
/// # Errors
/// `want` names more than one item, or the list cannot be read or written.
pub fn close_item(
    path: &Path,
    want: &str,
    closing: Closing,
    date: &str,
) -> Result<Option<String>, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    let gave_up = format!("{} changed each time it was read", path.display());
    attempted(gave_up, || {
        let text = read(path).map_err(failed)?;
        let all = carry::blocks(&text);
        let open =
            named(&all, want)?.filter(|b| b.state != ItemState::Ticked && b.closing().is_none());
        let Some(block) = open else {
            return Ok(Attempt::Done(None));
        };
        let now = carry::with_note(&text, block, &item_closing::note(closing, date));
        match revise(path, &text, &now).map_err(failed)? {
            Revised::Done => Ok(Attempt::Done(Some(block.label.clone()))),
            Revised::Changed => Ok(Attempt::Again),
        }
    })
}

/// Mark the open item `want` of a paused shift as already done by the owner, as of the day `date`.
/// Its box stays as it was; a line under it says the owner marked it and when.
///
/// # Errors
/// `want` names more than one item, or the list cannot be read or written.
pub fn mark_already_done(path: &Path, want: &str, date: &str) -> Result<Option<String>, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    let gave_up = format!("{} changed each time it was read", path.display());
    attempted(gave_up, || {
        let text = read(path).map_err(failed)?;
        let all = carry::blocks(&text);
        let open =
            named(&all, want)?.filter(|b| b.state != ItemState::Ticked && b.closing().is_none());
        let Some(block) = open else {
            return Ok(Attempt::Done(None));
        };
        let now = carry::with_note(&text, block, &item_closing::owner_note(date));
        match revise(path, &text, &now).map_err(failed)? {
            Revised::Done => Ok(Attempt::Done(Some(block.label.clone()))),
            Revised::Changed => Ok(Attempt::Again),
        }
    })
}

/// Take back the owner's mark of the item `want`, until the shift is archived. The item is open
/// work again.
///
/// # Errors
/// `want` names more than one item, or the list cannot be read or written.
pub fn take_back_mark(path: &Path, want: &str) -> Result<Option<String>, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    let gave_up = format!("{} changed each time it was read", path.display());
    attempted(gave_up, || {
        let text = read(path).map_err(failed)?;
        let all = carry::blocks(&text);
        let marked = named(&all, want)?.filter(|b| item_closing::owner_marked(&b.body()));
        let Some(block) = marked else {
            return Ok(Attempt::Done(None));
        };
        let now = carry::without_owner_mark(&text, block);
        match revise(path, &text, &now).map_err(failed)? {
            Revised::Done => Ok(Attempt::Done(Some(block.label.clone()))),
            Revised::Changed => Ok(Attempt::Again),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ns-list-{name}-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    const LIST: &str = "# Punch List — Night\n\nRules.\n\n## Items\n\n\
        - [ ] **1. One.** <!-- id: aaa1 -->\n  - First.\n\n\
        - [ ] **2. Two.** <!-- id: bbb2 -->\n  - After item 1.\n\n\
        - [ ] **3. Three.** <!-- id: ccc3 -->\n";

    fn names(list: &Path) -> Vec<String> {
        item_names(&items_folder(list)).unwrap()
    }

    #[test]
    fn a_list_is_kept_in_files_and_each_change_writes_what_it_concerns() {
        let dir = scratch("change");
        let list = dir.join(CONTRACT_FILE);
        create(&list, LIST).unwrap();
        assert_eq!(read(&list).unwrap(), LIST);
        assert!(!dir.join("punch-list.md").exists());
        assert_eq!((count(&list, ' '), count(&list, 'x')), (Some(3), Some(0)));
        let two = items_folder(&list).join("02-two-bbb2.md");
        let untouched = fs::read(&two).unwrap();

        // Two agents read the list, and each ticks its own item.
        let first = punch::set_box(LIST, "1. One.", 'x');
        let third = punch::set_box(LIST, "3. Three.", 'x');
        assert_eq!(revise(&list, LIST, &first).unwrap(), Revised::Done);
        assert_eq!(revise(&list, LIST, &third).unwrap(), Revised::Done);
        assert_eq!((count(&list, ' '), count(&list, 'x')), (Some(1), Some(2)));
        assert_eq!(fs::read(&two).unwrap(), untouched);

        // One of them says something else about an item the other has changed.
        let other = LIST.replace("  - First.", "  - Other words.");
        assert_eq!(revise(&list, LIST, &other).unwrap(), Revised::Changed);
        assert_eq!(count(&list, 'x'), Some(2));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_files_and_the_links_follow_an_item_that_moves_or_goes() {
        let dir = scratch("order");
        let list = dir.join(CONTRACT_FILE);
        create(&list, LIST).unwrap();
        fs::create_dir_all(dir.join("receipts")).unwrap();
        let receipt = dir.join("receipts/03-three-ccc3.md");
        fs::write(
            &receipt,
            "# 3. Three\n\n[Item](../items/03-three-ccc3.md#x)\n",
        )
        .unwrap();
        let moved = "# Punch List — Night\n\nRules.\n\n## Items\n\n\
            - [ ] **3. Three.** <!-- id: ccc3 -->\n\n\
            - [ ] **1. One.** <!-- id: aaa1 -->\n  - First.\n";
        assert_eq!(revise(&list, LIST, moved).unwrap(), Revised::Done);
        assert_eq!(read(&list).unwrap(), moved);
        assert_eq!(names(&list), ["01-three-ccc3.md", "02-one-aaa1.md"]);
        assert!(fs::read_to_string(&receipt)
            .unwrap()
            .contains("](../items/01-three-ccc3.md#x)"));
        let three = fs::read_to_string(items_folder(&list).join("01-three-ccc3.md")).unwrap();
        for link in [
            "](../README.md)",
            "](../contract.md)",
            "](02-one-aaa1.md)",
            "](../receipts/03-three-ccc3.md)",
        ] {
            assert!(three.contains(link), "{link} in {three}");
        }
        assert!(fs::read_to_string(&list)
            .unwrap()
            .contains("](items/01-three-ccc3.md)"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_item_whose_state_is_gone_holds_the_count() {
        let dir = scratch("damage");
        let list = dir.join(CONTRACT_FILE);
        create(&list, LIST).unwrap();
        let one = items_folder(&list).join("01-one-aaa1.md");
        fs::write(&one, "# 1. One.\n\n- First.\n").unwrap();
        assert_eq!(count(&list, ' '), None);
        assert!(unread(&list).unwrap().why.contains("items/01-one-aaa1.md"));
        fs::write(&one, b"# 1. One.\n\n- [x] Done\n\xff\n").unwrap();
        assert_eq!(count(&list, ' '), None);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(count(&list, ' '), Some(0));
    }

    #[test]
    fn a_list_written_by_hand_gets_its_names_and_its_links() {
        let dir = scratch("hand");
        let list = dir.join(CONTRACT_FILE);
        fs::create_dir_all(items_folder(&list)).unwrap();
        fs::write(
            &list,
            "# Punch List — Night\n\n## Items\n\n- [ ] Two\n  - Words.\n",
        )
        .unwrap();
        fs::write(items_folder(&list).join("1.md"), "# One\n\n- [ ] Done\n").unwrap();
        tidy(&list).unwrap();
        assert_eq!(names(&list), ["01-one.md", "02-two.md"]);
        assert_eq!(
            read(&list).unwrap(),
            "# Punch List — Night\n\n## Items\n\n- [ ] **One**\n\n- [ ] **Two**\n  - Words.\n"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
