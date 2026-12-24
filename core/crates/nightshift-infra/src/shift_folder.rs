//! Filing a shift's folder: what still works in it, the runtime markers that go, and the move of
//! everything else into the archive.
//!
//! The folder moves whole, in one rename. Records the archive holds already that the live folder
//! lacks, such as a policy filed at an earlier ending, come back into it first. Only when both
//! hold a record under one name are the two put together, file by file: what the archive has the same of leaves, what it lacks
//! moves, and two records that differ both stay and are named.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::agent_line;
use nightshift_domain::carry::{blocks, Move};
use nightshift_domain::decision::file_id;
use nightshift_domain::inbox::{self, Piece};
use nightshift_domain::layout::{
    shift_dir, shift_tail, AGENTS_FOLDER, LAYOUT_VERSION, RUNTIME_FOLDER,
};
use nightshift_domain::lifecycle::{Lifecycle, Release};
use nightshift_domain::migrate::OLD_RECORDS_GUIDE;
use nightshift_domain::plan;
use nightshift_domain::receipt_sessions::{authored, is_measured};

use crate::carry_forward::Unfiled;
use crate::filed_copies::Copies;
use crate::filing_links::{is_link, link_on_the_way, moving, place};
use crate::receipts_index::TIMELINE_FILE;
use crate::revise::{recover, revise, Revised};
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};
use crate::{
    agents, filing_git, folder_move, lock, process, receipt_ledger, watchman_start, write,
};

/// The record in a filed shift's folder that says whose it is.
pub const CLAIM: &str = ".shift-id";

/// Whether the archive folder `filed` already holds records, and not only the name a filing keeps
/// for itself there.
#[must_use]
pub fn holds_records(filed: &Path) -> bool {
    entries(filed).is_ok_and(|all| all.iter().any(|rel| rel != Path::new(CLAIM)))
}

/// Take away the archive folder `filed` that holds nothing but its claim: to make way for the
/// shift's folder, which carries the claim, or because the filing did not begin. The site lock
/// keeps any other filing from taking its name in between.
///
/// # Errors
/// It holds something else, or it could not be removed.
pub fn give_up_name(filed: &Path) -> io::Result<()> {
    if !is_plain_folder(filed) {
        return Ok(());
    }
    match fs::remove_file(filed.join(CLAIM)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    fs::remove_dir(filed)
}

/// Take away the archive folder `filed` once its last record went back to the live shift, with the
/// empty folders it still has. One that holds a record stays as it is.
///
/// # Errors
/// It could not be read or removed.
pub fn give_up_emptied(filed: &Path) -> io::Result<()> {
    if entries(filed)?.iter().any(|rel| rel != Path::new(CLAIM)) {
        return Ok(());
    }
    for empty in folders_in(filed) {
        remove_empty(&empty)?;
    }
    give_up_name(filed)
}

/// The key of the notes of what was copied into the archive while the shift was live.
const COPIES: &str = "filed-copies";
/// The file that keeps a filed shift's private records out of Git.
const IGNORE: &str = ".gitignore";
const IGNORE_HEAD: &str =
    "# Git ignored these records in the live shift's folder; this archive folder keeps them private.\n/.gitignore\n";

/// The keys of the markers that name a process or a conversation at work, beside the temporary
/// ones: each means nothing once the shift is filed and none of them runs.
const PROCESS_MARKERS: [&str; 6] = [
    "armed",
    "cursor-launch",
    "lease",
    "pending-filing",
    "session",
    "watchman",
];

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

/// The plain folders directly in `dir`, in name order.
fn folders_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| is_plain_folder(p))
            .collect()
    });
    out.sort();
    out
}

/// The shift's folder and the folder of each of its agents.
fn members(live: &Path) -> Vec<PathBuf> {
    let mut out = vec![live.to_path_buf()];
    out.extend(folders_in(&live.join(AGENTS_FOLDER)));
    out
}

/// Where the per-shift `key` is inside a shift's folder; `None` for a shared key or a pattern.
pub(crate) fn tail<'a>(site: &'a Site, key: &str) -> Option<&'a str> {
    site.table()
        .path_at(LAYOUT_VERSION, key)
        .and_then(shift_tail)
        .filter(|t| !t.contains('*'))
}

/// What still works on the shift in the folder `live`: a process that holds a lease or a lock there
/// or in the folder of one of its agents, a watchman, or an agent that may still write.
#[must_use]
pub fn at_work(site: &Site, live: &Path) -> Option<String> {
    let shift = file_name(live);
    let site = &site.for_shift(&shift);
    let agents = agents::of(site, &shift);
    let mut dirs = members(live);
    // An agent may still be kept beside the shift it is of.
    for agent in &agents {
        let dir = shift_dir(site.state(), agent).map(|rel| site.state().root().join(rel));
        dirs.extend(dir.filter(|d| !dirs.contains(d)));
    }
    let unseen = || watchman_start::unseen(site).map(|said| said.text);
    process_in(site, &dirs).or_else(unseen).or_else(|| {
        agents
            .iter()
            .find(|agent| agents::may_write(site, agent))
            .map(|agent| format!("{} is still at work", agent_line::words(agent)))
    })
}

