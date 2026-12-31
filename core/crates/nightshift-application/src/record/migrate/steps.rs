//! The steps an apply takes, the journal that holds them until the last one is taken, and the disk
//! they change.
//!
//! Every step is worked out before the first change, from the state folder as it is then, and the
//! journal holds them all. Each step changes the disk by one rename, or sees that its work is done
//! and goes on, so an apply cut short anywhere is finished by taking the journal's steps again.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::migrate::{Record, OLD_RECORDS_GUIDE};
use serde_json::{json, Value};

use super::documents::{at, drop_key, rename_key};
use super::ignore::{held, holding, released, swapped, Swap};
use super::{entry, ls};
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::system::open_files::patiently;

/// What the name of the file a write is prepared in ends with, beside the journal's own name.
const PREPARED: &str = ".new";

/// One setting's change: the block or key that takes a new name, or goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Setting {
    Rename(String, String),
    /// A repeat of the second name's value.
    Drop(String, String),
    Retire(String),
}

/// One line of a file written again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Line {
    pub(super) at: usize,
    pub(super) old: String,
    pub(super) new: String,
}

/// What a new file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Holds {
    /// A decision a filed shift's list held.
    Decision,
    /// A snag a log held.
    Snag,
    Other,
}

/// One step of an apply. Paths are relative to the state folder, as they are when the step's turn
/// comes; a catalog entry of the user's own folder is written whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step {
    /// A rename; `sort` says it is a catalog entry that finds its folder.
    Move {
        from: String,
        to: String,
        sort: bool,
    },
    /// A new file, and which record of a list it `holds`.
    Write {
        file: String,
        text: String,
        holds: Holds,
    },
    Prune(String),
    Settings {
        file: String,
        changes: Vec<Setting>,
    },
    /// Lines of a record written again; `after` is the digest of the file once they are.
    Edit {
        file: String,
        after: String,
        lines: Vec<Line>,
    },
    /// A list or a log, whose text has the digest `was`, written as the page of its decisions or
    /// snags, each in a file of its own by then.
    Page {
        file: String,
        was: String,
        text: String,
    },
    /// A list kept in one file, written as the contract and the items `files` name beside it. It goes
    /// once they hold every line of it.
    Split {
        file: String,
        files: Vec<String>,
    },
    /// A contract of an earlier version, left with only the person's words: its gates and who works it go
    /// to files beside it.
    Contract(String),
    /// A symbolic link pointed at its target's new place.
    Point {
        link: String,
        old: String,
        new: String,
    },
    Schema {
        file: String,
        old: String,
        new: String,
    },
    Ignore {
        file: String,
        swaps: Vec<Swap>,
        add: Vec<String>,
    },
}

/// Everything an apply does, as its journal holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Steps {
    pub(super) list: Vec<Step>,
    /// The ignore file that keeps every record out of Git until the steps are taken, when the
    /// project has private ones.
    pub(super) hold: Option<String>,
    /// The state-version written last.
    pub(super) marker: Option<u32>,
}

/// The state folder an apply changes, one change at a time.
pub(super) struct Disk<'a> {
    root: &'a Path,
    /// Where the journal is kept; a write is prepared beside it.
    journal: PathBuf,
    /// How many more changes the disk takes; `None`, outside a test, for as many as there are.
    left: Cell<Option<usize>>,
}

impl<'a> Disk<'a> {
    pub(super) fn new(root: &'a Path, journal: &str) -> Self {
        Self {
            root,
            journal: root.join(journal),
            left: Cell::new(None),
        }
    }

    /// A disk that takes `changes` changes and then fails, as if the process had ended there.
    #[cfg(test)]
    pub(super) fn cut_after(root: &'a Path, journal: &str, changes: usize) -> Self {
        let disk = Self::new(root, journal);
        disk.left.set(Some(changes));
        disk
    }

    /// How many more changes a disk made by [`Disk::cut_after`] takes.
    #[cfg(test)]
    pub(super) fn left(&self) -> Option<usize> {
        self.left.get()
    }

    /// Make one change.
    pub(super) fn change(&self, act: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        if let Some(left) = self.left.get() {
            if left == 0 {
                return Err(io::Error::other("the disk takes no more changes"));
            }
            self.left.set(Some(left - 1));
        }
        act()
    }

