//! Moving a workspace's state into the current layout, on disk.
//!
//! The layout table is the whole plan: every file found at an earlier path of a key moves to that
//! key's current path, whichever layout the workspace started in, so a legacy workspace, a move cut
//! short and a folder tidied by hand are served alike, and a second run finds nothing to do.
//! [`plan`] changes nothing: it works out every step from the state folder as it is, and [`apply`]
//! takes exactly those. A journal holds the steps until the last one is taken, so an apply cut
//! short is finished from it, never from what the half-moved folder looks like. Nothing is deleted
//! or overwritten, and the state-version marker is written last.

mod filed;
mod halves;
mod ignore;
mod layout4;
mod links;
mod named;
mod old_lists;
mod place;
mod records;
mod settings;
mod settings_only;
mod steps;
#[cfg(test)]
mod tests;
mod waiting;

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{
    shifts, Row, RowKind, AGENTS_FOLDER, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER,
    LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, SHIFTS_FOLDER, WORKTREES_FOLDER,
};
use nightshift_domain::migrate::{offer, Change, Links, Record, Whole};
use nightshift_domain::state_kind::{refuse_message, StateKind};
use serde_json::Value;

use layout4::Place;
use old_lists::NewFiles;
pub(crate) use settings::current_rules;
use steps::{Disk, Setting, Step, Steps};

use crate::process::{recorded, Alive};
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder, kind, version_text};
use crate::workspace::no_records;

const RULES_TEMPLATE: &str =
    include_str!("../../../../plugins/nightshift/config/nightshift-rules-template.json");
const SCHEMA_PREVIOUS: &str =
    include_str!("../../../../plugins/nightshift/lib/rules-schema-previous.txt");

/// Moves of state paths, `(from, to)`, in the order they are made.
type Moves = [(String, String)];

/// The key of the journal that holds an apply's steps until the last one is taken.
const JOURNAL_KEY: &str = "migration-moves";

/// The keys whose earlier paths the layout-4 steps move a whole folder at a time: the waiting
/// plans, each into a folder of its own.
const WHOLE_FOLDER_KEYS: [&str; 1] = ["plans"];

/// Whether anything, even a dangling link, is at `path`.
fn entry(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// The names in a folder, dot names included, in byte order.
fn ls(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    });
    names.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    names
}

/// A `case` pattern with `*` wildcards, the only kind the layout table writes: `*` matches any
/// run of characters, `/` and a leading dot included.
fn glob_match(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// A migration of one workspace.
struct Plan<'a> {
    site: &'a Site,
    ns: PathBuf,
    rows: Vec<Row>,
    /// Every key that names a file or folder, table order: read once, as the rows never change.
    keys: Vec<String>,
    run: Option<String>,
    several: bool,
    version: String,
    /// The archive folder, once it was asked for.
    archive: OnceCell<String>,
    /// Whether Git shares the archive, so a folder in it is tagged with its shift's identity.
    shared: bool,
    /// Whether the marker names an earlier layout. A clone that pulled a migration is not behind,
    /// though private files of its own are still at the earlier places.
    behind: bool,
}

impl<'a> Plan<'a> {
    fn new(site: &'a Site) -> Self {
        let rows = site.table().rows().to_vec();
        let per_run = site
            .table()
            .path_at(LAYOUT_VERSION, "punch-list")
            .is_some_and(nightshift_domain::layout::is_per_shift);
        let (run, several) = if per_run {
            match run_name(site, &rows) {
                Some(r) => (Some(r), false),
                None => (None, true),
            }
        } else {
            (None, false)
        };
        let keys = resolving_keys(&rows);
        Self {
            site,
            ns: site.state().root().to_path_buf(),
            rows,
            keys,
            run,
            several,
            version: version_text(site).unwrap_or_default(),
            archive: OnceCell::new(),
            shared: false,
            behind: kind(site.workspace()) == StateKind::Legacy,
        }
    }
}