/// The process that works in one of `dirs`.
fn process_in(site: &Site, dirs: &[PathBuf]) -> Option<String> {
    dirs.iter().find_map(|dir| {
        let whose =
            |what: &str, pid: &str| format!("{what} {pid} still runs for {}", dir.display());
        let at = |key: &str| tail(site, key).map(|t| dir.join(t));
        if let Some(pid) = at("watchman").and_then(|f| watchman_start::holder(&f)) {
            return Some(whose("the watchman", &pid));
        }
        let lease = at("lease")
            .filter(|f| is_plain_file(f))
            .and_then(|f| fs::read_to_string(f).ok())
            .unwrap_or_default();
        let lines: Vec<&str> = lease.lines().collect();
        if let [_, _, _, _, pid, start] = lines.as_slice() {
            if !pid.is_empty() && process::recorded(pid, start) == process::Alive::Yes {
                return Some(whose("process", pid));
            }
            if process::hidden(pid, start) {
                return Some(format!(
                    "process {pid} of {} cannot be checked from inside the agent's sandbox, only from a terminal outside it",
                    dir.display()
                ));
            }
        }
        let held = fs::read_to_string(at("lease-lock")?.join("pid")).ok()?;
        let pid = held.trim();
        pid.parse()
            .is_ok_and(lock::alive)
            .then(|| whose("process", pid))
    })
}

/// The runtime markers in the shift's folder and its agents' that mean nothing once it is filed:
/// each is one the lifecycle table names, never a file told by how it looks. The caller has seen
/// that nothing works there.
///
/// # Errors
/// The lifecycle table cannot be read.
pub fn markers(site: &Site, live: &Path) -> Result<Vec<PathBuf>, String> {
    let classes = crate::lifecycle_table().map_err(|e| e.to_string())?;
    let open_provision = tail(site, "provision-transaction").map(|t| live.join(t));
    let open_provision = open_provision.is_some_and(|f| fs::symlink_metadata(f).is_ok());
    let goes = |key: &str, lifecycle: Lifecycle, release: Release| {
        PROCESS_MARKERS.contains(&key)
            || lifecycle == Lifecycle::Temporary
                && match release {
                    Release::ShiftEnded | Release::HolderExited | Release::WatchmanGone => true,
                    Release::ProvisionSettled => !open_provision,
                    Release::Kept => false,
                }
    };
    let mut out = Vec::new();
    for dir in members(live) {
        for class in classes.values() {
            if !goes(&class.key, class.lifecycle, class.release) {
                continue;
            }
            let Some(path) = tail(site, &class.key).map(|t| dir.join(t)) else {
                continue;
            };
            // A link is nobody's marker: the runtime never makes one.
            if link_on_the_way(live, &path).is_none() && fs::symlink_metadata(&path).is_ok() {
                out.push(path);
            }
        }
        // The copies of the rules the runtime reads by, which it writes again at every read.
        let copies = crate::rules_loader::COPIES.map(|name| dir.join(RUNTIME_FOLDER).join(name));
        out.extend(
            copies
                .into_iter()
                .filter(|f| link_on_the_way(live, f).is_none() && is_plain_file(f)),
        );
    }
    out.sort();
    Ok(out)
}

/// Remove `markers`, a folder with what it holds.
fn retire(markers: &[PathBuf]) -> Vec<Unfiled> {
    markers
        .iter()
        .filter_map(|m| {
            let e = write::drop_path(m).err()?;
            Some(Unfiled::new(
                m.display().to_string(),
                format!("this runtime marker could not be removed: {e}"),
            ))
        })
        .collect()
}

