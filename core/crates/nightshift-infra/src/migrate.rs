//! Moving a workspace's state into the current layout, on disk.
//!
//! The layout table is the whole plan: every file found at an earlier path of a key moves to that
//! key's current path, whichever layout the workspace started in, so a legacy workspace, a move cut
//! short and a folder tidied by hand are served alike, and a second run finds nothing to do.
//! [`plan`] changes nothing; [`apply`] performs a plan. Nothing is deleted or overwritten, and the
//! state-version marker is written last.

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
        Self {
            site,
            ns: site.state().root().to_path_buf(),
            rows,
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
        let mut out: Vec<String> = Vec::new();
        for r in &self.rows {
            if r.kind.resolves() && !out.contains(&r.key) {
                out.push(r.key.clone());
            }
        }
        out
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
    fn canon(&self, rel: &str, carry: &[(String, String)]) -> String {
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
    fn judge(&self, from: &str, to: &str, carry: &[(String, String)]) -> &'static str {
        let (src, dst) = (self.abs(from), self.abs(to));
        let mut parent = dst.parent();
        while let Some(p) = parent {
            if p == self.ns || p.as_os_str().is_empty() {
                break;
            }
            let link = fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
            if entry(p) && (!p.is_dir() || link) {
                return "conflict";
            }
            parent = p.parent();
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

    /// The first file at an earlier path of a per-run key, outside `runs/`.
    fn leftover(&self, key: &str, cur: &str) -> Option<String> {
        for p in self.paths(key) {
            if p.is_empty() || p == cur || p.starts_with("runs/") {
                continue;
            }
            if p.contains('*') {
                let (parent, pattern) =
                    p.rsplit_once('/').map_or(("", p.as_str()), |(d, f)| (d, f));
                for name in ls(&self.abs(parent)) {
                    if !glob_match(pattern, &name)
                        || (pattern.starts_with('*') && name.starts_with('.'))
                    {
                        continue;
                    }
                    let rel = if parent.is_empty() {
                        name
                    } else {
                        format!("{parent}/{name}")
                    };
                    if !self.claimed(&rel, key) {
                        return Some(rel);
                    }
                }
            } else if entry(&self.abs(&p)) && !self.claimed(&p, key) {
                return Some(p);
            }
        }
        None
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
        carry: &[(String, String)],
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
    fn moves(&self, carry: &[(String, String)], out: &mut Vec<Record>) -> Vec<(String, String)> {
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
            for p in self.paths(&key) {
                if p.is_empty() || p == cur {
                    continue;
                }
                if let Some((prefix, suffix)) = p.split_once('*') {
                    let (parent, lead) = prefix
                        .rsplit_once('/')
                        .map_or(("", prefix), |(d, l)| (d, l));
                    let dir = if parent.is_empty() {
                        self.ns.clone()
                    } else {
                        self.abs(parent)
                    };
                    for name in ls(&dir) {
                        if !(name.starts_with(lead)
                            && name.ends_with(suffix)
                            && name.len() >= lead.len() + suffix.len())
                        {
                            continue;
                        }
                        if lead.is_empty() && name.starts_with('.') {
                            continue;
                        }
                        let inst = &name[lead.len()..name.len() - suffix.len()];
                        if inst.is_empty() {
                            continue;
                        }
                        let rel = if parent.is_empty() {
                            name.clone()
                        } else {
                            format!("{parent}/{name}")
                        };
                        let (cpre, cpost) = cur.split_once('*').unwrap_or((cur.as_str(), ""));
                        let to = format!("{cpre}{inst}{cpost}");
                        if self.claimed(&rel, &key) || carried_by(&moves, &rel, &to) {
                            continue;
                        }
                        self.judged(&rel, &to, &mut moves, carry, out);
                    }
                    continue;
                }
                if !entry(&self.abs(&p)) || self.claimed(&p, &key) || carried_by(&moves, &p, &cur) {
                    continue;
                }
                self.judged(&p, &cur, &mut moves, carry, out);
            }
        }
        moves
    }

    /// Settings blocks under their current names, then settings no version reads.
    fn settings(&self, out: &mut Vec<Record>) {
        let mut docs: Vec<(String, Value)> = Vec::new();
        for fkey in self.kind_keys(RowKind::Field) {
            let paths = self.paths(&fkey);
            let Some((last, earlier)) = paths.split_last() else {
                continue;
            };
            let Some((file, newv)) = last.split_once('#') else {
                continue;
            };
            let Some(rel) = self.live_file(file) else {
                continue;
            };
            if !is_plain_file(&self.abs(&rel)) {
                continue;
            }
            let to = self.cur(file).unwrap_or_default();
            if !docs.iter().any(|(f, _)| f == file) {
                let Ok(text) = fs::read_to_string(self.abs(&rel)) else {
                    continue;
                };
                let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                    out.push(Record::Conflict(
                        rel,
                        to,
                        "is not readable JSON, so its settings cannot be checked".into(),
                    ));
                    continue;
                };
                docs.push((file.to_owned(), doc));
            }
            let doc = &mut docs
                .iter_mut()
                .find(|(f, _)| f == file)
                .expect("just added")
                .1;
            for old in earlier {
                let oldv = old.split_once('#').map_or(old.as_str(), |(_, v)| v);
                let Some(was) = at(doc, oldv).cloned() else {
                    continue;
                };
                match at(doc, newv).cloned() {
                    None => {
                        out.push(Record::Rename(to.clone(), oldv.to_owned(), newv.to_owned()));
                        rename_key(doc, oldv, newv);
                    }
                    Some(now)
                        if nightshift_domain::json::canonical(&now)
                            == nightshift_domain::json::canonical(&was) =>
                    {
                        out.push(Record::Drop(to.clone(), oldv.to_owned(), newv.to_owned()));
                        drop_key(doc, oldv);
                    }
                    Some(_) => out.push(Record::Conflict(
                        rel.clone(),
                        to.clone(),
                        format!("holds both {oldv} and {newv} with different values"),
                    )),
                }
            }
        }
        for key in self.kind_keys(RowKind::Retired) {
            for line in self.paths(&key) {
                let Some((file, p)) = line.split_once('#') else {
                    continue;
                };
                if !docs.iter().any(|(f, _)| f == file) {
                    let Some(rel) = self.live_file(file).filter(|r| is_plain_file(&self.abs(r)))
                    else {
                        continue;
                    };
                    let Ok(text) = fs::read_to_string(self.abs(&rel)) else {
                        continue;
                    };
                    let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                        continue;
                    };
                    docs.push((file.to_owned(), doc));
                }
                let doc = &docs.iter().find(|(f, _)| f == file).expect("just added").1;
                if at(doc, p).is_some() {
                    out.push(Record::Retire(
                        self.cur(file).unwrap_or_default(),
                        p.to_owned(),
                    ));
                }
            }
        }
    }

    /// The Markdown files with a link that would not resolve once the moves are made, and old
    /// paths written as plain text in the punch list, the parking lot and the snag log: `link`
    /// and `path` records, or with `rewrite` each file written again.
    fn links(
        &self,
        moves: &[(String, String)],
        rewrite: bool,
        out: &mut Vec<Record>,
    ) -> io::Result<()> {
        let behind = kind(self.site.workspace()) != StateKind::Current;
        let carry = self.carry();
        let mut after: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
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
            let path = self.abs(&rel);
            if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
                continue;
            }
            let now = if rewrite {
                rel.clone()
            } else {
                carried_first(moves, &rel)
            };
            let dir = now.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
            let mut olds = vec![dir.clone()];
            let own = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
            if own != dir {
                olds.push(own);
            }
            for key in self.keys() {
                let Some(cur) = self.cur(&key) else { continue };
                let inside = if now == cur {
                    String::new()
                } else if let Some(rest) = now.strip_prefix(&format!("{cur}/")) {
                    format!("/{rest}")
                } else {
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
            let textpaths = (behind || rel != now)
                && ["punch-list", "parking-lot", "snag-log"]
                    .iter()
                    .any(|k| self.cur(k).as_deref() == Some(now.as_str()));
            let text = fs::read_to_string(&path).unwrap_or_default();
            let links = Links {
                exists: &exists,
                moves: &carry,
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
                continue;
            }
            for c in changes {
                out.push(match c {
                    Change::Plain(a, b) => Record::Path(now.clone(), a, b),
                    Change::Link(a, b) => Record::Link(now.clone(), a, b),
                });
            }
        }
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
                match placement {
                    crate::catalog::Placement::Move { from, to, .. } => {
                        let ((a, a_inside), (b, b_inside)) =
                            (self.written(&from), self.written(&to));
                        if a_inside && carried_first(moves, &a) != a {
                            continue;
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
        let root = self.archive_root();
        let to_rest = to.strip_prefix("runs/*/").unwrap_or(to);
        let page_rest = page_rel.strip_prefix("runs/*/").unwrap_or(page_rel);
        for name in ls(&self.abs(dir))
            .into_iter()
            .filter(|n| !n.starts_with('.'))
        {
            let Some(key) = name.strip_suffix(".md") else {
                continue;
            };
            let file = self.abs(&format!("{dir}/{name}"));
            if !is_plain_file(&file) || entry(&self.abs(&format!("{plans}/{key}.md"))) {
                continue;
            }
            let Some(run) = record_run(&file) else {
                continue;
            };
            if !nightshift_domain::layout::run_name_ok(&run) {
                continue;
            }
            let (dest, page) = if let Some(rdir) =
                run_dir(self.site.state(), &run).filter(|d| self.abs(d).is_dir())
            {
                (format!("{rdir}/{to_rest}"), format!("{rdir}/{page_rest}"))
            } else {
                let outside = nightshift_domain::path_text::is_absolute(&root)
                    || root.starts_with("../")
                    || root.contains("/../")
                    || root == "..";
                let found: Vec<String> = if outside {
                    Vec::new()
                } else {
                    ls(&self.abs(&root))
                        .into_iter()
                        .filter(|f| !f.starts_with('.'))
                        .map(|f| format!("{root}/{f}/runs/{run}/{page_rest}"))
                        .filter(|c| is_plain_file(&self.abs(c)))
                        .collect()
                };
                let [one] = found.as_slice() else {
                    out.push(Record::Note(format!(
                        "{dir}/{key}.md stays: run {run} has no single live or filed folder to take it"
                    )));
                    continue;
                };
                let folder = one.rsplit_once('/').map_or("", |(d, _)| d);
                (format!("{folder}/{to_rest}"), one.clone())
            };
            let from = format!("{dir}/{key}.md");
            match self.judge(&from, &dest, &[]) {
                "move" => out.push(Record::Move(from.clone(), dest.clone())),
                "same" => {
                    out.push(Record::Leave(from, dest, "same".into()));
                    continue;
                }
                _ => {
                    out.push(Record::Conflict(from, dest, String::new()));
                    continue;
                }
            }
            let page_abs = self.abs(&page);
            if !is_plain_file(&page_abs) {
                continue;
            }
            let page_dir = page_abs.parent().unwrap_or(&self.ns).display().to_string();
            let old = crate::paths::relative(&page_dir, &file.display().to_string());
            if fs::read_to_string(&page_abs).is_ok_and(|t| t.contains(&format!("]({old})"))) {
                let new = crate::paths::relative(&page_dir, &self.abs(&dest).display().to_string());
                out.push(Record::Relink(page, old, new));
            }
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
        let named = |rel: &str, list: &[String]| {
            list.iter().any(|p| {
                if p.contains('*') {
                    glob_match(p, rel)
                } else {
                    p == rel
                }
            })
        };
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
                for f in ls(&self.abs(&rel)) {
                    let inner = format!("{rel}/{f}");
                    if !named(&inner, &known) {
                        out.push(Record::Unknown(inner));
                    }
                }
            }
        }
    }
}

/// Where `p` is once this run's moves are made.
fn carried_first(moves: &[(String, String)], p: &str) -> String {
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
fn carried_by(moves: &[(String, String)], from: &str, to: &str) -> bool {
    moves.iter().any(|(src, dst)| {
        from.strip_prefix(&format!("{src}/"))
            .is_some_and(|rest| to == format!("{dst}/{rest}"))
    })
}

/// The path whose planned move puts something at `to`.
fn landing(moves: &[(String, String)], to: &str) -> Option<String> {
    moves.iter().find_map(|(src, dst)| {
        if to == dst {
            return Some(src.clone());
        }
        to.strip_prefix(&format!("{dst}/"))
            .map(|rest| format!("{src}/{rest}"))
    })
}

/// Every path under `dir`, `.git` folders left out, as `(relative, is_file)`.
fn walk(root: &Path, dir: &Path, visit: &mut dyn FnMut(&str, bool)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.filter_map(Result::ok) {
        let path = e.path();
        if e.file_name() == ".git" {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        let Ok(t) = e.file_type() else { continue };
        visit(&rel, t.is_file());
        if t.is_dir() {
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
    if let (Some(f), Some(d)) = (p.cur("gitignore"), p.cur("run")) {
        let file = p.abs(&f);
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
    let fail = |what: String| io::Error::other(what);
    for r in plan {
        if let Record::Move(a, b) | Record::Sort(a, b) = r {
            let to = ns.join(b);
            if entry(&to) {
                return Err(fail(format!("{b} is already there")));
            }
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::rename(ns.join(a), &to)?;
        }
    }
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
    for r in plan {
        match r {
            Record::Rename(f, a, b) => edit_json(&ns.join(f), &|d| rename_key(d, a, b))?,
            Record::Drop(f, a, _) | Record::Retire(f, a) => {
                edit_json(&ns.join(f), &|d| drop_key(d, a))?;
            }
            _ => {}
        }
    }
    if plan
        .iter()
        .any(|r| matches!(r, Record::Link(..) | Record::Path(..)))
    {
        let p = Plan::new(site);
        p.links(&[], true, &mut Vec::new())?;
    }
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
    for r in plan {
        if let Record::Schema(file, old, new) = r {
            let path = ns.join(file);
            let text = fs::read_to_string(&path)?;
            let (o, n) = (format!("\"{old}\""), format!("\"{new}\""));
            let mut done = false;
            let lines: Vec<String> = text
                .split('\n')
                .map(|l| {
                    if !done && l.contains("\"$schema\"") {
                        if let Some(i) = l.find(&o) {
                            done = true;
                            return format!("{}{n}{}", &l[..i], &l[i + o.len()..]);
                        }
                    }
                    l.to_owned()
                })
                .collect();
            crate::write::replace(&path, &lines.join("\n"))?;
        }
    }
    if let Some(Record::Marker(_, to)) = plan.iter().find(|r| matches!(r, Record::Marker(..))) {
        let n: u32 = to
            .parse()
            .map_err(|_| fail(format!("{to} is not a version")))?;
        crate::setup::write_state_version(site, n)?;
    }
    Ok(())
}