impl Plan<'_> {
    fn abs(&self, rel: &str) -> PathBuf {
        self.ns.join(rel)
    }

    /// Every key that names a file or folder, table order.
    fn keys(&self) -> Vec<String> {
        self.keys.clone()
    }

    /// Every path `key` has had, oldest first.
    fn paths(&self, key: &str) -> Vec<String> {
        self.rows
            .iter()
            .filter(|r| r.key == key)
            .map(|r| r.path.clone())
            .collect()
    }

    /// The field or retired keys, table order.
    fn kind_keys(&self, kind: RowKind) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for r in &self.rows {
            if r.kind == kind && !out.contains(&r.key) {
                out.push(r.key.clone());
            }
        }
        out
    }

    /// `key`'s current path, the shift this move fills written for its `*`.
    fn cur(&self, key: &str) -> Option<String> {
        let rel = self.site.table().path_at(LAYOUT_VERSION, key)?;
        Some(filled(rel, self.run.as_deref().unwrap_or("*")))
    }

    /// A table path as this move sees it: a per-shift file names the shift it goes into and every
    /// shift and agent there is, under the folders of either layout.
    fn concrete(&self, path: &str) -> Vec<String> {
        let Some(rest) = nightshift_domain::layout::shift_tail(path) else {
            return vec![path.to_owned()];
        };
        let mut out: Vec<String> = self.run.iter().map(|run| filled(path, run)).collect();
        for folder in self.shift_folders() {
            let at = under(&folder, rest);
            if !out.contains(&at) {
                out.push(at);
            }
        }
        out
    }

    /// The folder of every live shift, and of every agent in it, in either layout.
    fn shift_folders(&self) -> Vec<String> {
        let mut out = Vec::new();
        for name in self.shift_names() {
            for root in [LAYOUT_3_SHIFTS_FOLDER, SHIFTS_FOLDER] {
                let shift = under(root, &name);
                for agents in [LAYOUT_3_AGENTS_FOLDER, AGENTS_FOLDER] {
                    let agents = under(&shift, agents);
                    out.extend(ls(&self.abs(&agents)).iter().map(|a| under(&agents, a)));
                }
                out.push(shift);
            }
        }
        out.retain(|f| is_plain_folder(&self.abs(f)));
        out
    }

    fn concrete_rows(&self, key: &str) -> Vec<String> {
        self.paths(key)
            .iter()
            .flat_map(|p| self.concrete(p))
            .collect()
    }

    /// Whether `path` is the current path of another key this workspace's version already uses.
    fn claimed(&self, path: &str, key: &str) -> bool {
        let Ok(ver) = self.version.parse::<u32>() else {
            return false;
        };
        self.keys().iter().filter(|o| *o != key).any(|other| {
            if self.cur(other).as_deref() != Some(path) {
                return false;
            }
            self.rows
                .iter()
                .filter(|r| r.key == *other && r.since <= LAYOUT_VERSION)
                .map(|r| r.since)
                .max()
                .is_some_and(|since| ver >= since)
        })
    }

    /// `old -> new` for every earlier path of every key.
    fn carry(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for key in self.keys() {
            let Some(cur) = self.cur(&key) else { continue };
            if cur.contains('*') {
                continue;
            }
            for p in self.paths(&key) {
                if !p.is_empty() && p != cur && !self.claimed(&p, &key) {
                    out.push((p, cur.clone()));
                }
            }
        }
        out
    }

    /// A Markdown file with every relative link written as the state path it names.
    fn canon(&self, rel: &str, carry: &Moves) -> String {
        let text = fs::read_to_string(self.abs(rel)).unwrap_or_default();
        let dir = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        let none = |_: &str| false;
        Links {
            was: &none,
            exists: &none,
            made: carry,
            moves: carry,
            from: dir.clone(),
            dir,
            olds: vec![String::new()],
            canon: true,
            textpaths: false,
            whole: Whole {
                homes: &[],
                home: "",
                moves: &[],
            },
        }
        .run(&text)
        .0
    }

    /// How an earlier path meets its current one: `move`, `same`, `empty` or `conflict`.
    fn judge(&self, from: &str, to: &str, carry: &Moves) -> &'static str {
        let (src, dst) = (self.abs(from), self.abs(to));
        if self.parent_blocked(&dst) {
            return "conflict";
        }
        if !entry(&dst) {
            return "move";
        }
        let files = is_plain_file(&src) && is_plain_file(&dst);
        if files && fs::read(&src).ok() == fs::read(&dst).ok() {
            return "same";
        }
        if files
            && from.contains(".md")
            && is_md(to)
            && self.canon(from, carry) == self.canon(to, carry)
        {
            return "same";
        }
        if is_plain_folder(&src) && is_plain_folder(&dst) && ls(&src).is_empty() {
            return "empty";
        }
        if is_plain_folder(&src) && is_plain_folder(&dst) && ls(&dst).is_empty() {
            return "move";
        }
        "conflict"
    }

    /// Whether a folder above `dst`, inside the state directory, is a file or a link.
    fn parent_blocked(&self, dst: &Path) -> bool {
        dst.ancestors()
            .skip(1)
            .take_while(|p| *p != self.ns && !p.as_os_str().is_empty())
            .any(|p| {
                let link = fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
                entry(p) && (!p.is_dir() || link)
            })
    }

    /// The first file at an earlier path of a per-run key, outside `runs/`.
    fn leftover(&self, key: &str, cur: &str) -> Option<String> {
        for p in self.paths(key) {
            let in_a_shift = [
                nightshift_domain::layout::SHIFTS_FOLDER,
                nightshift_domain::layout::LAYOUT_3_SHIFTS_FOLDER,
            ]
            .iter()
            .any(|root| p.starts_with(&format!("{root}/")));
            if p.is_empty() || p == cur || in_a_shift {
                continue;
            }
            if p.contains('*') {
                if let Some(rel) = self.unclaimed_match(&p, key) {
                    return Some(rel);
                }
            } else if entry(&self.abs(&p)) && !self.claimed(&p, key) {
                return Some(p);
            }
        }
        None
    }

    /// The first entry matching the wildcard path `p` that no other key of this version claims.
    fn unclaimed_match(&self, p: &str, key: &str) -> Option<String> {
        let (parent, pattern) = p.rsplit_once('/').map_or(("", p), |(d, f)| (d, f));
        ls(&self.abs(parent))
            .into_iter()
            .filter(|name| {
                glob_match(pattern, name) && !(pattern.starts_with('*') && name.starts_with('.'))
            })
            .map(|name| under(parent, &name))
            .find(|rel| !self.claimed(rel, key))
    }

    /// Where a file key sits now: its current path when it exists, else the first earlier one.
    fn live_file(&self, key: &str) -> Option<String> {
        let cur = self.cur(key)?;
        if entry(&self.abs(&cur)) {
            return Some(cur);
        }
        self.paths(key)
            .into_iter()
            .find(|p| !p.is_empty() && *p != cur && entry(&self.abs(p)))
    }

    /// The armed marker of a shift nobody stopped, at a place the project's version no longer reads: a
    /// clone that pulled a migration can have one.
    fn armed_elsewhere(&self) -> Option<String> {
        let read: Vec<PathBuf> = self
            .site
            .each_shift()
            .iter()
            .filter_map(|shift| shift.path("armed"))
            .collect();
        self.concrete_rows("armed").into_iter().find(|p| {
            let marker = self.abs(p);
            marker.is_file() && !read.contains(&marker)
        })
    }

    fn refusals(&self, out: &mut Vec<Record>) {
        // A paused shift goes on from its new place.
        if let Some((shift, who)) = crate::records_move::shifts_at_work(self.site).first() {
            out.push(Record::Refuse(crate::records_move::stop_first(shift, who)));
        } else if let Some(p) = self.armed_elsewhere() {
            out.push(Record::Refuse(format!(
                "the shift is armed ({p}) - clock out, or run Reset, first"
            )));
        }
        for p in self.concrete_rows("watchman") {
            let Some([pid, start, ..]) = crate::control::pidfile(&self.abs(&p)) else {
                continue;
            };
            if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            if recorded(&pid, &start) == Alive::Yes {
                out.push(Record::Refuse(format!(
                    "a watchman is running (pid {pid}, {p}) - stop it with Stop or Reset first"
                )));
            }
        }
        for key in ["lock", "lease-lock"] {
            for p in self.concrete_rows(key) {
                if entry(&self.abs(&p)) {
                    out.push(Record::Refuse(format!(
                        "a lock is held ({p}) - let the operation finish, or run Reset if nothing is running"
                    )));
                }
            }
        }
    }

    fn judged(
        &self,
        from: &str,
        to: &str,
        moves: &mut Vec<(String, String)>,
        carry: &Moves,
        out: &mut Vec<Record>,
    ) {
        let land = landing(moves, to);
        match self.judge(from, land.as_deref().unwrap_or(to), carry) {
            "move" => {
                out.push(Record::Move(from.to_owned(), to.to_owned()));
                moves.push((from.to_owned(), to.to_owned()));
            }
            v @ ("same" | "empty") => {
                out.push(Record::Leave(from.to_owned(), to.to_owned(), v.to_owned()));
            }
            _ if !self.behind
                && is_plain_folder(&self.abs(from))
                && is_plain_folder(&self.abs(to)) =>
            {
                let (src, dst) = (Place::still(from), Place::still(to));
                let names = ls(&self.abs(from));
                let mut joined = layout4::Moves::default();
                if self.settle((src, dst), layout4::AS_NAMED, &names, &mut joined, out) {
                    joined.empty(src, to);
                }
                joined.prunes(out);
                moves.extend(joined.list);
            }
            _ => out.push(self.clash(from, to)),
        }
    }

    /// The record for a file whose place another holds. A first migration is refused whole until
    /// one is kept; in a clone that pulled one, only that file waits.
    fn clash(&self, from: &str, to: &str) -> Record {
        if self.behind {
            Record::Conflict(from.to_owned(), to.to_owned(), String::new())
        } else {
            Record::Stays(from.to_owned(), to.to_owned())
        }
    }

    /// Whether the folders `p` is in, or is, were already joined entry by entry.
    fn joined(&self, p: &str, moves: &Moves, out: &[Record]) -> bool {
        !self.behind
            && (moves.iter().any(|(src, _)| inside_of(src, p).is_some())
                || out.iter().any(
                    |r| matches!(r, Record::Stays(a, _) | Record::Leave(a, ..) if inside_of(a, p).is_some()),
                ))
    }

    /// Every file found at an earlier path of its key, bound for its current one.
    fn moves(&self, carry: &Moves, out: &mut Vec<Record>) -> Vec<(String, String)> {
        let mut moves: Vec<(String, String)> = Vec::new();
        for key in self.keys() {
            let Some(cur) = self.cur(&key) else { continue };
            if self.several && nightshift_domain::layout::is_per_shift(&cur) {
                if let Some(p) = self.leftover(&key, &cur) {
                    out.push(Record::Unplaced(format!(
                        "{p} stays: runs/ holds several shifts, so it has no single shift to move into"
                    )));
                }
                continue;
            }
            self.key_moves(&key, &cur, &mut moves, carry, out);
        }
        moves
    }

    /// The moves of one key's earlier paths to its current path `cur`.
    fn key_moves(
        &self,
        key: &str,
        cur: &str,
        moves: &mut Vec<(String, String)>,
        carry: &Moves,
        out: &mut Vec<Record>,
    ) {
        if WHOLE_FOLDER_KEYS.contains(&key) {
            return;
        }
        for p in self.paths(key) {
            if p.is_empty() || p == cur || layout4::moved_whole(&p) {
                continue;
            }
            if p.contains('*') {
                self.wildcard_moves(key, cur, &p, moves, carry, out);
                continue;
            }
            if !entry(&self.abs(&p))
                || self.claimed(&p, key)
                || carried_by(moves, &p, cur)
                || self.joined(&p, moves, out)
            {
                continue;
            }
            self.judged(&p, cur, moves, carry, out);
        }
    }

    /// The moves of every instance of the wildcard path `p` to the same instance of `cur`.
    fn wildcard_moves(
        &self,
        key: &str,
        cur: &str,
        p: &str,
        moves: &mut Vec<(String, String)>,
        carry: &Moves,
        out: &mut Vec<Record>,
    ) {
        let (prefix, suffix) = p.split_once('*').unwrap_or((p, ""));
        let (parent, lead) = prefix
            .rsplit_once('/')
            .map_or(("", prefix), |(d, l)| (d, l));
        let dir = if parent.is_empty() {
            self.ns.clone()
        } else {
            self.abs(parent)
        };
        let (cpre, cpost) = cur.split_once('*').unwrap_or((cur, ""));
        for name in ls(&dir) {
            let Some(inst) = instance(&name, lead, suffix) else {
                continue;
            };
            let rel = under(parent, &name);
            let to = format!("{cpre}{inst}{cpost}");
            if self.claimed(&rel, key)
                || carried_by(moves, &rel, &to)
                || self.joined(&rel, moves, out)
            {
                continue;
            }
            self.judged(&rel, &to, moves, carry, out);
        }
    }

    /// The rules file's `$schema`, when it is a URL an earlier plugin wrote.
    fn schema(&self, out: &mut Vec<Record>) {
        let Some(rel) = self.cur("rules") else { return };
        let Some(doc) = fs::read_to_string(self.abs(&rel))
            .ok()
            .filter(|_| is_plain_file(&self.abs(&rel)))
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return;
        };
        let Some(Value::String(cur)) = doc.get("$schema") else {
            return;
        };
        let want = serde_json::from_str::<Value>(RULES_TEMPLATE)
            .ok()
            .and_then(|t| t.get("$schema").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_default();
        if want.is_empty() {
            return;
        }
        if SCHEMA_PREVIOUS
            .lines()
            .map(|l| l.trim_end_matches('\r'))
            .any(|old| !old.is_empty() && old == cur)
        {
            out.push(Record::Schema(rel, cur.clone(), want));
        }
    }

    /// Anything this layout has no name for, named so nothing is a surprise.
    fn unknowns(&self, out: &mut Vec<Record>) {
        let root = self.archive_root();
        let of = |k: &dyn Fn(RowKind) -> bool| -> Vec<String> {
            self.rows
                .iter()
                .filter(|r| k(r.kind))
                .map(|r| r.path.clone())
                .collect()
        };
        let known = of(&|k| k.resolves());
        let strays = of(&|k| k == RowKind::Stray);
        let groups = of(&|k| k == RowKind::Group);
        for rel in ls(&self.ns) {
            // The shifts' checkouts are repositories of their own, in one place in every layout.
            if rel == root || rel == WORKTREES_FOLDER {
                continue;
            }
            if named(&rel, &strays) {
                out.push(Record::Stray(rel));
                continue;
            }
            if !named(&rel, &known) {
                out.push(Record::Unknown(rel));
                continue;
            }
            if is_plain_folder(&self.abs(&rel)) && named(&rel, &groups) {
                out.extend(
                    ls(&self.abs(&rel))
                        .into_iter()
                        .map(|f| format!("{rel}/{f}"))
                        .filter(|inner| !named(inner, &known))
                        .map(Record::Unknown),
                );
            }
        }
    }
}