/// Every file and link under `dir`, relative to it, in path order; a link is listed and never
/// followed.
///
/// # Errors
/// A folder that cannot be read.
pub fn entries(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for e in fs::read_dir(dir.join(&rel))? {
            let e = e?;
            let at = rel.join(e.file_name());
            if e.file_type()?.is_dir() {
                stack.push(at);
            } else {
                out.push(at);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Finish each receipt's session lines an interrupted write left beside it, so the receipt is
/// filed whole.
#[must_use]
pub fn settle_receipts(receipts: &Path) -> Vec<Unfiled> {
    if !is_plain_folder(receipts) {
        return Vec::new();
    }
    crate::named_files::files(receipts)
        .iter()
        .filter_map(|f| {
            let e = receipt_ledger::refresh(f).err()?;
            Some(Unfiled::new(
                format!("receipt {}", file_name(f)),
                format!("its last session could not be written into it: {e}"),
            ))
        })
        .collect()
}

/// Finish every change to a record that a process which stopped left part way, in the folders
/// whose records are changed in place while a shift is filed.
///
/// # Errors
/// Another process still makes one, or a file cannot be read or written.
pub fn recover_records(site: &Site, live: &Path, filed: &Path) -> io::Result<()> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for root in [live, filed] {
        let keys = ["punch-list", "snag-log", "shift-log", "receipts", "parked"];
        for at in keys.into_iter().filter_map(|key| tail(site, key)) {
            let at = root.join(at);
            let dir = if at.extension().is_some() {
                at.parent().map(Path::to_path_buf)
            } else {
                Some(at)
            };
            dirs.extend(dir);
        }
    }
    let project = ["project-snag-log", "drafting-table"];
    dirs.extend(
        project
            .into_iter()
            .filter_map(|key| site.path(key)?.parent().map(Path::to_path_buf)),
    );
    dirs.extend(site.path("project-decisions"));
    dirs.extend(site.path("drafts"));
    dirs.sort();
    dirs.dedup();
    dirs.iter()
        .filter(|dir| is_plain_folder(dir))
        .try_for_each(|dir| recover(dir))
}

/// Whether the file `rel` of a receipts folder is one Nightshift draws there from the records: the
/// index, the timeline, and the shift's and each item's database diagram. Two of them are one
/// drawing at two times.
pub(crate) fn is_drawn(rel: &Path) -> bool {
    const CHARTS: [&str; 2] = [TIMELINE_FILE, "database.svg"];
    let name = file_name(rel);
    match rel.components().count() {
        1 => name == "README.md" || CHARTS.contains(&&*name),
        2 => name == CHARTS[1],
        _ => false,
    }
}

/// How two copies of one file stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pair {
    /// Only the live side has it.
    Missing,
    Same,
    /// Both have it, and the two make one record.
    Mergeable,
    /// The archive has what the live one was when the shift was filed before its end.
    Earlier,
    Differs,
}

/// The shift's folder on its way into the archive.
pub struct Filing<'a> {
    /// The site of the workspace.
    pub site: &'a Site,
    /// The shift's folder, live.
    pub live: &'a Path,
    /// The folder it is filed as.
    pub filed: &'a Path,
    /// The shift's id, which the filed folder is claimed by.
    pub id: &'a str,
}

