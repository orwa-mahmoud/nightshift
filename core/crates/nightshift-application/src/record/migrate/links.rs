//! Keeping links whole across a migration: where each moved record lands, and every Markdown link,
//! plain-text path and symbolic link that names a place the moves empty.

use crate::at_once;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nightshift_domain::layout::LAYOUT_3_SHIFTS_FOLDER;
use nightshift_domain::list_files::{CONTRACT_FILE, ONE_FILE_LIST};
use nightshift_domain::migrate::{carried, ordered_homes, resolve, Change, Links, Record, Whole};
use nightshift_domain::path_text::relative;
use nightshift_domain::state_kind::StateKind;

use super::documents::is_md;
use super::moves::{before, inside_of, Moves};
use super::old_lists::{List, NewFiles};
use super::place::{is_evidence, samples};
use super::split::{followed, Split};
use super::steps::{Line, Step};
use super::{walk, Plan};
use crate::project::state_dir::kind;

/// The keys of the records whose plain-text paths are carried too.
const PROSE_KEYS: [&str; 3] = ["punch-list", "parking-lot", "snag-log"];

/// The keys of the lists whose orders name the project's folder: they run as they are written.
const ORDER_KEYS: [&str; 2] = ["punch-list", "plan-list"];

/// The state folder as the moves leave it, read before any is made.
pub(super) struct Landing<'a> {
    root: &'a Path,
    /// Each move, `(where it is before the first one, where it ends)`.
    map: &'a Moves,
    /// Every path once the moves are made, the folders above each included.
    after: BTreeSet<String>,
    /// The folders the moves leave empty.
    pruned: BTreeSet<String>,
    /// The Markdown files, where they are before the moves.
    files: Vec<String>,
    /// The symbolic links, where they are before the moves.
    links: Vec<String>,
    /// The folders that hold a project saved in a record.
    samples: Vec<String>,
}

/// The two places of a record whose copy stays where it is.
fn stays_a_copy(record: &Record) -> Option<(String, String)> {
    match record {
        Record::Leave(from, to, how) if how == "same" => Some((from.clone(), to.clone())),
        Record::Conflict(from, to, why) if why.is_empty() => Some((from.clone(), to.clone())),
        _ => None,
    }
}

/// The lines of a file that get other words, as each was and as it is to be.
type Named = Vec<(String, String)>;

/// The lines that get other words, by the file they stand in.
fn lines_by_file(records: &[Record]) -> BTreeMap<String, Named> {
    let mut lines: BTreeMap<String, Named> = BTreeMap::new();
    for record in records {
        if let Record::Line(file, old, new) = record {
            let named = lines.entry(file.clone()).or_default();
            named.push((old.clone(), new.clone()));
        }
    }
    lines
}

/// What is said of a piece of evidence that keeps `stale` links to places that move.
fn stale_evidence(now: &str, stale: usize) -> Option<Record> {
    let links = if stale == 1 { "link" } else { "links" };
    (stale > 0).then(|| {
        Record::Note(format!(
            "{now} is evidence and stays as it was found, with {stale} {links} to a place that moves"
        ))
    })
}

/// The record of one change made in the file `now`.
fn recorded(now: &str, change: Change) -> Record {
    match change {
        Change::Plain(a, b) => Record::Path(now.to_owned(), a, b),
        Change::Link(a, b) => Record::Link(now.to_owned(), a, b),
        Change::Lost(a) => Record::Note(format!(
            "{now} links to {a}, a folder the moves leave empty; the link stays as it is"
        )),
    }
}

impl Landing<'_> {
    /// Whether something is at `path` before any move; a path may climb out of the state folder.
    fn was(&self, path: &str) -> bool {
        path.is_empty() || self.root.join(path).is_there()
    }

    /// Whether something is at `path` once every move is made.
    fn exists(&self, path: &str) -> bool {
        if path.is_empty() || self.after.contains(path) {
            return !self.pruned.contains(path);
        }
        // Outside the state folder, or inside a repository of its own, which is not walked.
        let first = before(self.map, path);
        !self.pruned.contains(path) && carried(self.map, &first) == path && self.was(&first)
    }

    /// Take the list that `split` writes as files for gone once the moves are made, and them for there.
    fn split(&mut self, split: &Split) {
        self.pruned.insert(split.now.clone());
        self.after.extend(split.files.iter().cloned());
    }

    /// Whether the record at `rel`, before the moves, is kept as it was found.
    fn untouched(&self, rel: &str, archive: &str) -> bool {
        is_evidence(rel, archive) || self.samples.iter().any(|s| inside_of(rel, s).is_some())
    }
}