    pub(super) fn abs(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn make_parent(&self, path: &Path) -> io::Result<()> {
        match path.parent().filter(|p| !p.holds_folder()) {
            Some(parent) => self.change(|| fs::create_dir_all(parent)),
            None => Ok(()),
        }
    }

    /// Where a write is prepared. It is at the top of the state folder, where nothing but the
    /// next write can find it.
    fn prepared(&self) -> PathBuf {
        let mut name = self.journal.as_os_str().to_owned();
        name.push(PREPARED);
        PathBuf::from(name)
    }

    /// Put `text` at `path`, whole or not at all, with the permissions of the file it replaces.
    fn put(&self, path: &Path, text: &str) -> io::Result<()> {
        use std::io::Write as _;
        if path.is_link() {
            return Err(io::Error::other(format!(
                "{} is a link; Nightshift writes no file through a link",
                path.display()
            )));
        }
        self.make_parent(path)?;
        let prepared = self.prepared();
        self.change(|| {
            crate::system::write::drop_path(&prepared)?;
            let mut file = fs::File::create(&prepared)?;
            file.write_all(text.as_bytes())?;
            if let Ok(meta) = fs::metadata(path) {
                fs::set_permissions(&prepared, meta.permissions())?;
            }
            file.sync_all()
        })?;
        self.change(|| patiently(|| fs::rename(&prepared, path)))
    }

    fn point(&self, link: &Path, target: &str) -> io::Result<()> {
        let prepared = self.prepared();
        self.change(|| {
            crate::system::write::drop_path(&prepared)?;
            fs::symlink(target, &prepared)
        })?;
        self.change(|| fs::rename(&prepared, link))
    }

    /// The text of the file at `rel`; `None`, said on the error stream, when it is gone.
    pub(super) fn text(&self, rel: &str) -> io::Result<Option<String>> {
        match fs::read_to_string(self.abs(rel)) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                eprintln!("migrate-state: {rel} is gone since the first apply; it is passed over");
                Ok(None)
            }
            Err(e) => Err(io::Error::new(e.kind(), format!("reading {rel}: {e}"))),
        }
    }

    pub(super) fn write(&self, rel: &str, text: &str) -> io::Result<()> {
        self.put(&self.abs(rel), text)
            .map_err(|e| io::Error::new(e.kind(), format!("writing {rel}: {e}")))
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let (src, dst) = (self.abs(from), self.abs(to));
        if !entry(&src) {
            return Ok(());
        }
        let failed = |e: io::Error| io::Error::new(e.kind(), format!("moving {from} to {to}: {e}"));
        if entry(&dst) && !(is_plain_file(&src) && is_empty_file(&dst)) {
            if is_plain_folder(&src) && is_plain_folder(&dst) && ls(&dst).is_empty() {
                self.change(|| fs::remove_dir(&dst)).map_err(failed)?;
            } else {
                return Err(io::Error::other(format!(
                    "{from} and {to} are both there and differ; {OLD_RECORDS_GUIDE}"
                )));
            }
        }
        self.make_parent(&dst).map_err(failed)?;
        self.change(|| patiently(|| fs::rename(&src, &dst)))
            .map_err(failed)
    }
}

/// Whether a plain file with nothing in it is at `path`: one that loses nothing by giving way.
pub(super) fn is_empty_file(path: &Path) -> bool {
    is_plain_file(path) && fs::metadata(path).is_ok_and(|m| m.len() == 0)
}

/// Whether two plain files hold the same bytes, so one may take the other's place.
pub(super) fn same_file(a: &Path, b: &Path) -> bool {
    is_plain_file(a)
        && is_plain_file(b)
        && fs::read(a).is_ok_and(|x| fs::read(b).is_ok_and(|y| x == y))
}

/// The settings file `doc` with `changes` made; a change already made is passed over.
fn set(doc: &mut Value, changes: &[Setting]) {
    for change in changes {
        match change {
            Setting::Rename(old, new) => {
                if at(doc, new).is_none() {
                    rename_key(doc, old, new);
                }
            }
            Setting::Drop(old, new) => {
                if at(doc, new).is_some() {
                    drop_key(doc, old);
                }
            }
            Setting::Retire(key) => drop_key(doc, key),
        }
    }
}