impl Filing<'_> {
    fn moving(&self) -> Move {
        moving(self.live, self.filed)
    }

    /// The live folder's path as a message names it.
    fn shown(path: &Path) -> String {
        path.display().to_string()
    }

    /// The records the archive holds of the shift, when the live folder has none of them, so the
    /// two are one folder once they are back in it; `None` when a record is on both sides.
    fn parts_to_bring_back(&self) -> io::Result<Option<Vec<PathBuf>>> {
        if fs::symlink_metadata(self.filed).is_err() {
            return Ok(Some(Vec::new()));
        }
        let mut parts = entries(self.filed)?;
        parts.retain(|rel| rel != Path::new(CLAIM));
        let free = |rel: &PathBuf| {
            rel != Path::new(IGNORE)
                && fs::symlink_metadata(self.live.join(rel)).is_err()
                && link_on_the_way(self.live, &self.live.join(rel)).is_none()
        };
        Ok(parts.iter().all(free).then_some(parts))
    }

    fn bring_back(&self, parts: &[PathBuf]) -> Result<(), Unfiled> {
        for rel in parts {
            let filed = self.filed.join(rel);
            move_file(&filed, &self.live.join(rel))
                .map_err(|why| Unfiled::new(Self::shown(&filed), why))?;
        }
        for dir in folders_in(self.filed) {
            remove_empty(&dir).map_err(|e| {
                Unfiled::new(
                    Self::shown(&dir),
                    format!("its empty folders could not be removed: {e}"),
                )
            })?;
        }
        Ok(())
    }

    /// Whether the folder in the archive is this shift's, or nobody's yet.
    fn claimed(&self) -> Result<(), Unfiled> {
        let what = Self::shown(self.filed);
        if let Some(link) = link_on_the_way(self.site.state().root(), self.filed) {
            return Err(Unfiled::new(
                what,
                format!(
                    "{} is a link, and nothing is filed through one",
                    link.display()
                ),
            ));
        }
        if fs::symlink_metadata(self.filed).is_err() {
            return Ok(());
        }
        let owner = crate::archive::shift_id_of(self.filed);
        match owner {
            Some(owner) if owner == self.id => Ok(()),
            Some(owner) => Err(Unfiled::new(
                what,
                format!("it belongs to the shift {owner}, not to {}", self.id),
            )),
            None if crate::archive::unclaimed(self.filed) => Ok(()),
            None => Err(Unfiled::new(
                what,
                format!("it has no {CLAIM} that says which shift it belongs to"),
            )),
        }
    }

    /// The copies an earlier filing made while the shift was live.
    fn copies(&self) -> io::Result<Copies> {
        let file = tail(self.site, COPIES).map(|t| self.live.join(t));
        Copies::read(file, self.site.state().root())
    }

    /// Whether the archive's `rel` is only what the live one was before: a drawing, or a copy
    /// nobody changed there.
    fn is_earlier(&self, rel: &Path, copies: &Copies) -> bool {
        let drawn = tail(self.site, "receipts")
            .and_then(|dir| rel.strip_prefix(dir).ok())
            .is_some_and(is_drawn);
        drawn || copies.holds(&self.filed.join(rel))
    }

    /// The live file the archive's `rel` was copied from: the one of that name, or the receipt of
    /// the same item, or what lies beside it, under the name it has since.
    fn now_live(&self, rel: &Path) -> Option<PathBuf> {
        let there = |rel: &Path| {
            let at = self.live.join(rel);
            (is_plain_file(&at) && link_on_the_way(self.live, &at).is_none()).then_some(at)
        };
        if let Some(at) = there(rel) {
            return Some(at);
        }
        let receipts = Path::new(tail(self.site, "receipts")?);
        let first = rel.strip_prefix(receipts).ok()?.components().next()?;
        let stem = Path::new(first.as_os_str()).with_extension("");
        let id = file_id(&file_name(&stem.with_extension("md")))?;
        crate::named_files::files(&self.live.join(receipts))
            .into_iter()
            .find(|f| file_id(&file_name(f)).as_ref() == Some(&id))
    }

    /// Take out of the archive every earlier copy of a file that is still live, so the folder
    /// moves as it is now. What somebody changed in the archive stays.
    fn drop_copies(&self) -> Result<(), Unfiled> {
        if fs::symlink_metadata(self.filed).is_err() {
            return Ok(());
        }
        let failed = |what: &Path, e: io::Error| {
            Unfiled::new(
                Self::shown(what),
                format!("an earlier copy could not make way for the record as it is now: {e}"),
            )
        };
        let copies = self.copies().map_err(|e| failed(self.live, e))?;
        for rel in entries(self.filed).map_err(|e| failed(self.filed, e))? {
            let copy = self.filed.join(&rel);
            if is_plain_file(&copy)
                && link_on_the_way(self.filed, &copy).is_none()
                && self.is_earlier(&rel, &copies)
                && self.now_live(&rel).is_some()
            {
                fs::remove_file(&copy).map_err(|e| failed(&copy, e))?;
            }
        }
        for dir in folders_in(self.filed) {
            remove_empty(&dir).map_err(|e| failed(&dir, e))?;
        }
        match tail(self.site, COPIES).map(|t| self.live.join(t)) {
            Some(notes) => write::drop_path(&notes).map_err(|e| failed(&notes, e)),
            None => Ok(()),
        }
    }

    /// Move the shift's folder into the archive: whole, or what is left of it when the archive has
    /// part of it. The caller holds the site lock, has seen that nothing works in the folder, and
    /// has carried its open work. An empty answer is a shift filed in full.
    #[must_use]
    pub fn file(&self) -> Vec<Unfiled> {
        if let Err(e) = self.claimed() {
            return vec![e];
        }
        if let Some(link) = link_on_the_way(self.site.state().root(), self.live) {
            return vec![Unfiled::new(
                Self::shown(self.live),
                format!(
                    "{} is a link, and nothing is filed through one",
                    link.display()
                ),
            )];
        }
        let unmarked = match markers(self.site, self.live) {
            Ok(found) => retire(&found),
            Err(why) => vec![Unfiled::new(Self::shown(self.live), why)],
        };
        if !unmarked.is_empty() {
            return unmarked;
        }
        if let Err(e) = self.drop_copies() {
            return vec![e];
        }
        let parts = match self.parts_to_bring_back() {
            Ok(parts) => parts,
            Err(e) => {
                return vec![Unfiled::new(
                    Self::shown(self.filed),
                    format!("it cannot be read: {e}"),
                )]
            }
        };
        let private = match self.keep_private(parts.is_some()) {
            Ok(private) => private,
            Err(e) => return vec![e],
        };
        let mut left = match parts {
            Some(parts) => self
                .bring_back(&parts)
                .and_then(|()| self.whole())
                .err()
                .into_iter()
                .collect(),
            None => self.merge(),
        };
        left.extend(self.seen_by_git(&private));
        left
    }

    /// Keep out of Git every record it ignores where it is live and would see in the archive: the
    /// filed folder's own ignore file names them, and itself.
    fn keep_private(&self, whole: bool) -> Result<Vec<PathBuf>, Unfiled> {
        let failed =
            |why: String| Unfiled::new(Self::shown(self.live), format!("{why}; nothing was moved"));
        let files = entries(self.live).map_err(|e| failed(format!("it cannot be read: {e}")))?;
        let moves: Vec<(PathBuf, PathBuf)> = files
            .iter()
            .map(|rel| (self.live.join(rel), self.filed.join(rel)))
            .collect();
        let seen = filing_git::newly_visible(self.site, &moves)
            .map_err(|e| failed(format!("Git could not say which records it ignores: {e}")))?;
        let private: Vec<PathBuf> = seen.into_iter().map(|at| files[at].clone()).collect();
        if private.is_empty() {
            return Ok(private);
        }
        let file = if whole {
            self.live.join(IGNORE)
        } else {
            self.filed.join(IGNORE)
        };
        let have = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(failed(format!("{} cannot be read: {e}", file.display()))),
        };
        let mut text = have.clone();
        if !have.contains(IGNORE_HEAD) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(IGNORE_HEAD);
        }
        for rel in &private {
            let line = format!("/{}", ignore_pattern(&place(rel)));
            if !text.lines().any(|l| l == line) {
                text.push_str(&line);
                text.push('\n');
            }
        }
        write::replace(&file, &text)
            .map_err(|e| failed(format!("{} was not written: {e}", file.display())))?;
        Ok(private)
    }

    /// The records of `private` that Git sees all the same in the archive.
    fn seen_by_git(&self, private: &[PathBuf]) -> Vec<Unfiled> {
        let moves: Vec<(PathBuf, PathBuf)> = private
            .iter()
            .filter(|rel| fs::symlink_metadata(self.filed.join(rel)).is_ok())
            .map(|rel| (self.live.join(rel), self.filed.join(rel)))
            .collect();
        match filing_git::newly_visible(self.site, &moves) {
            Ok(seen) => seen
                .into_iter()
                .map(|at| {
                    Unfiled::new(
                        Self::shown(&moves[at].1),
                        "it is private and Git sees it there; add it to .gitignore before anything is committed",
                    )
                })
                .collect(),
            Err(why) => vec![Unfiled::new(
                Self::shown(self.filed),
                format!("Git could not say whether its private records stay ignored: {why}"),
            )],
        }
    }

    /// The whole folder in one move, its claim with it.
    fn whole(&self) -> Result<(), Unfiled> {
        let failed = |why: String| {
            Unfiled::new(
                Self::shown(self.live),
                format!("it could not move to {}: {why}", self.filed.display()),
            )
        };
        // What a shift archived earlier left behind goes to it without changing the day it was.
        let archived_on = crate::archive::archived_on(self.filed);
        let claim = crate::archive::claim_of(self.id, archived_on.as_deref());
        write::replace(&self.live.join(CLAIM), &claim)
            .map_err(|e| failed(format!("its claim was not written: {e}")))?;
        let journals = self
            .site
            .path("moves")
            .ok_or_else(|| failed("this layout keeps no journal for a move".into()))?;
        give_up_name(self.filed)
            .and_then(|()| folder_move::move_folder(self.live, self.filed, &journals))
            .map(|_| ())
            .map_err(|e| {
                let again = fs::create_dir_all(self.filed)
                    .and_then(|()| write::replace(&self.filed.join(CLAIM), &claim));
                match again {
                    Ok(()) => failed(e.to_string()),
                    Err(claim) => failed(format!("{e}, and its name there was not kept: {claim}")),
                }
            })
    }

    /// How the file `rel` stands on the two sides.
    #[must_use]
    pub fn pair(&self, rel: &Path) -> Pair {
        let (live, filed) = (self.live.join(rel), self.filed.join(rel));
        let Ok(there) = fs::symlink_metadata(&filed) else {
            return Pair::Missing;
        };
        if is_link(&live) || there.file_type().is_symlink() {
            let same =
                fs::read_link(&live).is_ok_and(|a| fs::read_link(&filed).is_ok_and(|b| a == b));
            return if same { Pair::Same } else { Pair::Differs };
        }
        if !is_plain_file(&live) || !there.is_file() {
            return Pair::Differs;
        }
        let stands = match (fs::read(&live), fs::read(&filed)) {
            (Ok(a), Ok(b)) => self.pair_of(rel, &a, &b),
            _ => Pair::Differs,
        };
        let earlier = || self.copies().is_ok_and(|c| self.is_earlier(rel, &c));
        if stands == Pair::Differs && earlier() {
            return Pair::Earlier;
        }
        stands
    }

    /// How two contents of the file `rel` stand, the live one `a` and the filed one `b`.
    fn pair_of(&self, rel: &Path, a: &[u8], b: &[u8]) -> Pair {
        // The filed folder's claim names the shift; the live one may not know its id yet.
        if a == b || rel == Path::new(CLAIM) {
            return Pair::Same;
        }
        let (Ok(a), Ok(b)) = (std::str::from_utf8(a), std::str::from_utf8(b)) else {
            return Pair::Differs;
        };
        let (a, b) = self.read_from_the_archive(rel, a, b);
        if a == b || self.is_index(rel) {
            return Pair::Same;
        }
        if self.merged(rel, &a, &b).is_some() {
            Pair::Mergeable
        } else {
            Pair::Differs
        }
    }

    /// The two texts of the file `rel` with their links as they read in the filed folder.
    fn read_from_the_archive(&self, rel: &Path, live: &str, filed: &str) -> (String, String) {
        let dir = |root: &Path| place(root.join(rel).parent().unwrap_or(root));
        let (old, new) = (dir(self.live), dir(self.filed));
        let moving = self.moving();
        (
            moving.relink(live, &old, &new),
            moving.relink(filed, &new, &new),
        )
    }

    /// Whether `rel` is the receipts index, which is written again from the receipts once they are
    /// all in one place.
    fn is_index(&self, rel: &Path) -> bool {
        tail(self.site, "receipts-index").is_some_and(|t| Path::new(t) == rel)
    }

    /// The two texts as one: the filed text with what only the live one holds added, for the
    /// records that are filed in parts (the punch list, the shift log, the snag log and the parking
    /// lot), and for any other page the one the runtime last wrote into, when nothing else differs.
    fn merged(&self, rel: &Path, live: &str, filed: &str) -> Option<String> {
        let is = |key: &str| tail(self.site, key).is_some_and(|t| Path::new(t) == rel);
        if is("punch-list") {
            merged_list(live, filed)
        } else if is("shift-log") {
            Some(merged_log(live, filed))
        } else if is("snag-log") || is("parking-lot") {
            Some(merged_entries(live, filed))
        } else if rel == Path::new(IGNORE) {
            let more = live.lines().filter(|l| !filed.lines().any(|f| f == *l));
            Some(more.fold(ended(filed), |out, l| out + l + "\n"))
        } else if rel.extension().is_some_and(|x| x == "md") {
            one_page(live, filed).map(str::to_owned)
        } else {
            None
        }
    }

    /// Put what is left of the live folder into the part the archive holds.
    fn merge(&self) -> Vec<Unfiled> {
        let files = match entries(self.live) {
            Ok(files) => files,
            Err(e) => {
                return vec![Unfiled::new(
                    Self::shown(self.live),
                    format!("it cannot be read: {e}"),
                )]
            }
        };
        let mut left: Vec<Unfiled> = files
            .iter()
            .filter_map(|rel| {
                let why = self.merge_one(rel).err()?;
                Some(Unfiled::new(Self::shown(&self.live.join(rel)), why))
            })
            .collect();
        if let Err(e) = remove_empty(self.live) {
            left.push(Unfiled::new(
                Self::shown(self.live),
                format!("its empty folders could not be removed: {e}"),
            ));
        }
        if left.is_empty() && fs::symlink_metadata(self.live).is_ok() {
            left.push(Unfiled::new(
                Self::shown(self.live),
                "something was written into it while it was filed",
            ));
        }
        left
    }

    fn merge_one(&self, rel: &Path) -> Result<(), String> {
        let (live, filed) = (self.live.join(rel), self.filed.join(rel));
        if let Some(link) = filed
            .parent()
            .and_then(|dir| link_on_the_way(self.filed, dir))
        {
            return Err(format!(
                "{} is a link, and nothing is filed through one",
                link.display()
            ));
        }
        let kept = |e: io::Error| {
            format!(
                "{} holds it, but the live copy could not be removed: {e}",
                filed.display()
            )
        };
        let differs = || {
            format!(
                "a different file is already filed at {}; both are kept; {OLD_RECORDS_GUIDE}",
                filed.display()
            )
        };
        let stands = self.pair(rel);
        if stands == Pair::Earlier {
            fs::remove_file(&filed)
                .map_err(|e| format!("the earlier {} stays: {e}", filed.display()))?;
        }
        if matches!(stands, Pair::Missing | Pair::Earlier) {
            return move_file(&live, &filed);
        }
        if is_link(&live) {
            return match stands {
                Pair::Same => fs::remove_file(&live).map_err(kept),
                _ => Err(differs()),
            };
        }
        let read =
            |p: &Path| fs::read(p).map_err(|e| format!("{} cannot be read: {e}", p.display()));
        if stands == Pair::Differs {
            return Err(differs());
        }
        // Compared again as it is now: the live one leaves only while it still reads so.
        let (a, b) = (read(&live)?, read(&filed)?);
        match self.pair_of(rel, &a, &b) {
            Pair::Same => {}
            Pair::Mergeable => {
                let (a, b) = (String::from_utf8_lossy(&a), String::from_utf8_lossy(&b));
                let (a, b) = self.read_from_the_archive(rel, &a, &b);
                let now = self.merged(rel, &a, &b).ok_or_else(differs)?;
                write::replace(&filed, &now)
                    .map_err(|e| format!("{} was not written: {e}", filed.display()))?;
                if read(&filed)? != now.as_bytes() {
                    return Err(format!("{} does not read back as written", filed.display()));
                }
            }
            Pair::Missing | Pair::Earlier | Pair::Differs => return Err(differs()),
        }
        match revise(&live, &a, None).map_err(kept)? {
            Revised::Done => Ok(()),
            Revised::Changed => {
                Err("it changed while it was filed; file the shift again".to_owned())
            }
        }
    }

    /// Point the links of the filed pages at where what they name is now. A link that opens, and
    /// one that named nothing before, stays as written, so doing this twice changes nothing.
    /// Evidence beside a receipt stays as it was taken.
    ///
    /// # Errors
    /// The filed folder cannot be read, or a page was not written.
    pub fn relink(&self) -> io::Result<()> {
        let there = |place: &str| {
            let path = if cfg!(windows) {
                PathBuf::from(place)
            } else {
                Path::new("/").join(place)
            };
            path.exists()
        };
        let receipts = tail(self.site, "receipts").unwrap_or_default();
        let moving = self.moving();
        for rel in entries(self.filed)? {
            let evidence = rel
                .strip_prefix(receipts)
                .is_ok_and(|r| r.components().count() > 1);
            let page = self.filed.join(&rel);
            let name = file_name(&page);
            if evidence
                || rel.extension().is_none_or(|x| x != "md")
                || name.ends_with(".original.md")
                || !is_plain_file(&page)
            {
                continue;
            }
            // A page that is not text has no link to follow.
            let Ok(text) = String::from_utf8(fs::read(&page)?) else {
                continue;
            };
            let dir = |root: &Path| place(root.join(&rel).parent().unwrap_or(root));
            let now =
                moving.relink_where(&text, &dir(self.live), &dir(self.filed), |as_is, named| {
                    !there(as_is) && there(named)
                });
            if now != text
                && revise(&page, text.as_bytes(), Some(now.as_bytes()))? == Revised::Changed
            {
                return Err(io::Error::other(format!(
                    "{} changed while its links were updated",
                    page.display()
                )));
            }
        }
        Ok(())
    }
}

