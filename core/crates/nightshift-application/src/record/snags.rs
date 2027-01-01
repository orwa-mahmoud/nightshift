//! The snags of a shift and of the project: a file for each in the folder beside their log, and the
//! log as the page that leads to them. A bullet typed below the log's rule is a snag too, and gets
//! its file when the page is drawn.

use crate::system::fs::OnDisk as _;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::finding::{self, LoggedFinding};
use nightshift_domain::punch::{self, Item};
use nightshift_domain::snag::{self, Snag, FOLDER};
use nightshift_domain::{carry, decision, helpers, inbox, record};

use crate::project::paths::shown as shown_path;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_folder;
use crate::record::decision_pages::{drawn, opened, table};
use crate::record::decisions::{item_label, item_words, shift_name};
use crate::record::decisions_table::{cell, link, Rows};
use crate::record::shared_text::kept;
use crate::record::{named_files, record_files, trail};
use crate::system::clock::{local_now, today, Precision};
use crate::system::lock::{PidLock, LONG_WAIT};
use crate::system::write;

/// The logs a project keeps: a shift's and its own.
const LOGS: [&str; 2] = ["snag-log", "project-snag-log"];

/// One snag that has a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filed {
    pub file: PathBuf,
    pub id: String,
    pub snag: Snag,
}

/// One finding of a log, with the file that holds its words: its own, or the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logged {
    pub finding: LoggedFinding,
    pub file: PathBuf,
    /// The item its file says it was found on, as a person reads it; empty for a bullet.
    pub item: String,
    /// The id it had before it got its file; empty for a bullet.
    pub before: String,
}

/// The folder that holds the files of the log at `log`.
#[must_use]
pub fn folder(log: &Path) -> PathBuf {
    log.with_file_name(FOLDER)
}

/// `text`, words of a file in [`folder`], with its links written for the log at `log`.
fn in_log(log: &Path, text: &str) -> String {
    let inside = |path: &Path| shown_path(path).trim_start_matches('/').to_owned();
    let to = inside(log.parent().unwrap_or(log));
    trail::relinked(text, &inside(&folder(log)), &to)
}

/// Whether the file at `path` holds one snag, and is no log.
#[must_use]
pub fn is_own_file(path: &Path) -> bool {
    path.parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == FOLDER)
}

/// The id of the snag at `file`, whose text is `text`.
fn id_of(file: &Path, text: &str) -> String {
    let name = file
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    Some(record::get(text, "id"))
        .filter(|id| !id.is_empty())
        .or_else(|| decision::file_id(&name))
        .unwrap_or_else(|| name.trim_end_matches(".md").to_owned())
}

/// The snags of the log at `log` that have a file, the oldest first.
///
/// # Errors
/// A file cannot be read.
pub fn filed(log: &Path) -> io::Result<Vec<Filed>> {
    let dir = folder(log);
    let mut out = Vec::new();
    if !is_plain_folder(&dir) {
        return Ok(out);
    }
    for file in named_files::files(&dir) {
        let Some(text) = record_files::text(&file)? else {
            continue;
        };
        if let Some(snag) = Snag::read(&text) {
            let id = id_of(&file, &text);
            out.push(Filed { file, id, snag });
        }
    }
    out.sort_by(|a, b| a.snag.created.cmp(&b.snag.created));
    Ok(out)
}

/// Every finding of the log at `log`, which people call `name`: those with a file first, then the
/// bullets that have none yet.
///
/// # Errors
/// The log or a file of it cannot be read.
pub fn logged(name: &str, log: &Path) -> io::Result<Vec<Logged>> {
    let mut out: Vec<Logged> = filed(log)?
        .into_iter()
        .map(|one| Logged {
            finding: one.snag.finding(&one.id),
            file: one.file,
            item: one.snag.item,
            before: one.snag.bullet,
        })
        .collect();
    let typed = record_files::text(log)?.unwrap_or_default();
    let typed = finding::logged(name, &typed).into_iter();
    out.extend(typed.map(|finding| Logged {
        finding,
        file: log.to_path_buf(),
        item: String::new(),
        before: String::new(),
    }));
    Ok(out)
}

/// As [`logged`], for a page to show: empty when it cannot be read, which is said.
#[must_use]
pub fn listed(name: &str, log: &Path) -> Vec<Logged> {
    logged(name, log).unwrap_or_else(|e| {
        eprintln!("nightshift: {} cannot be read: {e}", log.display());
        Vec::new()
    })
}