/// `text` with `lines` written again, each where the plan saw it, else where the line now is. A
/// line no longer there is left as it was written since.
fn edited(text: &str, after: &str, lines: &[Line]) -> Option<String> {
    if nightshift_domain::digest::sha256_hex(text.as_bytes()) == after {
        return None;
    }
    let mut now: Vec<&str> = text.split('\n').collect();
    for line in lines {
        let found = if now.get(line.at) == Some(&line.old.as_str()) {
            Some(line.at)
        } else {
            now.iter().position(|l| *l == line.old)
        };
        if let Some(at) = found {
            now[at] = &line.new;
        }
    }
    let now = now.join("\n");
    (now != text).then_some(now)
}

impl Step {
    /// Take the step; one already taken changes nothing.
    fn take(&self, disk: &Disk<'_>) -> io::Result<()> {
        match self {
            Self::Move { from, to, .. } => disk.rename(from, to),
            Self::Write { file, text, .. } => {
                if entry(&disk.abs(file)) {
                    return Ok(());
                }
                disk.write(file, text)
            }
            Self::Prune(dir) => {
                let path = disk.abs(dir);
                if !is_plain_folder(&path) || !ls(&path).is_empty() {
                    return Ok(());
                }
                disk.change(|| fs::remove_dir(&path)).map_err(|e| {
                    io::Error::new(e.kind(), format!("removing the empty folder {dir}: {e}"))
                })
            }
            Self::Point { link, old, new } => {
                let path = disk.abs(link);
                if fs::read_link(&path).is_ok_and(|t| t.to_string_lossy() == *old) {
                    return disk.point(&path, new).map_err(|e| {
                        io::Error::new(e.kind(), format!("pointing {link} at {new}: {e}"))
                    });
                }
                Ok(())
            }
            Self::Edit { file, .. } => {
                let Some(now) = disk.text(file)?.map_or(Ok(None), |t| self.written(&t))? else {
                    return Ok(());
                };
                let changed = fs::metadata(disk.abs(file))?.modified()?;
                disk.write(file, &now)?;
                // A link pointed at a new place is no change to what the record says.
                disk.change(|| {
                    fs::File::options()
                        .write(true)
                        .open(disk.abs(file))?
                        .set_modified(changed)
                })
            }
            Self::Settings { file, .. } | Self::Schema { file, .. } => match disk.text(file)? {
                Some(text) => self
                    .written(&text)?
                    .map_or(Ok(()), |now| disk.write(file, &now)),
                None => Ok(()),
            },
            Self::Page { file, text, .. } => {
                let Some(found) = disk.text(file)? else {
                    return Ok(());
                };
                match self.written(&found)? {
                    Some(page) => disk.write(file, &page),
                    None if found == *text => Ok(()),
                    None => {
                        eprintln!("migrate-state: {file} was written since the first apply and stays as it is; the records it listed are in files of their own beside it");
                        Ok(())
                    }
                }
            }
            Self::Split { file, .. } => super::split::take(disk, file),
            Self::Contract(file) => super::own_words::take(disk, file),
            Self::Ignore { file, .. } => {
                let path = disk.abs(file);
                let text = if entry(&path) {
                    fs::read_to_string(&path)?
                } else {
                    String::new()
                };
                self.written(&text)?
                    .map_or(Ok(()), |now| disk.write(file, &now))
            }
        }
    }