/// A folder of a shift that only held runtime markers: they go, and the folder once it is empty.
///
/// # Errors
/// The markers cannot be told, or the folder cannot be read.
pub fn retire_markers_of(site: &Site, live: &Path) -> Result<Vec<Unfiled>, String> {
    let left = retire(&markers(site, live)?);
    remove_empty(live).map_err(|e| format!("{} could not be removed: {e}", live.display()))?;
    Ok(left)
}

/// Remove the empty folders under `dir`, deepest first, and `dir` itself once empty.
fn remove_empty(dir: &Path) -> io::Result<()> {
    for sub in folders_in(dir) {
        remove_empty(&sub)?;
    }
    if fs::read_dir(dir)?.next().is_none() {
        fs::remove_dir(dir)?;
    }
    Ok(())
}

/// One file or link moved to `to`, which is not there yet; copied, read back and then removed when
/// the two places are on different filesystems.
fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |e: io::Error| format!("it could not move to {}: {e}", to.display());
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(failed)?;
    }
    match fs::rename(from, to) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices && is_plain_file(from) => {
            let bytes = fs::read(from).map_err(failed)?;
            write::replace_bytes(to, &bytes).map_err(failed)?;
            if fs::read(to).map_err(failed)? != bytes {
                return Err(format!("{} does not read back as written", to.display()));
            }
            fs::remove_file(from).map_err(failed)
        }
        moved => moved.map_err(failed),
    }
}