/// The parsed settings file cached for `file`, loaded with `load` on first use.
fn cached_doc<'d>(
    docs: &'d mut Vec<(String, Value)>,
    file: &str,
    load: impl FnOnce() -> Option<Value>,
) -> Option<&'d mut Value> {
    let i = if let Some(i) = docs.iter().position(|(f, _)| f == file) {
        i
    } else {
        docs.push((file.to_owned(), load()?));
        docs.len() - 1
    };
    Some(&mut docs[i].1)
}

/// One earlier setting name `oldv` of `newv` in `doc`: renamed when `newv` is absent, dropped
/// when it holds the same value, else a conflict naming `rel`, the file found, and `to`, its
/// current path.
fn renamed_setting(
    doc: &mut Value,
    (rel, to): (&str, &str),
    oldv: &str,
    newv: &str,
    out: &mut Vec<Record>,
) {
    let Some(was) = at(doc, oldv).cloned() else {
        return;
    };
    match at(doc, newv).cloned() {
        None => {
            out.push(Record::Rename(
                to.to_owned(),
                oldv.to_owned(),
                newv.to_owned(),
            ));
            rename_key(doc, oldv, newv);
        }
        Some(now)
            if nightshift_domain::json::canonical(&now)
                == nightshift_domain::json::canonical(&was) =>
        {
            out.push(Record::Drop(
                to.to_owned(),
                oldv.to_owned(),
                newv.to_owned(),
            ));
            drop_key(doc, oldv);
        }
        Some(_) => out.push(Record::Conflict(
            rel.to_owned(),
            to.to_owned(),
            format!("holds both {oldv} and {newv} with different values"),
        )),
    }
}