    /// What the file this step writes again reads once it does; `None` when nothing is left to
    /// change in `text`.
    fn written(&self, text: &str) -> io::Result<Option<String>> {
        Ok(match self {
            Self::Settings { file, changes } => {
                let read = |text: &str| {
                    serde_json::from_str::<Value>(text)
                        .map_err(|e| io::Error::other(format!("{file} is not JSON: {e}")))
                };
                let was = read(text)?;
                let mut doc = was.clone();
                set(&mut doc, changes);
                (doc != was).then(|| format!("{}\n", nightshift_domain::json::pretty(&doc)))
            }
            Self::Edit { after, lines, .. } => edited(text, after, lines),
            Self::Page {
                was, text: page, ..
            } => (nightshift_domain::digest::sha256_hex(text.as_bytes()) == *was)
                .then(|| page.clone()),
            Self::Schema { old, new, .. } => {
                Some(replace_schema(text, old, new)).filter(|now| now != text)
            }
            Self::Ignore { swaps, add, .. } => {
                let now = swapped(&released(text), swaps, add);
                let now = if held(text) { holding(&now) } else { now };
                (now != text).then_some(now)
            }
            Self::Move { .. }
            | Self::Write { .. }
            | Self::Prune(_)
            | Self::Split { .. }
            | Self::Contract(_)
            | Self::Point { .. } => None,
        })
    }

    /// Whether the step still has something to do in the state folder `root`.
    fn pending(&self, root: &Path) -> bool {
        match self {
            Self::Move { from: file, .. } | Self::Split { file, .. } => entry(&root.join(file)),
            Self::Contract(file) => super::own_words::is_left(root, file),
            Self::Write { file, .. } => !entry(&root.join(file)),
            Self::Prune(dir) => is_plain_folder(&root.join(dir)),
            Self::Point { link, old, .. } => {
                fs::read_link(root.join(link)).map_or(true, |t| t.to_string_lossy() == *old)
            }
            Self::Settings { file, .. }
            | Self::Edit { file, .. }
            | Self::Page { file, .. }
            | Self::Schema { file, .. }
            | Self::Ignore { file, .. } => fs::read_to_string(root.join(file))
                .ok()
                // A file still at its old place, or that cannot be read, is written when it can be.
                .is_none_or(|text| self.written(&text).map_or(true, |now| now.is_some())),
        }
    }

    /// The step as the records an owner reads.
    fn records(&self) -> Vec<Record> {
        match self.clone() {
            Self::Move {
                from,
                to,
                sort: true,
            } => vec![Record::Sort(from, to)],
            Self::Move { from, to, .. } => vec![Record::Move(from, to)],
            Self::Write {
                file,
                text,
                holds: Holds::Decision,
            } => vec![Record::Decision(file, text)],
            Self::Write {
                file,
                text,
                holds: Holds::Snag,
            } => vec![Record::Snag(file, text)],
            Self::Write { file, text, .. } => vec![Record::Write(file, text)],
            Self::Prune(dir) => vec![Record::Prune(dir)],
            Self::Settings { file, changes } => changes
                .into_iter()
                .map(|c| match c {
                    Setting::Rename(old, new) => Record::Rename(file.clone(), old, new),
                    Setting::Drop(old, new) => Record::Drop(file.clone(), old, new),
                    Setting::Retire(key) => Record::Retire(file.clone(), key),
                })
                .collect(),
            Self::Edit { file, lines, .. } => lines
                .into_iter()
                .map(|l| Record::Line(file.clone(), l.old, l.new))
                .collect(),
            Self::Page { file, .. } => vec![Record::Page(file)],
            Self::Split { file, files } => vec![Record::Split(file, files)],
            Self::Contract(file) => vec![Record::Contract(
                file,
                "its gates and who works it go to files of their own".to_owned(),
            )],
            Self::Point { link, old, new } => vec![Record::Point(link, old, new)],
            Self::Schema { file, old, new } => vec![Record::Schema(file, old, new)],
            Self::Ignore { file, swaps, add } => swaps
                .into_iter()
                .filter(|s| s.new != s.old)
                .map(|s| {
                    if s.keep {
                        Record::Ignore(file.clone(), s.new)
                    } else {
                        Record::Line(file.clone(), s.old, s.new)
                    }
                })
                .chain(add.into_iter().map(|l| Record::Ignore(file.clone(), l)))
                .collect(),
        }
    }