/// The log at `log` with an entry for each snag that has a file; `None` when the project keeps
/// neither the log nor a file.
///
/// # Errors
/// As [`logged`].
pub fn text(log: &Path) -> io::Result<Option<String>> {
    let own = record_files::text(log)?;
    let filed = filed(log)?;
    if own.is_none() && filed.is_empty() {
        return Ok(None);
    }
    // Entries stand below a rule.
    let mut out = own.unwrap_or_else(|| "---\n".to_owned());
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    for one in filed {
        out.push_str(&in_log(log, &one.snag.entry()));
        out.push('\n');
    }
    Ok(Some(out))
}

/// As [`text`], for a page or a count to show: empty when there is none, or when it cannot be read,
/// which is said.
#[must_use]
pub fn shown(log: &Path) -> String {
    text(log)
        .unwrap_or_else(|e| {
            eprintln!("nightshift: {} cannot be read: {e}", log.display());
            None
        })
        .unwrap_or_default()
}

/// Whether the log at `log` holds nothing to read: no snag, and no paragraph below its rule.
#[must_use]
pub fn is_empty(log: &Path) -> bool {
    let read = inbox::read(&shown(log));
    read.keys().is_empty() && read.strays().is_empty()
}

/// The log a new snag goes to: that of the shift `in_hand`, else the project's own. An earlier layout
/// keeps the one log.
pub(crate) fn log_of(site: &Site, in_hand: Option<&Site>) -> Option<PathBuf> {
    let [shift, project] = LOGS;
    match in_hand {
        Some(of) => of.path(shift),
        None => site.path(project).or_else(|| site.path(shift)),
    }
}

/// Give `snag` a file beside `log`, unless one holds it already; one that settles an open snag of
/// the same title closes that one. Where it is. The caller holds the site lock.
///
/// # Errors
/// The folder or the file could not be written.
pub fn store(site: &Site, log: &Path, snag: Snag) -> Result<PathBuf, String> {
    Folder::open(log, 1)?.store(site, log, snag)
}

/// The folder of a log while snags are stored in it: its files are read once for all of them.
struct Folder {
    dir: PathBuf,
    /// The snags with a file, the oldest first.
    known: Vec<Filed>,
    names: named_files::Names,
}

impl Folder {
    /// The folder of the log at `log`, for about `several` snags. The caller holds the site lock for
    /// as long as it uses it.
    fn open(log: &Path, several: usize) -> Result<Self, String> {
        let dir = folder(log);
        if dir.is_link() {
            return Err(format!("{} is a link", dir.display()));
        }
        let known = filed(log).map_err(|e| format!("{}: {e}", dir.display()))?;
        let names = named_files::Names::of(&dir, several);
        Ok(Self { dir, known, names })
    }

    /// As [`store`].
    fn store(&mut self, site: &Site, log: &Path, mut snag: Snag) -> Result<PathBuf, String> {
        let shift = shift_of(site, log);
        if snag.created.is_empty() {
            snag.created = local_now(Precision::Minute);
        }
        if snag.item.is_empty() || finding::is_item_name(&snag.item) {
            let found = item_of(&shift, site, &snag);
            if !found.is_empty() {
                snag.item = found;
            }
        }
        let same = self
            .known
            .iter_mut()
            .filter(|one| one.snag.title == snag.title);
        for one in same {
            if one.snag.says(&snag) {
                return Ok(one.file.clone());
            }
            if one.snag.is_open() && !snag.is_open() {
                let more =
                    Some(snag.evidence.as_str()).filter(|more| !one.snag.evidence.contains(more));
                let text = settle_with(site, &one.file, more, (&snag.done, &closed_at(&snag)))?;
                one.snag = Snag::read(&text).unwrap_or(snag);
                return Ok(one.file.clone());
            }
        }
        let dir = &self.dir;
        crate::system::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let file = self.names.new_file(site, &snag.title)?;
        let text = kept(site, &file, &snag.file(&shift));
        write::replace(&file, &text).map_err(|e| format!("writing {}: {e}", file.display()))?;
        if let Some(snag) = Snag::read(&text) {
            let at = self
                .known
                .partition_point(|one| one.snag.created <= snag.created);
            let (id, file) = (id_of(&file, &text), file.clone());
            self.known.insert(at, Filed { file, id, snag });
        }
        Ok(file)
    }
}