/// What follows `cur` in `now`: empty when they are the same path, `/rest` when `now` lies
/// inside `cur`, else `None`.
fn inside_of(now: &str, cur: &str) -> Option<String> {
    if now == cur {
        return Some(String::new());
    }
    now.strip_prefix(&format!("{cur}/"))
        .map(|rest| format!("/{rest}"))
}

/// `name` inside the state-relative folder `parent`, the state root when `parent` is empty.
fn under(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// The part of `name` the `*` of `lead*suffix` stands for: `None` when `name` does not match,
/// matches with nothing, or is a dot name a pattern with no lead would pick up.
fn instance<'n>(name: &'n str, lead: &str, suffix: &str) -> Option<&'n str> {
    if lead.is_empty() && name.starts_with('.') {
        return None;
    }
    let inst = name.strip_prefix(lead)?.strip_suffix(suffix)?;
    (!inst.is_empty()).then_some(inst)
}

/// Whether `rel` is one of `list`'s paths, a `*` path matching as a pattern.
fn named(rel: &str, list: &[String]) -> bool {
    list.iter().any(|p| {
        if p.contains('*') {
            glob_match(p, rel)
        } else {
            p == rel
        }
    })
}

/// Where `p` is once this run's moves are made.
fn carried_first(moves: &Moves, p: &str) -> String {
    for (src, dst) in moves {
        if p == src {
            return dst.clone();
        }
        if let Some(rest) = p.strip_prefix(&format!("{src}/")) {
            return format!("{dst}/{rest}");
        }
    }
    p.to_owned()
}