    fn json(&self) -> Value {
        match self {
            Self::Move { from, to, sort } => json!(["move", from, to, sort]),
            Self::Write { file, text, holds } => json!([
                "write",
                file,
                text,
                match holds {
                    Holds::Decision => json!(true),
                    Holds::Snag => json!("snag"),
                    Holds::Other => json!(false),
                }
            ]),
            Self::Prune(dir) => json!(["prune", dir]),
            Self::Settings { file, changes } => {
                let changes: Vec<Value> = changes
                    .iter()
                    .map(|c| match c {
                        Setting::Rename(old, new) => json!(["rename", old, new]),
                        Setting::Drop(old, new) => json!(["drop", old, new]),
                        Setting::Retire(key) => json!(["retire", key]),
                    })
                    .collect();
                json!(["settings", file, changes])
            }
            Self::Edit { file, after, lines } => {
                let lines: Vec<Value> = lines.iter().map(|l| json!([l.at, l.old, l.new])).collect();
                json!(["edit", file, after, lines])
            }
            Self::Page { file, was, text } => json!(["page", file, was, text]),
            Self::Split { file, files } => json!(["split", file, files]),
            Self::Contract(file) => json!(["contract", file]),
            Self::Point { link, old, new } => json!(["point", link, old, new]),
            Self::Schema { file, old, new } => json!(["schema", file, old, new]),
            Self::Ignore { file, swaps, add } => {
                let swaps: Vec<Value> = swaps
                    .iter()
                    .map(|s| json!([s.old, s.new, s.keep]))
                    .collect();
                json!(["ignore", file, swaps, add])
            }
        }
    }

    fn from_json(v: &Value) -> Option<Self> {
        let text = |v: &Value, i: usize| v.get(i)?.as_str().map(str::to_owned);
        Some(match v.get(0)?.as_str()? {
            "move" => Self::Move {
                from: text(v, 1)?,
                to: text(v, 2)?,
                sort: v.get(3)?.as_bool()?,
            },
            "write" => Self::Write {
                file: text(v, 1)?,
                text: text(v, 2)?,
                holds: match v.get(3) {
                    Some(Value::Bool(true)) => Holds::Decision,
                    Some(Value::String(what)) if what == "snag" => Holds::Snag,
                    // A journal an earlier version wrote says nothing of it.
                    _ => Holds::Other,
                },
            },
            "prune" => Self::Prune(text(v, 1)?),
            "settings" => Self::Settings {
                file: text(v, 1)?,
                changes: each(v.get(2)?, |c| {
                    Some(match c.get(0)?.as_str()? {
                        "rename" => Setting::Rename(text(c, 1)?, text(c, 2)?),
                        "drop" => Setting::Drop(text(c, 1)?, text(c, 2)?),
                        "retire" => Setting::Retire(text(c, 1)?),
                        _ => return None,
                    })
                })?,
            },
            "edit" => Self::Edit {
                file: text(v, 1)?,
                after: text(v, 2)?,
                lines: each(v.get(3)?, |l| {
                    Some(Line {
                        at: usize::try_from(l.get(0)?.as_u64()?).ok()?,
                        old: text(l, 1)?,
                        new: text(l, 2)?,
                    })
                })?,
            },
            "page" => Self::Page {
                file: text(v, 1)?,
                was: text(v, 2)?,
                text: text(v, 3)?,
            },
            "split" => Self::Split {
                file: text(v, 1)?,
                files: each(v.get(2)?, |f| f.as_str().map(str::to_owned))?,
            },
            "contract" => Self::Contract(text(v, 1)?),
            "point" => Self::Point {
                link: text(v, 1)?,
                old: text(v, 2)?,
                new: text(v, 3)?,
            },
            "schema" => Self::Schema {
                file: text(v, 1)?,
                old: text(v, 2)?,
                new: text(v, 3)?,
            },
            "ignore" => Self::Ignore {
                file: text(v, 1)?,
                swaps: each(v.get(2)?, |s| {
                    Some(Swap {
                        old: text(s, 0)?,
                        new: text(s, 1)?,
                        keep: s.get(2)?.as_bool()?,
                    })
                })?,
                add: each(v.get(3)?, |l| l.as_str().map(str::to_owned))?,
            },
            _ => return None,
        })
    }
}

/// Every entry of the list `v` as `read` makes it; `None` when one cannot be read.
fn each<T>(v: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    v.as_array()?.iter().map(read).collect()
}