impl Plan<'_> {
    /// The state folder once the moves of `map` are made and the folders `out` names empty are
    /// gone.
    fn landing<'m>(&'m self, map: &'m Moves, out: &[Record]) -> Landing<'m> {
        let mut landing = Landing {
            root: &self.ns,
            map,
            after: BTreeSet::new(),
            pruned: out
                .iter()
                .filter_map(|r| match r {
                    Record::Prune(dir) => Some(dir.clone()),
                    _ => None,
                })
                .collect(),
            files: Vec::new(),
            links: Vec::new(),
            samples: samples(&self.ns),
        };
        walk(&self.ns, &self.ns, &mut |rel, is_file| {
            let now = carried(map, rel);
            let mut p = now.as_str();
            landing.after.insert(p.to_owned());
            while let Some(cut) = p.rfind('/') {
                p = &p[..cut];
                landing.after.insert(p.to_owned());
            }
            if is_file && is_md(rel) && !nightshift_domain::naming::is_kept_original(rel) {
                landing.files.push(rel.to_owned());
            } else if !is_file && self.abs(rel).is_link() {
                landing.links.push(rel.to_owned());
            }
        });
        landing.files.sort_unstable();
        landing.links.sort_unstable();
        landing
    }

    /// The folders a Markdown file now at `now`, found at `rel`, was ever read from: `dir` first,
    /// then its own folder, then the folder of each earlier path of the key it lies in.
    fn old_dirs(&self, rel: &str, now: &str, dir: &str) -> Vec<String> {
        let mut olds = vec![dir.to_owned()];
        let own = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        if own != dir {
            olds.push(own);
        }
        // Layout 3 kept a filed shift one folder deeper, under the name of its archive folder.
        if let Some(rest) = inside_of(now, &self.archive_root()) {
            if let Some((shift, own)) = rest.trim_start_matches('/').split_once('/') {
                let deeper = format!(
                    "{}/{shift}/{LAYOUT_3_SHIFTS_FOLDER}/{shift}/{own}",
                    self.archive_root()
                );
                olds.extend(deeper.rsplit_once('/').map(|(d, _)| d.to_owned()));
            }
        }
        for key in self.keys() {
            let Some(inside) = self.cur(&key).and_then(|cur| inside_of(now, &cur)) else {
                continue;
            };
            for p in self.paths(&key) {
                if p.is_empty() || p.contains('*') {
                    continue;
                }
                let full = format!("{p}{inside}");
                let d = full.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
                if !olds.contains(&d) {
                    olds.push(d);
                }
            }
        }
        olds
    }

    /// Every record whose lines change, as a step and the records that name each change: the
    /// `line` records of `out`, and each link, plain-text path of a live shift's own lists and
    /// symbolic link that names a place the moves of `map` empty. Evidence, and a project saved in
    /// a record, stay as they were found, and are named when a link of theirs no longer opens.
    /// `earlier` holds the places records had before, for a link an earlier move broke. With `splits_lists` each
    /// list kept in one file is written as files of its own. A filed shift's list that holds
    /// decisions as entries becomes their page, and `new` holds their files.
    ///
    /// # Errors
    /// The records of a shift such a list belongs to cannot be read, or Git cannot say what it shares.
    pub(super) fn rewrites(
        &self,
        (map, earlier): (&Moves, &Moves),
        splits_lists: bool,
        new: &mut NewFiles,
        out: &mut Vec<Record>,
    ) -> Result<Vec<Step>, String> {
        let mut landing = self.landing(map, out);
        let splits = if splits_lists {
            self.splits(&landing.files, map, out)
        } else {
            Vec::new()
        };
        let written = if splits_lists {
            self.already_split(&landing.files, map)
        } else {
            Vec::new()
        };
        for split in &splits {
            landing.split(split);
            let made = split.files.iter().map(|f| (split.rel.clone(), f.clone()));
            new.made.extend(made);
        }
        let home = if map.is_empty() && splits.is_empty() {
            String::new()
        } else {
            self.written_home()?
        };
        let archive = self.archive_root();
        // A link to a copy that stays follows the record at the current place, the one in use.
        // A list that is split is found at its contract, wherever a record names it from.
        let mut made: Vec<(String, String)> = splits
            .iter()
            .flat_map(|s| [&s.rel, &s.now].map(|place| (place.clone(), s.contract())))
            .collect();
        made.extend_from_slice(map);
        made.extend(out.iter().filter_map(stays_a_copy));
        let mut carry = made.clone();
        carry.extend_from_slice(earlier);
        let mut lines = lines_by_file(out);
        let homes = self.homes(&landing, &archive);
        let whole = Whole {
            homes: &homes,
            home: &home,
            moves: &carry,
        };
        let lists: Vec<&Split> = splits.iter().chain(&written).collect();
        let mut steps = Vec::new();
        let files: Vec<(&String, String, Named)> = landing
            .files
            .iter()
            .map(|rel| {
                let now = carried(map, rel);
                let named = lines.remove(&now).unwrap_or_default();
                (rel, now, named)
            })
            .collect();
        let is_earlier = kind(self.site.workspace()) != StateKind::Current;
        let read = at_once::each(&files, |(rel, now, named)| {
            let text = fs::read_to_string(self.abs(rel)).unwrap_or_default();
            let written = with_lines(&text, named);
            let at = (rel.as_str(), now.as_str(), is_earlier);
            let (written, mut changes) = self.linked(&written, at, (&landing, &made, &whole));
            let dir = now.rsplit_once('/').map_or("", |(dir, _)| dir);
            let written = followed(&written, dir, &lists, &mut changes);
            (text, written, changes)
        });
        for ((rel, now, _), (text, written, changes)) in files.iter().zip(read) {
            if landing.untouched(rel, &archive) {
                out.extend(stale_evidence(now, changes.len()));
                continue;
            }
            let list = List {
                rel,
                now,
                text: &text,
                linked: &written,
            };
            let page = match self.old_list(&list, &landing.files, new, out)? {
                None => self.old_log(&list, &landing.files, new, out)?,
                page => page,
            };
            steps.extend(page.or_else(|| edit(now, &text, &written)));
            out.extend(changes.into_iter().map(|c| recorded(now, c)));
        }
        for (now, named) in lines {
            let text = fs::read_to_string(self.abs(&before(map, &now))).unwrap_or_default();
            steps.extend(edit(&now, &text, &with_lines(&text, &named)));
        }
        steps.extend(self.points(&landing, &archive, out));
        steps.extend(splits.iter().map(Split::step));
        Ok(steps)
    }

    /// The text of the Markdown file at `rel`, which the moves take to `now`, with its links
    /// written for its new place. `is_earlier` says that the project is on an earlier layout.
    fn linked(
        &self,
        text: &str,
        (rel, now, is_earlier): (&str, &str, bool),
        (landing, made, whole): (&Landing<'_>, &Moves, &Whole<'_>),
    ) -> (String, Vec<Change>) {
        let folder = |p: &str| p.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        let dir = folder(now);
        let prose = (is_earlier || rel != now) && self.is_kept_at(now, &PROSE_KEYS);
        let links = Links {
            was: &|p| landing.was(p),
            exists: &|p| landing.exists(p),
            made,
            moves: whole.moves,
            from: folder(rel),
            olds: self.old_dirs(rel, now, &dir),
            dir,
            canon: false,
            textpaths: prose,
            whole: *whole,
        };
        let (text, mut changes) = links.run(text);
        if self.is_kept_at(now, &ORDER_KEYS) {
            let text = whole.rewrite(&text, &mut changes);
            return (text, changes);
        }
        (text, changes)
    }

    /// Whether `now` is the current place of one of the records `keys`, in any shift or plan.
    pub(super) fn is_kept_at(&self, now: &str, keys: &[&str]) -> bool {
        keys.iter().any(|key| {
            let path = self.place_of(key);
            path.is_some_and(|p| super::glob_match(p, now))
        })
    }

    /// Every folder the project is or was in: its own, as given and resolved, and each one the
    /// stop-work order of a punch list names.
    fn homes(&self, landing: &Landing<'_>, archive: &str) -> Vec<String> {
        let workspace = self.site.workspace();
        let resolved = crate::system::fs::resolved(workspace).ok();
        let mut homes: Vec<String> = std::iter::once(workspace)
            .chain(resolved.as_deref())
            .map(crate::project::paths::shown)
            .collect();
        for rel in &landing.files {
            let is_list = [ONE_FILE_LIST, CONTRACT_FILE]
                .iter()
                .any(|name| rel.ends_with(name));
            if !is_list || landing.untouched(rel, archive) {
                continue;
            }
            homes.extend(ordered_homes(
                &fs::read_to_string(self.abs(rel)).unwrap_or_default(),
            ));
        }
        homes
    }

    /// The project's folder as [`written_home`](crate::filing::archive::written_home) gives it for a punch
    /// list, an unfinished apply's hold aside.
    ///
    /// # Errors
    /// Git cannot say what it shares.
    pub(super) fn written_home(&self) -> Result<String, String> {
        let lists: Vec<String> = self
            .shift_folders()
            .iter()
            .flat_map(|f| [ONE_FILE_LIST, CONTRACT_FILE].map(|name| format!("{f}/{name}")))
            .collect();
        Ok(if self.shares(&lists)? {
            ".".to_owned()
        } else {
            self.site.workspace().display().to_string()
        })
    }

    /// Each symbolic link whose target, or whose own folder, moves, pointed at its target's new
    /// place; one in evidence, or on a system that makes no links freely, is named instead.
    fn points(&self, landing: &Landing<'_>, archive: &str, out: &mut Vec<Record>) -> Vec<Step> {
        let root = self.ns.to_string_lossy().into_owned();
        let mut steps = Vec::new();
        for rel in &landing.links {
            let Ok(target) = fs::read_link(self.abs(rel)) else {
                continue;
            };
            let old = target.to_string_lossy().into_owned();
            let now = carried(landing.map, rel);
            let folder = |p: &str| p.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
            let inside = inside_of(&old, &root).map(|r| r.trim_start_matches('/').to_owned());
            let then = match &inside {
                Some(path) => path.clone(),
                None if target.is_absolute() => continue,
                None => resolve(&folder(rel), &old),
            };
            if !landing.was(&then) {
                continue;
            }
            let there = carried(landing.map, &then);
            let opens = match &inside {
                Some(path) => *path == there,
                None => resolve(&folder(&now), &old) == there,
            };
            if opens {
                continue;
            }
            if landing.untouched(rel, archive) || cfg!(not(unix)) {
                out.push(Record::Note(format!(
                    "{now} is a link that stays as it was found, and its target {old} moves to {there}"
                )));
                continue;
            }
            let new = if inside.is_some() {
                format!("{root}/{there}")
            } else {
                relative(&folder(&now), &there)
            };
            out.push(Record::Point(now.clone(), old.clone(), new.clone()));
            steps.push(Step::Point {
                link: now,
                old,
                new,
            });
        }
        steps
    }

    /// A path as the plan writes it: relative to the state directory with `/` between its parts
    /// when it lies inside, else whole.
    pub(super) fn written(&self, path: &Path) -> (String, bool) {
        match path.strip_prefix(&self.ns) {
            Ok(rel) => (
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
                true,
            ),
            Err(_) => (path.display().to_string(), false),
        }
    }
}

/// `text` with the first line that reads as each old one of `named` written as its new one.
fn with_lines(text: &str, named: &[(String, String)]) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    for (old, new) in named {
        let bare = |l: &String| nightshift_domain::line_ends::bare(l) == old;
        if let Some(at) = lines.iter().position(bare) {
            let ending = if lines[at].ends_with('\r') { "\r" } else { "" };
            lines[at] = format!("{new}{ending}");
        }
    }
    lines.join("\n")
}

/// The step that writes the file at `now`, which reads `text`, as `written`, line for line; `None`
/// when they read alike.
fn edit(now: &str, text: &str, written: &str) -> Option<Step> {
    let lines: Vec<Line> = text
        .split('\n')
        .zip(written.split('\n'))
        .enumerate()
        .filter(|(_, (old, new))| old != new)
        .map(|(at, (old, new))| Line {
            at,
            old: old.to_owned(),
            new: new.to_owned(),
        })
        .collect();
    (!lines.is_empty()).then(|| Step::Edit {
        file: now.to_owned(),
        after: nightshift_domain::digest::sha256_hex(written.as_bytes()),
        lines,
    })
}