/// Whether a folder move already planned takes `from` to `to`.
fn carried_by(moves: &Moves, from: &str, to: &str) -> bool {
    moves.iter().any(|(src, dst)| {
        from.strip_prefix(&format!("{src}/"))
            .is_some_and(|rest| to == format!("{dst}/{rest}"))
    })
}

/// The path whose planned move puts something at `to`.
fn landing(moves: &Moves, to: &str) -> Option<String> {
    moves.iter().find_map(|(src, dst)| {
        if to == dst {
            return Some(src.clone());
        }
        to.strip_prefix(&format!("{dst}/"))
            .map(|rest| format!("{src}/{rest}"))
    })
}

/// Every path under `dir`, as `(relative, is_file)`: `.git` entries are left out, and a folder
/// that holds a repository of its own is named but not walked.
fn walk(root: &Path, dir: &Path, visit: &mut dyn FnMut(&str, bool)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.filter_map(Result::ok) {
        let path = e.path();
        if e.file_name() == crate::git::GIT_FOLDER {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let Ok(t) = e.file_type() else { continue };
        visit(&rel, t.is_file());
        // A repository of its own, such as a run's worktree, holds that repository's files.
        if t.is_dir() && !crate::git::holds_repository(&path) {
            walk(root, &path, visit);
        }
    }
}

/// The shift a plan record's last `started` line names, and the revision it started from.
fn record_started(file: &Path) -> Option<(String, String)> {
    let text = fs::read_to_string(file).ok()?;
    let mut found = None;
    for line in text.lines().filter(|l| l.starts_with("- started · ")) {
        let (mut run, mut revision) = (None, None);
        for part in line.split(" · ").skip(1) {
            let part = part.trim_end_matches('\r');
            if let Some(r) = crate::plan_record::shift_named(part) {
                run = Some(r.to_owned());
            } else if let Some(r) = part.strip_prefix("revision ") {
                revision = Some(r.to_owned());
            }
        }
        if let Some(run) = run.filter(|r| !r.is_empty()) {
            found = Some((run, revision.unwrap_or_default()));
        }
    }
    found
}

/// `(where it is before the first move, where it ends)` for every move of `moves`, made one
/// after another in their order.
fn composed(moves: &Moves) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (from, to) in moves {
        let first = before(&out, from);
        for e in &mut out {
            if let Some(rest) = inside_of(&e.1, from) {
                e.1 = format!("{to}{rest}");
            }
        }
        out.push((first, to.clone()));
    }
    out
}

/// Where `path`, as it is once the moves of `map` are made, was before them.
fn before(map: &Moves, path: &str) -> String {
    map.iter()
        .filter_map(|(o, f)| inside_of(path, f).map(|rest| (f.len(), format!("{o}{rest}"))))
        .max_by_key(|(n, _)| *n)
        .map_or_else(|| path.to_owned(), |(_, p)| p)
}