/// The shift the log at `log` belongs to; empty for the project's own.
fn shift_of(site: &Site, log: &Path) -> String {
    if site.path(LOGS[1]).as_deref() == Some(log) {
        String::new()
    } else {
        shift_name(site)
    }
}

fn closed_at(snag: &Snag) -> String {
    if snag.closed.is_empty() {
        today()
    } else {
        snag.closed.clone()
    }
}

/// The item among `items` that a finding was found on, by what its record calls the item, `called`,
/// else by its words, which may name the item's id, its title or its number.
#[must_use]
pub fn found_on<'a>(items: &'a [Item], called: &str, words: &str) -> Option<&'a Item> {
    let by_words = |text: &str| {
        let id = helpers::item_named(text, items);
        id.and_then(|id| items.iter().find(|item| item.id == id))
            .or_else(|| punch::numbered(items, finding::item_named(text)?))
    };
    if called.is_empty() {
        return by_words(words);
    }
    items
        .iter()
        .find(|item| item_words(&item.label) == called)
        .or_else(|| by_words(called))
}

/// The item of `shift` that `snag` was found on: the one its words name, else, for one found today, the one in hand.
fn item_of(shift: &str, site: &Site, snag: &Snag) -> String {
    if shift.is_empty() {
        return String::new();
    }
    let list = site.path("punch-list");
    let list = list.and_then(|list| crate::shift::punch_file::read(&list).ok());
    let words = format!("{} {}", snag.title, snag.evidence);
    let items = punch::items(&list.unwrap_or_default());
    if let Some(named) = found_on(&items, &snag.item, &words) {
        return item_words(&named.label);
    }
    if snag.created.starts_with(&today()) {
        item_label(site)
    } else {
        String::new()
    }
}

/// Settle the snag whose file is `file`: `done` says how, on the day `at`. Everything else in the
/// file stays as it is.
///
/// # Errors
/// The file cannot be read or written, or holds no snag.
pub fn settle(site: &Site, file: &Path, done: &str, at: &str) -> Result<(), String> {
    settle_with(site, file, None, (done, at)).map(drop)
}

/// As [`settle`], with `more` evidence below what the file says. What the file holds then.
fn settle_with(
    site: &Site,
    file: &Path,
    more: Option<&str>,
    (done, at): (&str, &str),
) -> Result<String, String> {
    let shown = file.display();
    let mut text = write::text_to_change(file).map_err(|e| format!("reading {shown}: {e}"))?;
    if let Some(more) = more {
        text = format!("{}\n\n{more}\n", text.trim_end());
    }
    let next =
        snag::settled_file(&text, done, at).ok_or_else(|| format!("{shown} holds no snag"))?;
    let next = kept(site, file, &next);
    write::replace(file, &next).map_err(|e| format!("writing {shown}: {e}"))?;
    Ok(next)
}