fn ended(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_owned()
    } else {
        format!("{text}\n")
    }
}

/// The page two copies are when they differ only in what the runtime writes into it: the live one,
/// which it wrote to last, unless only the filed one holds what the runtime measured.
#[must_use]
pub(crate) fn one_page<'a>(live: &'a str, filed: &'a str) -> Option<&'a str> {
    (authored(live) == authored(filed)).then(|| {
        if is_measured(live) || !is_measured(filed) {
            live
        } else {
            filed
        }
    })
}

/// The path as a Git ignore pattern that names it alone.
fn ignore_pattern(path: &str) -> String {
    let mut out = String::new();
    for c in path.chars() {
        if matches!(c, '\\' | '*' | '?' | '[' | ' ') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The list above its first item, without the blank lines that lead to it.
fn contract(text: &str) -> &str {
    let first = blocks(text).first().and_then(|b| text.find(&b.text));
    text[..first.unwrap_or(text.len())].trim_end()
}

/// The filed list with the live one's items it lacks; `None` when they are not one list: another
/// contract, or an item that reads differently on the two sides.
fn merged_list(live: &str, filed: &str) -> Option<String> {
    if contract(live) != contract(filed) {
        return None;
    }
    let there = blocks(filed);
    let mut add = String::new();
    for item in blocks(live) {
        if there.iter().any(|b| b.text == item.text) {
            continue;
        }
        if there.iter().any(|b| {
            (&b.id, &b.label) == (&item.id, &item.label) || !b.id.is_empty() && b.id == item.id
        }) {
            return None;
        }
        add.push_str(&item.text);
        add.push('\n');
    }
    Some(if add.is_empty() {
        filed.to_owned()
    } else {
        plan::insert_items(filed, &add)
    })
}

/// The filed log with the lines the live one gained after it, which an earlier attempt may have
/// added already.
pub(crate) fn merged_log(live: &str, filed: &str) -> String {
    let body = live
        .split_once('\n')
        .filter(|(head, _)| head.starts_with("# "))
        .map_or(live, |(_, body)| body);
    let filed = ended(filed);
    let body = ended(body);
    if body.trim().is_empty() || filed.ends_with(&body) {
        return filed;
    }
    filed + &body
}

/// The filed log of entries with each entry, reference and line of the live one below its rule
/// that it lacks; a pointer to what was filed has nothing to point at any more.
fn merged_entries(live: &str, filed: &str) -> String {
    let read = inbox::read(live);
    let rule = read.rule.unwrap_or(0);
    let mut out = ended(filed);
    let mut at = 0;
    for piece in &read.pieces {
        let (start, count, text) = match piece {
            Piece::Kept(text) => (at + 1, 1, text.as_str()),
            Piece::Entry { start, text } => (*start, text.split('\n').count(), text.as_str()),
        };
        at = start + count - 1;
        let text = text.trim_end();
        let dropped = start <= rule
            || text.is_empty()
            || text.starts_with("# ")
            || text.trim_start_matches("- ").starts_with("Filed:");
        if dropped || format!("\n{out}").contains(&format!("\n{text}\n")) {
            continue;
        }
        out.push_str(text);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_filed_in_parts_gains_only_what_it_lacks_however_often_it_is_tried() {
        let filed = "# Shift Log\n- one\n";
        let live = "# Shift Log\n- two\n";
        let once = merged_log(live, filed);
        assert_eq!(once, "# Shift Log\n- one\n- two\n");
        assert_eq!(merged_log(live, &once), once);
        let filed = "# Snag Log\n\n---\n\n- a · fixed in x\n";
        let live = "# Snag Log\n\nHow.\n\n---\n\n- a · fixed in x\n- b · ignored\n  why\n\nFiled: [n](x.md)\nCarried forward: [c](y.md) · open when filed on d\n";
        let once = merged_entries(live, filed);
        assert_eq!(
            once,
            "# Snag Log\n\n---\n\n- a · fixed in x\n- b · ignored\n  why\nCarried forward: [c](y.md) · open when filed on d\n"
        );
        assert_eq!(merged_entries(live, &once), once);
    }

    #[test]
    fn a_page_that_differs_only_in_what_the_runtime_writes_is_one_page() {
        let early = "# 1. One\n\n<!-- nightshift:nav -->\n[Index](./README.md) · [next](./2.md)\n<!-- /nightshift:nav -->\n\n<!-- usage -->\nfive\n<!-- /usage -->\n\nDone.\n";
        let late = "# 1. One\n\n<!-- nightshift:nav -->\n[Index](./README.md)\n<!-- /nightshift:nav -->\n\n<!-- usage -->\nnine\n<!-- /usage -->\n\nDone.\n\n<!-- commands -->\n| ls |\n<!-- /commands -->\n\n<!-- item: 1. One -->\n";
        assert_eq!(one_page(late, early), Some(late));
        assert_eq!(one_page("# 1. One\n\nDone.\n", late), Some(late));
        for other in [
            "# 1. Two\n\nDone.\n",
            "# 1. One\n\nDone. More.\n",
            "# 1. One\n\n<!-- usage -->\nDone.\n",
        ] {
            assert_eq!(one_page(other, early), None, "{other}");
        }
    }

    #[test]
    fn a_list_filed_in_parts_is_one_list_again_and_two_versions_of_an_item_are_not() {
        let head = "# P\n\n## Items\n\n";
        let filed = format!("{head}- [x] **1. A.** <!-- id: aa11 -->\n");
        let live = format!("{head}- [ ] **2. B.** <!-- id: bb22 -->\n  - do\n");
        let one = merged_list(&live, &filed).unwrap();
        assert_eq!(
            one,
            format!("{filed}- [ ] **2. B.** <!-- id: bb22 -->\n  - do\n")
        );
        assert_eq!(merged_list(&live, &one), Some(one.clone()));
        let other = live.replace("  - do", "  - do not");
        assert_eq!(merged_list(&other, &one), None);
        assert_eq!(merged_list(&live.replace("# P", "# Q"), &one), None);
    }
}
