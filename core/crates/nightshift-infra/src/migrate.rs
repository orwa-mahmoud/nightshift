//! Moving a workspace's state into the current layout, on disk.
//!
//! The layout table is the whole plan: every file found at an earlier path of a key moves to that
//! key's current path, whichever layout the workspace started in, so a legacy workspace, a move cut
//! short and a folder tidied by hand are served alike, and a second run finds nothing to do.
//! [`plan`] changes nothing; [`apply`] performs a plan. Nothing is deleted or overwritten, and the
//! state-version marker is written last.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{run_dir, runs, Row, RowKind, LAYOUT_VERSION};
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
            .is_some_and(|p| p.starts_with("runs/*/"));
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

    /// `key`'s current path, the run this move fills written for `runs/*/`.
    fn cur(&self, key: &str) -> Option<String> {
        let rel = self.site.table().path_at(LAYOUT_VERSION, key)?;
        Some(match rel.strip_prefix("runs/*/") {
            Some(rest) => format!("runs/{}/{rest}", self.run.as_deref().unwrap_or("*")),
            None => rel.to_owned(),
        })
    }

    /// A table path as this move sees it: a per-run file names the run it goes into, or each run.
    fn concrete(&self, path: &str) -> Vec<String> {
        let Some(rest) = path.strip_prefix("runs/*/") else {
            return vec![path.to_owned()];
        };
        if let Some(run) = &self.run {
            return vec![format!("runs/{run}/{rest}")];
        }
        if !self.several {
            return Vec::new();
        }
        runs(self.site.state())
            .iter()
            .filter_map(|r| run_dir(self.site.state(), r))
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
                if !p.is_empty() && p != cur {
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
            if p.is_empty() || p == cur || p.starts_with("runs/") {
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
            if self.several && cur.starts_with("runs/*/") {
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
        for p in self.paths(key) {
            if p.is_empty() || p == cur {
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

    /// Settings blocks under their current names, then settings no version reads.
    fn settings(&self, out: &mut Vec<Record>) {
        let mut docs: Vec<(String, Value)> = Vec::new();
        self.renamed_settings(&mut docs, out);
        self.retired_settings(&mut docs, out);
    }

    /// Each field key's earlier names: renamed, dropped as a duplicate, or a conflict.
    fn renamed_settings(&self, docs: &mut Vec<(String, Value)>, out: &mut Vec<Record>) {
        for fkey in self.kind_keys(RowKind::Field) {
            self.renamed_field(&fkey, docs, out);
        }
    }

    /// One field key's earlier names in the settings file it lives in.
    fn renamed_field(&self, fkey: &str, docs: &mut Vec<(String, Value)>, out: &mut Vec<Record>) {
        let paths = self.paths(fkey);
        let Some((last, earlier)) = paths.split_last() else {
            return;
        };
        let Some((file, newv)) = last.split_once('#') else {
            return;
        };
        let Some(rel) = self.live_file(file).filter(|r| is_plain_file(&self.abs(r))) else {
            return;
        };
        let to = self.cur(file).unwrap_or_default();
        let Some(doc) = cached_doc(docs, file, || self.field_doc(&rel, &to, out)) else {
            return;
        };
        for old in earlier {
            let oldv = old.split_once('#').map_or(old.as_str(), |(_, v)| v);
            renamed_setting(doc, (&rel, &to), oldv, newv, out);
        }
    }

    /// The settings file at `rel`, or a conflict for `to` when it is not readable JSON.
    fn field_doc(&self, rel: &str, to: &str, out: &mut Vec<Record>) -> Option<Value> {
        let text = fs::read_to_string(self.abs(rel)).ok()?;
        let doc = serde_json::from_str::<Value>(&text).ok();
        if doc.is_none() {
            out.push(Record::Conflict(
                rel.to_owned(),
                to.to_owned(),
                "is not readable JSON, so its settings cannot be checked".into(),
            ));
        }
        doc
    }

    /// The settings file at `rel`, when it is readable JSON.
    fn json_doc(&self, rel: &str) -> Option<Value> {
        let text = fs::read_to_string(self.abs(rel)).ok()?;
        serde_json::from_str::<Value>(&text).ok()
    }

    /// Each retired setting still present in its file.
    fn retired_settings(&self, docs: &mut Vec<(String, Value)>, out: &mut Vec<Record>) {
        for key in self.kind_keys(RowKind::Retired) {
            for line in self.paths(&key) {
                let Some((file, p)) = line.split_once('#') else {
                    continue;
                };
                let load = || {
                    self.live_file(file)
                        .filter(|r| is_plain_file(&self.abs(r)))
                        .and_then(|rel| self.json_doc(&rel))
                };
                if cached_doc(docs, file, load).is_some_and(|doc| at(doc, p).is_some()) {
                    out.push(Record::Retire(
                        self.cur(file).unwrap_or_default(),
                        p.to_owned(),
                    ));
                }
            }
        }
    }

    /// Every path in the state directory once `moves` are made, folders above each one included,
    /// and the Markdown files whose links are checked.
    fn landed(&self, moves: &Moves) -> (BTreeSet<String>, Vec<String>) {
        let mut after: BTreeSet<String> = BTreeSet::new();
        let mut files: Vec<String> = Vec::new();
        walk(&self.ns, &self.ns, &mut |rel, is_file| {
            let now = carried_first(moves, rel);
            let mut p = now.as_str();
            after.insert(p.to_owned());
            while let Some(cut) = p.rfind('/') {
                p = &p[..cut];
                after.insert(p.to_owned());
            }
            if is_file && is_md(rel) && !nightshift_domain::naming::is_kept_original(rel) {
                files.push(rel.to_owned());
            }
        });
        files.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        (after, files)
    }

    /// The folders a Markdown file now at `now`, found at `rel`, was ever read from: `dir` first,
    /// then its own folder, then the folder of each earlier path of the key it lies in.
    fn old_dirs(&self, rel: &str, now: &str, dir: &str) -> Vec<String> {
        let mut olds = vec![dir.to_owned()];
        let own = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        if own != dir {
            olds.push(own);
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

    /// The Markdown files with a link that would not resolve once the moves are made, and old
    /// paths written as plain text in the punch list, the parking lot and the snag log: `link`
    /// and `path` records, or with `rewrite` each file written again.
    fn links(&self, moves: &Moves, rewrite: bool, out: &mut Vec<Record>) -> io::Result<()> {
        let behind = kind(self.site.workspace()) != StateKind::Current;
        let carry = self.carry();
        let (after, files) = self.landed(moves);
        let root = self.ns.clone();
        let exists = |p: &str| {
            if p.is_empty() {
                return true;
            }
            if p == ".." || p.starts_with("../") {
                return root.join(p).exists();
            }
            after.contains(p)
        };
        for rel in files {
            self.file_links(&rel, (moves, &carry), (rewrite, behind), &exists, out)?;
        }
        Ok(())
    }

    /// The links of one Markdown file at `rel`, checked as [`Plan::links`] says: its records
    /// added to `out`, or with `rewrite` the file written again. `behind` says the workspace is
    /// not yet in the current layout.
    fn file_links(
        &self,
        rel: &str,
        (moves, carry): (&Moves, &Moves),
        (rewrite, behind): (bool, bool),
        exists: &dyn Fn(&str) -> bool,
        out: &mut Vec<Record>,
    ) -> io::Result<()> {
        let path = self.abs(rel);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Ok(());
        }
        let now = if rewrite {
            rel.to_owned()
        } else {
            carried_first(moves, rel)
        };
        let dir = now.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        let olds = self.old_dirs(rel, &now, &dir);
        let textpaths = (behind || rel != now)
            && ["punch-list", "parking-lot", "snag-log"]
                .iter()
                .any(|k| self.cur(k).as_deref() == Some(now.as_str()));
        let text = fs::read_to_string(&path).unwrap_or_default();
        let links = Links {
            exists,
            moves: carry,
            dir,
            olds,
            mode: if rewrite { Mode::Apply } else { Mode::Plan },
            textpaths,
        };
        let (written, changes) = links.run(&text);
        if rewrite {
            if written != text {
                crate::write::replace(&path, &written)?;
            }
            return Ok(());
        }
        out.extend(changes.into_iter().map(|c| match c {
            Change::Plain(a, b) => Record::Path(now.clone(), a, b),
            Change::Link(a, b) => Record::Link(now.clone(), a, b),
        }));
        Ok(())
    }

    /// A path as the plan writes it: relative to the state directory with `/` between its parts
    /// when it lies inside, else whole.
    fn written(&self, path: &Path) -> (String, bool) {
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

    /// The owner's top-level catalog entries, in the project and in the user folder, bound for the
    /// folder each one's name or title matches, and a note for each that matches none. `plugin`
    /// holds the shipped catalogs whose folders they are matched against. An entry inside a folder
    /// this plan moves waits for the run after it.
    fn catalogs(&self, plugin: &Path, moves: &mut Vec<(String, String)>, out: &mut Vec<Record>) {
        for name in crate::catalog::names() {
            let placements =
                crate::catalog::placements("migrate-state", plugin, Some(self.site), &name);
            for placement in placements {
                self.placed(&name, placement, moves, out);
            }
        }
    }

    /// One catalog entry's placement as a `sort` record, or a note when it stays.
    fn placed(
        &self,
        name: &str,
        placement: crate::catalog::Placement,
        moves: &mut Vec<(String, String)>,
        out: &mut Vec<Record>,
    ) {
        match placement {
            crate::catalog::Placement::Move { from, to, .. } => {
                let ((a, a_inside), (b, b_inside)) = (self.written(&from), self.written(&to));
                if a_inside && carried_first(moves, &a) != a {
                    return;
                }
                if a_inside && b_inside {
                    moves.push((a.clone(), b.clone()));
                }
                out.push(Record::Sort(a, b));
            }
            crate::catalog::Placement::Stays { file, why } => {
                out.push(Record::Note(format!(
                    "{} stays at the top of the {name} catalog: {why}",
                    self.written(&file).0
                )));
            }
        }
    }

    /// A plan record left in staging by a run that took its plan with it joins that run.
    fn plan_records(&self, out: &mut Vec<Record>) {
        let table = self.site.table();
        let (Some(dir), Some(to), Some(plans), Some(page_rel)) = (
            table.path_at(LAYOUT_VERSION, "plan-records"),
            table.path_at(LAYOUT_VERSION, "run-plan-record"),
            table.path_at(LAYOUT_VERSION, "plans"),
            table.path_at(LAYOUT_VERSION, "run-page"),
        ) else {
            return;
        };
        if !is_plain_folder(&self.abs(dir)) {
            return;
        }
        let rests = (
            to.strip_prefix("runs/*/").unwrap_or(to),
            page_rel.strip_prefix("runs/*/").unwrap_or(page_rel),
        );
        for name in ls(&self.abs(dir))
            .into_iter()
            .filter(|n| !n.starts_with('.'))
        {
            self.plan_record(&name, (dir, plans), rests, out);
        }
    }

    /// The record for one file `name` in the staging folder `dir`, whose plan is not in `plans`.
    fn plan_record(
        &self,
        name: &str,
        (dir, plans): (&str, &str),
        rests: (&str, &str),
        out: &mut Vec<Record>,
    ) {
        let Some(key) = name.strip_suffix(".md") else {
            return;
        };
        let file = self.abs(&format!("{dir}/{name}"));
        if !is_plain_file(&file) || entry(&self.abs(&format!("{plans}/{key}.md"))) {
            return;
        }
        let Some(run) = record_run(&file).filter(|r| nightshift_domain::layout::run_name_ok(r))
        else {
            return;
        };
        let from = format!("{dir}/{key}.md");
        let Some((dest, page)) = self.record_home(&run, rests) else {
            out.push(Record::Note(format!(
                "{from} stays: run {run} has no single live or filed folder to take it"
            )));
            return;
        };
        match self.judge(&from, &dest, &[]) {
            "move" => {
                out.push(Record::Move(from, dest.clone()));
                self.relink_record(&file, &dest, page, out);
            }
            "same" => out.push(Record::Leave(from, dest, "same".into())),
            _ => out.push(Record::Conflict(from, dest, String::new())),
        }
    }

    /// Where a plan record of `run` goes and the run page that links to it, `rests` being both
    /// paths inside a run folder: the live run folder, else the one filed folder that holds the
    /// run.
    fn record_home(
        &self,
        run: &str,
        (to_rest, page_rest): (&str, &str),
    ) -> Option<(String, String)> {
        if let Some(rdir) = run_dir(self.site.state(), run).filter(|d| self.abs(d).is_dir()) {
            return Some((format!("{rdir}/{to_rest}"), format!("{rdir}/{page_rest}")));
        }
        let root = self.archive_root();
        let outside = nightshift_domain::path_text::is_absolute(&root)
            || root.starts_with("../")
            || root.contains("/../")
            || root == "..";
        if outside {
            return None;
        }
        let found: Vec<String> = ls(&self.abs(&root))
            .into_iter()
            .filter(|f| !f.starts_with('.'))
            .map(|f| format!("{root}/{f}/runs/{run}/{page_rest}"))
            .filter(|c| is_plain_file(&self.abs(c)))
            .collect();
        let [one] = found.as_slice() else {
            return None;
        };
        let folder = one.rsplit_once('/').map_or("", |(d, _)| d);
        Some((format!("{folder}/{to_rest}"), one.clone()))
    }

    /// A `relink` record when the run page `page` links to the plan record at `file`, bound for
    /// `dest`.
    fn relink_record(&self, file: &Path, dest: &str, page: String, out: &mut Vec<Record>) {
        let page_abs = self.abs(&page);
        if !is_plain_file(&page_abs) {
            return;
        }
        let page_dir = page_abs.parent().unwrap_or(&self.ns).display().to_string();
        let old = crate::paths::relative(&page_dir, &file.display().to_string());
        if fs::read_to_string(&page_abs).is_ok_and(|t| t.contains(&format!("]({old})"))) {
            let new = crate::paths::relative(&page_dir, &self.abs(dest).display().to_string());
            out.push(Record::Relink(page, old, new));
        }
    }

    fn archive_root(&self) -> String {
        let root = crate::prefs::pref_read_only(self.site, "archive", "root");
        if root.is_empty() {
            self.cur("archive").unwrap_or_default()
        } else {
            root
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
        let (Some(f), Some(d)) = (self.cur("gitignore"), self.cur("run")) else {
            return;
        };
        let file = self.abs(&f);
        let line = format!("/{d}/");
        if is_plain_file(&file)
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
            .into_owned();
        let Ok(t) = e.file_type() else { continue };
        visit(&rel, t.is_file());
        // A repository of its own, such as a run's worktree, holds that repository's files.
        if t.is_dir() && !crate::git::holds_repository(&path) {
            walk(root, &path, visit);
        }
    }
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

fn rename_key(doc: &mut Value, from: &str, to: &str) {
    if let Value::Object(map) = doc {
        if let Some(v) = map.remove(from) {
            map.insert(to.to_owned(), v);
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
/// `None` when `runs/` already holds several runs.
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

fn run_name(site: &Site, rows: &[Row]) -> Option<String> {
    let all = runs(site.state());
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
    let layout = site
        .path("rules")
        .filter(|p| p.is_file())
        .and_then(|p| crate::rules_loader::ingest(&p).ok())
        .and_then(|rows| crate::rules_loader::Rules { rows }.get_in("runs", "layout"))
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
    let mut moves = p.moves(&carry, &mut out);
    if let Some(plugin) = crate::plugin::root() {
        p.catalogs(&plugin, &mut moves, &mut out);
    }
    p.settings(&mut out);
    p.links(&moves, false, &mut out)
        .map_err(|e| e.to_string())?;
    p.plan_records(&mut out);
    p.ignore(&mut out);
    p.schema(&mut out);
    p.unknowns(&mut out);
    if let Some(log) = p.cur("scheduled-log") {
        if moves.iter().any(|(_, to)| *to == log) {
            out.push(Record::Note("a schedule registered before this move still appends to scheduled.log; print it again with Schedule".into()));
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
    apply_moves(&ns, plan)?;
    apply_relinks(&ns, plan)?;
    apply_settings(&ns, plan)?;
    if plan
        .iter()
        .any(|r| matches!(r, Record::Link(..) | Record::Path(..)))
    {
        let p = Plan::new(site);
        p.links(&[], true, &mut Vec::new())?;
    }
    apply_ignores(&ns, plan)?;
    apply_schemas(&ns, plan)?;
    if let Some(Record::Marker(_, to)) = plan.iter().find(|r| matches!(r, Record::Marker(..))) {
        let n: u32 = to
            .parse()
            .map_err(|_| io::Error::other(format!("{to} is not a version")))?;
        crate::setup::write_state_version(site, n)?;
    }
    Ok(())
}

/// Every `move` and `sort` record, refusing to land on anything already there.
fn apply_moves(ns: &Path, plan: &[Record]) -> io::Result<()> {
    for r in plan {
        if let Record::Move(a, b) | Record::Sort(a, b) = r {
            let to = ns.join(b);
            if entry(&to) {
                return Err(io::Error::other(format!("{b} is already there")));
            }
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::rename(ns.join(a), &to)?;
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