/// The key-by-key moves, each planned from where its file is now, put in an order they can be
/// made in one after another: a file moves out of a folder before the folder itself moves, the
/// deepest source first. `records` holds their `move` records, in the same order as `moves`.
fn inner_first(moves: &mut [(String, String)], records: &mut [Record]) {
    let depth = |p: &str| p.matches('/').count();
    moves.sort_by_key(|(from, _)| std::cmp::Reverse(depth(from)));
    let mut sorted = moves.iter();
    for r in records.iter_mut() {
        if let Record::Move(a, b) = r {
            if let Some((from, to)) = sorted.next() {
                a.clone_from(from);
                b.clone_from(to);
            }
        }
    }
}

/// The moves and catalog sorts a plan makes, in its order.
fn planned_moves(plan: &[Record]) -> Vec<(String, String)> {
    plan.iter()
        .filter_map(|r| match r {
            Record::Move(a, b) | Record::Sort(a, b) => Some((a.clone(), b.clone())),
            _ => None,
        })
        .collect()
}

/// Whether a path names a Markdown file, by its extension as written.
fn is_md(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e == "md")
}

/// The value at a dotted path.
fn at<'v>(doc: &'v Value, dotted: &str) -> Option<&'v Value> {
    dotted.split('.').try_fold(doc, |v, part| v.get(part))
}

/// The setting at the dotted path `from` moved to `to`, a name beside it in the same block.
fn rename_key(doc: &mut Value, from: &str, to: &str) {
    let (parent, old) = from.rsplit_once('.').map_or(("", from), |(p, l)| (p, l));
    let new = to.rsplit_once('.').map_or(to, |(_, l)| l);
    let target = if parent.is_empty() {
        Some(doc)
    } else {
        parent.split('.').try_fold(doc, |v, part| v.get_mut(part))
    };
    if let Some(Value::Object(map)) = target {
        if let Some(v) = map.remove(old) {
            map.insert(new.to_owned(), v);
        }
    }
}

fn drop_key(doc: &mut Value, dotted: &str) {
    let (parent, last) = dotted
        .rsplit_once('.')
        .map_or(("", dotted), |(p, l)| (p, l));
    let target = if parent.is_empty() {
        Some(doc)
    } else {
        parent.split('.').try_fold(doc, |v, part| v.get_mut(part))
    };
    if let Some(Value::Object(map)) = target {
        map.remove(last);
    }
}

/// The run folder a live shift moves into: the only run, or the name `runs.layout` gives it.
/// `None` when the shifts folder already holds several shifts.
/// Every key of `rows` that names a file or folder, each once, table order.
fn resolving_keys(rows: &[Row]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in rows {
        if r.kind.resolves() && !out.contains(&r.key) {
            out.push(r.key.clone());
        }
    }
    out
}

/// The text the project's own rules file holds at `block.key`, as the owner wrote it, read as
/// plain JSON: the file may still hold the settings of an earlier layout, which the rules reader
/// no longer takes.
pub(crate) fn rules_value(site: &Site, block: &str, key: &str) -> Option<String> {
    let path = site.path("rules").filter(|p| is_plain_file(p))?;
    let doc = crate::rule_change::document(&path).ok()?;
    doc.get(block)?
        .get(key)?
        .as_str()
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

impl Plan<'_> {
    /// The value the project's own rules file holds at `block.key`.
    fn rules_value(&self, block: &str, key: &str) -> Option<String> {
        rules_value(self.site, block, key)
    }
}

