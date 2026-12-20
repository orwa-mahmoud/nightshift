//! Moving a workspace's state into the current layout, on disk.
//!
//! The layout table is the whole plan: every file found at an earlier path of a key moves to that
//! key's current path, whichever layout the workspace started in, so a legacy workspace, a move cut
//! short and a folder tidied by hand are served alike, and a second run finds nothing to do.
//! [`plan`] changes nothing; [`apply`] performs a plan. Nothing is deleted or overwritten, and the
//! state-version marker is written last.

mod layout4;
mod links;
mod records;
mod settings;
mod waiting;

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{shift_dir, shifts, Row, RowKind, LAYOUT_VERSION};
use nightshift_domain::migrate::{Change, Links, Mode, Record};
use nightshift_domain::state_kind::{refuse_message, StateKind};
use serde_json::Value;

use crate::process::{recorded, Alive};
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder, kind, version_text};

const RULES_TEMPLATE: &str =
    include_str!("../../../../plugins/nightshift/config/nightshift-rules-template.json");
const SCHEMA_PREVIOUS: &str =
    include_str!("../../../../plugins/nightshift/lib/rules-schema-previous.txt");

/// Moves of state paths, `(from, to)`, in the order they are made.
type Moves = [(String, String)];

/// The key of the journal an apply keeps of its moves, `(from, to)` a line, until it completes:
/// the next run reads it to repair the links of files an apply cut short had already moved.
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

    /// A table path as this move sees it: a per-shift file names the shift it goes into, or each
    /// shift.
    fn concrete(&self, path: &str) -> Vec<String> {
        let Some(rest) = nightshift_domain::layout::shift_tail(path) else {
            return vec![path.to_owned()];
        };
        if let Some(run) = &self.run {
            return vec![filled(path, run)];
        }
        if !self.several {
            return Vec::new();
        }
        shifts(self.site.state())
            .iter()
            .filter_map(|r| shift_dir(self.site.state(), r))
            .map(|d| format!("{d}/{rest}"))
            .collect()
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
            exists: &none,
            moves: carry,
            dir,
            olds: vec![String::new()],
            mode: Mode::Canon,
            textpaths: false,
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

    fn refusals(&self, out: &mut Vec<Record>) {
        if let Some(p) = self
            .concrete_rows("armed")
            .into_iter()
            .find(|p| self.abs(p).is_file())
        {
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
            _ => out.push(Record::Conflict(
                from.to_owned(),
                to.to_owned(),
                String::new(),
            )),
        }
    }

    /// Every file found at an earlier path of its key, bound for its current one.
    fn moves(&self, carry: &Moves, out: &mut Vec<Record>) -> Vec<(String, String)> {
        let mut moves: Vec<(String, String)> = Vec::new();
        for key in self.keys() {
            let Some(cur) = self.cur(&key) else { continue };
            if self.several && nightshift_domain::layout::is_per_shift(&cur) {
                if let Some(p) = self.leftover(&key, &cur) {
                    out.push(Record::Note(format!(
                        "{p} stays: runs/ holds several runs, so it has no single run to move into"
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
            if !entry(&self.abs(&p)) || self.claimed(&p, key) || carried_by(moves, &p, cur) {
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
            if self.claimed(&rel, key) || carried_by(moves, &rel, &to) {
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
            if rel == root {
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

    /// An `ignore` record when the state `.gitignore` does not yet leave out the run folder.
    fn ignore(&self, out: &mut Vec<Record>) {
        let (Some(f), Some(d)) = (self.cur("gitignore"), self.cur("runtime")) else {
            return;
        };
        let file = self.abs(&f);
        let line = format!("/{d}/");
        let written = out
            .iter()
            .any(|r| matches!(r, Record::Line(file_, _, new) if *file_ == f && *new == line));
        // Rules that keep everything private unless a line lets it in leave the folder out already.
        let all_private = fs::read_to_string(&file)
            .unwrap_or_default()
            .lines()
            .any(|l| l.trim_end_matches('\r') == "/*");
        if !written
            && !all_private
            && is_plain_file(&file)
            && !fs::read_to_string(&file)
                .unwrap_or_default()
                .lines()
                .any(|l| l == line)
        {
            out.push(Record::Ignore(f, line));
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
            if let Some(r) = part.strip_prefix("run ") {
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

/// The run a plan record's last `started` line names.
fn record_run(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let mut run = None;
    for line in text.lines() {
        if !line.starts_with("- started · ") {
            continue;
        }
        for part in line.split(" · ").skip(1) {
            if let Some(r) = part.strip_prefix("run ") {
                run = Some(r.trim_end_matches('\r').to_owned());
            }
        }
    }
    run.filter(|r| !r.is_empty())
}

/// Rewrite a JSON settings file with `edit` applied, sorted and indented.
fn edit_json(path: &Path, edit: &dyn Fn(&mut Value)) -> io::Result<()> {
    let mut doc: Value = serde_json::from_str(&fs::read_to_string(path)?)
        .map_err(|e| io::Error::other(format!("{} is not JSON: {e}", path.display())))?;
    edit(&mut doc);
    crate::write::replace(
        path,
        &format!("{}\n", nightshift_domain::json::pretty(&doc)),
    )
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
fn rules_value(site: &Site, block: &str, key: &str) -> Option<String> {
    let path = site.path("rules").filter(|p| is_plain_file(p))?;
    let doc: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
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

/// The plan for `site`'s workspace. `Err` carries the refusal when there is no usable state folder.
///
/// # Errors
/// No state folder, or one newer or malformed.
pub fn plan(site: &Site) -> Result<Vec<Record>, String> {
    let ws = site.workspace();
    match kind(ws) {
        StateKind::Absent => {
            return Err(format!(
                "no .nightshift/ at {} - run Setup first",
                ws.display()
            ));
        }
        k @ (StateKind::Future | StateKind::Malformed) => return Err(refuse_message(k)),
        _ => {}
    }
    let p = Plan::new(site);
    let version = p.version.clone();
    let mut out = vec![Record::State(version.clone())];
    p.refusals(&mut out);
    let carry = p.carry();
    let mut whole = p.layout4(&mut out);
    let placed = p.waiting_plans(&mut whole, &mut out);
    for dir in std::mem::take(&mut whole.emptied) {
        out.push(Record::Prune(dir));
    }
    let mut moves = whole.list;
    let first = out.len();
    let mut each = p.moves(&carry, &mut out);
    inner_first(&mut each, &mut out[first..]);
    moves.extend(each);
    if let Some(plugin) = crate::plugin::root() {
        p.catalogs(&plugin, &mut moves, &mut out);
    }
    p.plan_records(&composed(&moves), &placed, &mut out);
    let mut map = journal(site);
    map.extend(composed(&planned_moves(&out)));
    p.settings(&mut out);
    p.saved_settings(&map, &mut out);
    p.worker_records(&map, &mut out);
    p.links(&map, false, &mut out).map_err(|e| e.to_string())?;
    p.ignore_lines(&mut out);
    p.ignore(&mut out);
    p.schema(&mut out);
    p.unknowns(&mut out);
    if let Some(log) = p.cur("scheduled-log") {
        if moves.iter().any(|(_, to)| *to == log) {
            out.push(Record::Note("a schedule registered before this move writes its output to the log's earlier place; ns doctor names each one and what to write in it".into()));
        }
    }
    if p.cur("receipts-repo").is_some_and(|f| p.abs(&f).is_dir()) && !moves.is_empty() {
        out.push(Record::Note("the receipts repository shows each move once you commit; run/ is left out of it from now on".into()));
    }
    if kind(ws) == StateKind::Legacy {
        out.push(Record::Marker(version, LAYOUT_VERSION.to_string()));
    }
    Ok(out)
}

/// Perform a plan [`plan`] wrote and that holds no refusal or conflict.
///
/// # Errors
/// A move or write failed; whatever finished stands, and running it again completes it.
pub fn apply(site: &Site, plan: &[Record]) -> io::Result<()> {
    let ns = site.state().root().to_path_buf();
    let mut map = journal(site);
    map.extend(composed(&planned_moves(plan)));
    let journal_file = site
        .table()
        .path_at(LAYOUT_VERSION, JOURNAL_KEY)
        .map(|rel| ns.join(rel));
    if let Some(file) = journal_file.as_ref().filter(|_| !map.is_empty()) {
        let mut text = String::new();
        for (a, b) in &map {
            text.push_str(a);
            text.push('\t');
            text.push_str(b);
            text.push('\n');
        }
        crate::write::replace(file, &text)?;
    }
    apply_moves(&ns, plan)?;
    apply_writes(&ns, plan)?;
    apply_prunes(&ns, plan)?;
    apply_relinks(&ns, plan)?;
    apply_settings(&ns, plan)?;
    apply_lines(&ns, plan)?;
    if plan
        .iter()
        .any(|r| matches!(r, Record::Link(..) | Record::Path(..)))
    {
        let p = Plan::new(site);
        p.links(&map, true, &mut Vec::new())?;
    }
    apply_ignores(&ns, plan)?;
    apply_schemas(&ns, plan)?;
    if let Some(Record::Marker(_, to)) = plan.iter().find(|r| matches!(r, Record::Marker(..))) {
        let n: u32 = to
            .parse()
            .map_err(|_| io::Error::other(format!("{to} is not a version")))?;
        crate::setup::write_state_version(site, n)?;
    }
    if let Some(file) = journal_file.filter(|f| is_plain_file(f)) {
        fs::remove_file(file)?;
    }
    Ok(())
}

/// The moves an apply cut short had planned, `(where it was before the first move, where it
/// ends)`, from the journal it kept; none when no apply was cut short.
fn journal(site: &Site) -> Vec<(String, String)> {
    let Some(file) = site
        .table()
        .path_at(LAYOUT_VERSION, JOURNAL_KEY)
        .map(|rel| site.state().root().join(rel))
        .filter(|f| is_plain_file(f))
    else {
        return Vec::new();
    };
    fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .collect()
}

/// Every `move` and `sort` record, refusing to land on anything already there.
fn apply_moves(ns: &Path, plan: &[Record]) -> io::Result<()> {
    for r in plan {
        if let Record::Move(a, b) | Record::Sort(a, b) = r {
            let to = ns.join(b);
            if entry(&to) {
                return Err(io::Error::other(format!("{b} is already there")));
            }
            let failed = |e: io::Error| io::Error::new(e.kind(), format!("moving {a} to {b}: {e}"));
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(failed)?;
            }
            fs::rename(ns.join(a), &to).map_err(failed)?;
        }
    }
    Ok(())
}

/// Every `write` record: a new file, refused when anything is already at its path.
fn apply_writes(ns: &Path, plan: &[Record]) -> io::Result<()> {
    for r in plan {
        if let Record::Write(file, text) = r {
            let path = ns.join(file);
            if entry(&path) {
                return Err(io::Error::other(format!("{file} is already there")));
            }
            let failed = |e: io::Error| io::Error::new(e.kind(), format!("writing {file}: {e}"));
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(failed)?;
            }
            crate::write::replace(&path, text).map_err(failed)?;
        }
    }
    Ok(())
}

/// Every `prune` record: the folder removed when the moves left it empty, kept otherwise.
fn apply_prunes(ns: &Path, plan: &[Record]) -> io::Result<()> {
    for r in plan {
        if let Record::Prune(dir) = r {
            let path = ns.join(dir);
            if is_plain_folder(&path) && ls(&path).is_empty() {
                fs::remove_dir(&path).map_err(|e| {
                    io::Error::new(e.kind(), format!("removing the empty folder {dir}: {e}"))
                })?;
            }
        }
    }
    Ok(())
}

/// Every `line` record: the first line of the file that reads as the old one written as the new.
fn apply_lines(ns: &Path, plan: &[Record]) -> io::Result<()> {
    for r in plan {
        if let Record::Line(file, old, new) = r {
            let path = ns.join(file);
            let text = fs::read_to_string(&path)?;
            let mut done = false;
            let lines: Vec<&str> = text
                .split('\n')
                .map(|l| {
                    let bare = l.strip_suffix('\r').unwrap_or(l);
                    if !done && bare == old {
                        done = true;
                        new.as_str()
                    } else {
                        l
                    }
                })
                .collect();
            if done {
                crate::write::replace(&path, &lines.join("\n"))?;
            }
        }
    }
    Ok(())
}

/// Every `relink` record: each link to the old path in the file points at the new one.
fn apply_relinks(ns: &Path, plan: &[Record]) -> io::Result<()> {
    for r in plan {
        if let Record::Relink(file, old, new) = r {
            let path = ns.join(file);
            let text = fs::read_to_string(&path)?;
            let text: String = text
                .split('\n')
                .map(|l| l.replace(&format!("]({old})"), &format!("]({new})")))
                .collect::<Vec<_>>()
                .join("\n");
            crate::write::replace(&path, &text)?;
        }
    }
    Ok(())
}

/// Every `rename`, `drop` and `retire` record, each written to its settings file.
fn apply_settings(ns: &Path, plan: &[Record]) -> io::Result<()> {
    for r in plan {
        match r {
            Record::Rename(f, a, b) => edit_json(&ns.join(f), &|d| rename_key(d, a, b))?,
            Record::Drop(f, a, _) | Record::Retire(f, a) => {
                edit_json(&ns.join(f), &|d| drop_key(d, a))?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Every `ignore` record, its line appended to the file.
fn apply_ignores(ns: &Path, plan: &[Record]) -> io::Result<()> {
    for r in plan {
        if let Record::Ignore(file, line) = r {
            let path = ns.join(file);
            let mut text = fs::read_to_string(&path).unwrap_or_default();
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(line);
            text.push('\n');
            fs::write(&path, text)?;
        }
    }
    Ok(())
}

/// Every `schema` record, the rules file's `$schema` URL replaced where it is written.
fn apply_schemas(ns: &Path, plan: &[Record]) -> io::Result<()> {
    for r in plan {
        if let Record::Schema(file, old, new) = r {
            let path = ns.join(file);
            let text = fs::read_to_string(&path)?;
            crate::write::replace(&path, &replace_schema(&text, old, new))?;
        }
    }
    Ok(())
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