/// Give every bullet of the log at `log`, which people call `name`, its file: where the one of the open
/// finding `id` is. The caller holds the site lock.
///
/// # Errors
/// The log could not be read or written, or no longer has the bullet.
pub fn give_file(site: &Site, log: &Path, (name, id): (&str, &str)) -> Result<PathBuf, String> {
    let gone = || format!("no open finding {id}");
    let text = write::text_to_change(log).map_err(|e| format!("reading {}: {e}", log.display()))?;
    let words = finding::words_of(name, &text, id).ok_or_else(gone)?;
    let here = log.parent().unwrap_or(log);
    let snag = Snag::of_entry(&trail::moved(site, &words, here, &folder(log)));
    draw_held(site, log)?;
    let known = filed(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let own = known.into_iter().find(|one| one.snag.says(&snag));
    own.map(|one| one.file).ok_or_else(gone)
}

/// Add `snag` to the log of the shift `in_hand`, or the project's own with none, under the site lock,
/// and draw that log's page. A page that cannot be drawn leaves the snag in place.
///
/// # Errors
/// This layout keeps no log, the lock is busy, or the snag could not be written.
pub fn add(site: &Site, in_hand: Option<&Site>, snag: Snag) -> Result<PathBuf, String> {
    let log = log_of(site, in_hand).ok_or("this workspace keeps no snag log")?;
    let lock = site.path("lock").ok_or("no lock path")?;
    let _held = PidLock::acquire(&lock, LONG_WAIT).ok_or("the site lock is held")?;
    let site = in_hand.unwrap_or(site);
    let file = store(site, &log, snag)?;
    if let Err(why) = draw_held(site, &log) {
        eprintln!("ns: {} was not drawn again: {why}", log.display());
    }
    Ok(file)
}

/// The table that leads to the snags beside `log` and the `more` that get their files there: the open
/// ones first, then the newest. Empty when there is none.
///
/// # Errors
/// A snag cannot be read.
pub fn index(log: &Path, more: &[Filed]) -> io::Result<String> {
    let dir = folder(log);
    let at = |file: &Path| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        format!("{FOLDER}/{name}")
    };
    let day = |at: &str| at.chars().take(10).collect::<String>();
    let mut rows: Vec<(bool, String, String)> = filed(log)?
        .iter()
        .chain(more)
        .map(|one| {
            let Snag {
                title,
                item,
                created,
                ..
            } = &one.snag;
            let status = one
                .snag
                .settled()
                .unwrap_or_else(|| one.snag.status.clone());
            let line = format!(
                "| {} | {} | {} | {} |",
                link(title, &at(&one.file)),
                cell(&in_log(log, &finding::on_one_line(&status))),
                cell(item),
                day(created)
            );
            (one.snag.is_open(), created.clone(), line)
        })
        .collect();
    for file in named_files::files(&dir) {
        let text = record_files::text(&file)?.unwrap_or_default();
        if let Some(gone) = text.lines().find_map(carry::read_reference) {
            let line = format!(
                "| {} | carried forward |  | {} |",
                link(&gone.title, &at(&file)),
                gone.date
            );
            rows.push((false, gone.date, line));
        }
    }
    rows.sort_by(|a, b| (b.0, &b.1).cmp(&(a.0, &a.1)));
    if rows.is_empty() {
        return Ok(String::new());
    }
    let rows = Rows {
        lines: rows.into_iter().map(|(_, _, line)| line).collect(),
        ..Rows::default()
    };
    Ok(table(&["Snag", "Status", "Item", "Found"], &rows))
}

/// The log at `log` as the page that leads to its snags, each bullet typed below its rule in a file
/// of its own first. The caller holds the site lock.
///
/// # Errors
/// A snag or the page could not be read or written.
pub fn draw_held(site: &Site, log: &Path) -> Result<(), String> {
    if log.is_link() || !(log.holds_file() || folder(log).holds_folder()) {
        return Ok(());
    }
    drawn(log, |text| {
        let mut gone = Vec::new();
        let name = shift_of(site, log);
        let here = log.parent().unwrap_or(log);
        let read = inbox::read(text);
        let typed: Vec<_> = read.placed().collect();
        let mut files = None;
        for (line, entry) in &typed {
            let mut snag = Snag::of_entry(&trail::moved(site, entry, here, &folder(log)));
            if snag.title.is_empty() {
                continue;
            }
            snag.bullet = finding::id_of(&name, entry);
            if files.is_none() {
                files = Some(Folder::open(log, typed.len())?);
            }
            if let Some(files) = &mut files {
                files.store(site, log, snag)?;
            }
            gone.push(*line);
        }
        let table = index(log, &[]).map_err(|e| format!("{}: {e}", log.display()))?;
        Ok(opened(site, log, &snag::page(text, &gone, &table)))
    })
}

/// The log of the shift `site` stands at and the project's own, each drawn as [`draw_held`] draws it,
/// under the site lock.
///
/// # Errors
/// As [`draw_held`], or the lock is busy.
pub fn draw(site: &Site) -> Result<(), String> {
    let of_shift = site.selected_shift().is_some();
    let logs: Vec<PathBuf> = LOGS
        .iter()
        .filter(|key| of_shift || **key != LOGS[0])
        .filter_map(|key| site.path(key))
        .collect();
    if logs.is_empty() {
        return Ok(());
    }
    let lock = site.path("lock").ok_or("no lock path")?;
    let _held = PidLock::acquire(&lock, LONG_WAIT).ok_or("the site lock is held")?;
    logs.iter().try_for_each(|log| draw_held(site, log))
}