impl Steps {
    /// The steps the journal at `file` holds, `None` when no apply was cut short.
    ///
    /// # Errors
    /// The journal is there but cannot be read.
    pub(super) fn journaled(file: &Path) -> Result<Option<Self>, String> {
        if !entry(file) {
            return Ok(None);
        }
        let unreadable = |why: &str| {
            format!(
                "{} holds the steps of an apply that stopped part way and cannot be read: {why}",
                file.display()
            )
        };
        let text = fs::read_to_string(file).map_err(|e| unreadable(&e.to_string()))?;
        let doc: Value = serde_json::from_str(&text).map_err(|e| unreadable(&e.to_string()))?;
        Self::from_json(&doc)
            .map(Some)
            .ok_or_else(|| unreadable("it names a step this version does not know"))
    }

    fn from_json(doc: &Value) -> Option<Self> {
        Some(Self {
            list: each(doc.get("steps")?, Step::from_json)?,
            hold: doc.get("hold")?.as_str().map(str::to_owned),
            marker: doc
                .get("marker")?
                .as_u64()
                .and_then(|n| u32::try_from(n).ok()),
        })
    }

    fn json(&self) -> Value {
        json!({
            "hold": self.hold,
            "marker": self.marker,
            "steps": self.list.iter().map(Step::json).collect::<Vec<_>>(),
        })
    }

    /// Whether `step` writes a list again that this apply has since written as files of its own.
    fn is_split_since(&self, step: &Step, root: &Path) -> bool {
        let Step::Edit { file, .. } = step else {
            return false;
        };
        !entry(&root.join(file))
            && self
                .list
                .iter()
                .any(|s| matches!(s, Step::Split { file: list, .. } if list == file))
    }

    /// The records of the steps not yet taken in the state folder `root`.
    pub(super) fn remaining(&self, root: &Path) -> Vec<Record> {
        self.list
            .iter()
            .filter(|s| s.pending(root) && !self.is_split_since(s, root))
            .flat_map(Step::records)
            .collect()
    }

    /// Take every step: the records held out of Git, the journal written, each step in its order,
    /// the journal gone, the records let back, and `marker`, the state-version's file, last.
    ///
    /// # Errors
    /// A step failed; the journal keeps them all, and taking them again finishes the work.
    pub(super) fn take(&self, disk: &Disk<'_>, marker: &str) -> io::Result<()> {
        if let Some(file) = &self.hold {
            let path = disk.abs(file);
            let text = if entry(&path) {
                fs::read_to_string(&path)?
            } else {
                String::new()
            };
            if !held(&text) {
                disk.write(file, &holding(&text))?;
            }
        }
        if !self.list.is_empty() && !entry(&disk.journal) {
            disk.put(&disk.journal, &format!("{}\n", self.json()))?;
        }
        for step in &self.list {
            if !self.is_split_since(step, disk.root) {
                step.take(disk)?;
            }
        }
        if entry(&disk.journal) {
            disk.change(|| fs::remove_file(&disk.journal))?;
        }
        self.release(disk)?;
        match self.marker {
            Some(version) => disk.write(marker, &format!("{version}\n")),
            None => Ok(()),
        }
    }

    /// The ignore file without the lines that held every record out of Git, and gone when they
    /// were all it held.
    fn release(&self, disk: &Disk<'_>) -> io::Result<()> {
        let Some(file) = &self.hold else {
            return Ok(());
        };
        let path = disk.abs(file);
        if !entry(&path) {
            return Ok(());
        }
        let text = fs::read_to_string(&path)?;
        if !held(&text) {
            return Ok(());
        }
        let now = released(&text);
        if now.is_empty() {
            return disk.change(|| fs::remove_file(&path));
        }
        disk.write(file, &now)
    }
}

/// `text` with the quoted `old` on its first `"$schema"` line written as `new`.
fn replace_schema(text: &str, old: &str, new: &str) -> String {
    let (o, n) = (format!("\"{old}\""), format!("\"{new}\""));
    let mut done = false;
    let lines: Vec<String> = text
        .split('\n')
        .map(|l| {
            if done || !l.contains("\"$schema\"") {
                return l.to_owned();
            }
            let Some(i) = l.find(&o) else {
                return l.to_owned();
            };
            done = true;
            format!("{}{n}{}", &l[..i], &l[i + o.len()..])
        })
        .collect();
    lines.join("\n")
}