fn run_name(site: &Site, rows: &[Row]) -> Option<String> {
    let all = shifts(site.state());
    match all.as_slice() {
        [one] => return Some(one.clone()),
        [] => {}
        _ => return None,
    }
    let ns = site.state().root();
    let title = rows
        .iter()
        .filter(|r| r.key == "punch-list" && !r.path.contains('*'))
        .map(|r| ns.join(&r.path))
        .find(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .map_or_default(|t| nightshift_domain::punch::shift_name(&t));
    let id = site
        .path("ended")
        .and_then(|e| crate::records::field(&e, "shiftId"))
        .unwrap_or_else(|| "unknown".to_owned());
    let layout = rules_value(site, "runs", "layout")
        .or_else(|| rules_value(site, "shifts", "layout"))
        .filter(|v| matches!(v.as_str(), "date" | "shift" | "name" | "date-name"))
        .unwrap_or_else(|| "name".to_owned());
    Some(nightshift_domain::archive::named_base(
        &layout,
        &crate::clock::today(),
        &id,
        &title,
    ))
}

/// What a migration of one workspace does: the records an owner reads, and the steps an apply
/// takes, worked out together so the two never differ.
#[derive(Debug, Clone)]
pub struct Migration {
    pub records: Vec<Record>,
    steps: Steps,
}

impl Migration {
    /// Whether it gives decisions of filed shifts files of their own, which the project's index of
    /// decisions then lists.
    #[must_use]
    pub fn files_decisions(&self) -> bool {
        self.steps
            .list
            .iter()
            .any(|step| matches!(step, Step::Page { .. }))
    }
}

/// The name of every shift marked at work, wherever its layout keeps it; empty for one a layout
/// without shift folders keeps.
#[must_use]
pub fn at_work(site: &Site) -> Vec<String> {
    let p = Plan::new(site);
    let mut names: Vec<String> = p
        .concrete_rows("armed")
        .iter()
        .filter(|marker| p.abs(marker).is_file())
        .map(|marker| {
            let mut folders = marker.split('/');
            match (folders.next(), folders.next(), folders.next()) {
                (Some(_), Some(name), Some(_)) => name.to_owned(),
                _ => String::new(),
            }
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The plan for `site`'s workspace. `Err` carries the refusal when there is no usable state folder.
///
/// # Errors
/// No state folder, one newer or malformed, or a journal or ignore rules that cannot be read.
pub fn plan(site: &Site) -> Result<Migration, String> {
    let (mut p, mut out) = plan_start(site)?;
    if let Some(steps) = Steps::journaled(&p.abs(&journal_path(site)))? {
        out.push(Record::Note(
            "an earlier apply stopped part way; what is left of it is below".into(),
        ));
        out.extend(steps.remaining(&p.ns));
        if let Some(to) = steps.marker {
            out.push(Record::Marker(p.version.clone(), to.to_string()));
        }
        return Ok(Migration {
            records: out,
            steps,
        });
    }
    p.shared = p.shares_archive()?;
    p.migration(out)
}

/// What every plan starts from: the workspace as it is, its version and what refuses a change now.
///
/// # Errors
/// No state folder, or one newer or malformed.
fn plan_start(site: &Site) -> Result<(Plan<'_>, Vec<Record>), String> {
    let ws = site.workspace();
    match kind(ws) {
        StateKind::Absent => {
            return Err(format!("{} - run Setup first", no_records(ws)));
        }
        k @ (StateKind::Future | StateKind::Malformed) => return Err(refuse_message(k)),
        _ => {}
    }
    let p = Plan::new(site);
    let mut out = vec![Record::State(p.version.clone())];
    p.refusals(&mut out);
    Ok((p, out))
}

/// The plan that makes only the moves of `named`, each a record and the place in a shift's folder
/// somebody found it belongs at, both relative to the state folder. A move that cannot be made
/// refuses them all.
///
/// # Errors
/// As [`plan`].
pub fn plan_named(site: &Site, named: &Moves) -> Result<Migration, String> {
    let (p, mut out) = plan_start(site)?;
    if entry(&p.abs(&journal_path(site))) {
        out.push(Record::Refuse(
            "an earlier apply stopped part way - finish it with ns migrate-state --apply, then name the moves again".into(),
        ));
        return Ok(Migration {
            records: out,
            steps: Steps::default(),
        });
    }
    p.named_moves(named, out)
}

/// The first file or folder of the project's live records still to move in a clone that pulled a
/// migration made in another: its own private files, which Git left at the earlier places. `None`
/// when there is none, or when only files whose place another holds are left.
///
/// # Errors
/// As [`plan`].
pub fn left_behind(site: &Site) -> Result<Option<String>, String> {
    let live = [LAYOUT_3_SHIFTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER];
    let root = site.state().root();
    if kind(site.workspace()) != StateKind::Current
        || !live.iter().any(|d| is_plain_folder(&root.join(d)))
    {
        return Ok(None);
    }
    Ok(plan(site)?.records.into_iter().find_map(|r| match r {
        Record::Move(from, _) if live.iter().any(|d| inside_of(&from, d).is_some()) => Some(from),
        _ => None,
    }))
}

/// What to tell somebody whose project has to be migrated before a shift of it starts: it is on an
/// earlier layout, or this clone pulled a migration and its own private files are still to follow.
/// `None` for a project that is where this version keeps it.
///
/// # Errors
/// As [`plan`].
pub fn due(site: &Site) -> Result<Option<String>, String> {
    if kind(site.workspace()) == StateKind::Legacy {
        let version = crate::state_dir::version_text(site).unwrap_or_default();
        return Ok(Some(format!(
            "this project is on layout {version}; move it to layout {LAYOUT_VERSION} with ns migrate-state --apply, then run this again"
        )));
    }
    Ok(left_behind(site)?.map(|place| format!(
        "this clone keeps private files at their earlier places ({place}); join them to the records it pulled with ns migrate-state --apply, then run this again"
    )))
}

/// What to tell somebody who starts a shift while a migration has changes to make that no shift has
/// to wait for: the project is on the current layout, and this version still has records to move or
/// write again. `None` when it has nothing to change.
///
/// # Errors
/// As [`plan`].
pub fn pending(site: &Site) -> Result<Option<String>, String> {
    const COMMAND: &str = "ns migrate-state";
    Ok(offer(&plan(site)?.records, COMMAND, LAYOUT_VERSION).map(|_| format!(
        "some of this project's records are not yet as this version keeps them; while no shift is running, preview the changes with {COMMAND}, then make them with {COMMAND} --apply"
    )))
}

/// Where the journal is kept, relative to the state folder.
fn journal_path(site: &Site) -> String {
    site.table()
        .path_at(LAYOUT_VERSION, JOURNAL_KEY)
        .unwrap_or(".migration-moves")
        .to_owned()
}

impl Plan<'_> {
    /// Every step of this workspace's migration, worked out from the state folder as it is, with
    /// its records after those of `out`.
    fn migration(&self, mut out: Vec<Record>) -> Result<Migration, String> {
        let carry = self.carry();
        let mut whole = self.layout4(&mut out);
        self.settings_only(&mut whole, &mut out);
        let placed = self.waiting_plans(&mut whole, &mut out);
        whole.prunes(&mut out);
        let mut moves = whole.list;
        let first = out.len();
        let mut each = self.moves(&carry, &mut out);
        inner_first(&mut each, &mut out[first..]);
        moves.extend(each);
        if let Some(plugin) = crate::plugin::root() {
            self.catalogs(&plugin, &mut moves, &mut out);
        }
        self.plan_records(&composed(&moves), &placed, &mut out);
        let mut map = composed(&planned_moves(&out));
        map.extend(whole.renamed);
        self.settings(&mut out);
        self.saved_settings(&map, &whole.kept, &mut out);
        self.worker_records(&map, &mut out);
        let home = if map.is_empty() {
            String::new()
        } else {
            self.written_home()?
        };
        let mut new = NewFiles::default();
        let edits = self.rewrites((&map, &carry), &home, &mut new, &mut out)?;
        let ignore = self.ignores(&map, &new.made, &mut out)?;
        self.schema(&mut out);
        self.unknowns(&mut out);
        if let Some(log) = self.cur("scheduled-log") {
            if moves.iter().any(|(_, to)| *to == log) {
                out.push(Record::Note("a schedule registered before this move writes its output to the log's earlier place; ns doctor names each one and what to write in it".into()));
            }
        }
        if self
            .cur("receipts-repo")
            .is_some_and(|f| self.abs(&f).is_dir())
            && !moves.is_empty()
        {
            out.push(Record::Note("the receipts repository shows each move once you commit; runtime/ is left out of it from now on".into()));
        }
        let mut list = steps_of(&out);
        list.extend(edits);
        list.extend(ignore);
        let behind = self.behind;
        let marker = behind.then_some(LAYOUT_VERSION);
        let mut hold = self.held();
        if hold.is_some() && list.is_empty() && !behind {
            out.extend(hold.clone().map(Record::Release));
        }
        if hold.is_none() && !list.is_empty() {
            hold = self.hold();
        }
        if behind {
            out.push(Record::Marker(
                self.version.clone(),
                LAYOUT_VERSION.to_string(),
            ));
        }
        Ok(Migration {
            records: out,
            steps: Steps { list, hold, marker },
        })
    }
}

/// The steps that make the moves, writes and settings changes `records` name, in their order: the
/// moves first, then what is written, the folders left empty, and the settings, each file once.
fn steps_of(records: &[Record]) -> Vec<Step> {
    let (mut moves, mut writes, mut prunes, mut schemas) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut settings: Vec<(String, Vec<Setting>)> = Vec::new();
    let mut set =
        |file: &String, change: Setting| match settings.iter_mut().find(|(f, _)| f == file) {
            Some((_, changes)) => changes.push(change),
            None => settings.push((file.clone(), vec![change])),
        };
    for r in records {
        match r {
            Record::Move(from, to) | Record::Sort(from, to) => moves.push(Step::Move {
                from: from.clone(),
                to: to.clone(),
                sort: matches!(r, Record::Sort(..)),
            }),
            Record::Write(file, text) | Record::Decision(file, text) => writes.push(Step::Write {
                file: file.clone(),
                text: text.clone(),
                decision: matches!(r, Record::Decision(..)),
            }),
            Record::Prune(dir) => prunes.push(Step::Prune(dir.clone())),
            Record::Rename(f, old, new) => set(f, Setting::Rename(old.clone(), new.clone())),
            Record::Drop(f, old, new) => set(f, Setting::Drop(old.clone(), new.clone())),
            Record::Retire(f, key) => set(f, Setting::Retire(key.clone())),
            Record::Schema(file, old, new) => schemas.push(Step::Schema {
                file: file.clone(),
                old: old.clone(),
                new: new.clone(),
            }),
            _ => {}
        }
    }
    let settings = settings
        .into_iter()
        .map(|(file, changes)| Step::Settings { file, changes });
    moves
        .into_iter()
        .chain(writes)
        .chain(prunes)
        .chain(settings)
        .chain(schemas)
        .collect()
}

/// Take the steps of a plan [`plan`] made and that holds no refusal or conflict.
///
/// # Errors
/// A move or write failed; whatever finished stands, and running it again completes it.
pub fn apply(site: &Site, migration: &Migration) -> io::Result<()> {
    let root = site.state().root();
    take(site, migration, &Disk::new(root, &journal_path(site)))
}

fn take(site: &Site, migration: &Migration, disk: &Disk<'_>) -> io::Result<()> {
    let marker = site
        .table()
        .path_at(LAYOUT_VERSION, "state-version")
        .ok_or_else(|| io::Error::other("the layout keeps no state-version"))?;
    migration.steps.take(disk, marker)
}

/// A per-shift layout path with its shift's `*` filled with `shift`, in the folder of the layout
/// the row belongs to; any other path as it is.
fn filled(path: &str, shift: &str) -> String {
    match nightshift_domain::layout::shift_tail(path) {
        Some(rest) => {
            let root = &path[..path.len() - rest.len() - "/*/".len()];
            format!("{root}/{shift}/{rest}")
        }
        None => path.to_owned(),
    }
}
