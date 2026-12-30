//! What becomes of each file at an earlier path: moved, joined, left alone or refused.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::layout::{RowKind, WORKTREES_FOLDER};
use nightshift_domain::migrate::{Links, Record, Whole};
use serde_json::Value;

use super::documents::is_md;
use super::layout4::{self, Place};
use super::moves::{carried_by, inside_of, instance, landing, named, Moves};
use super::{entry, glob_match, ls, Plan, RULES_TEMPLATE, SCHEMA_PREVIOUS, WHOLE_FOLDER_KEYS};
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::system::process::{recorded, Alive};
use nightshift_domain::path_text::under;

impl Plan<'_> {
    /// `old -> new` for every earlier path of every key.
    pub(super) fn carry(&self) -> Vec<(String, String)> {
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
    pub(super) fn judge(&self, from: &str, to: &str, carry: &Moves) -> &'static str {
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
    pub(super) fn parent_blocked(&self, dst: &Path) -> bool {
        dst.ancestors()
            .skip(1)
            .take_while(|p| *p != self.ns && !p.as_os_str().is_empty())
            .any(|p| {
                let link = p.is_link();
                entry(p) && (!p.holds_folder() || link)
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
    pub(super) fn live_file(&self, key: &str) -> Option<String> {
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
            marker.holds_file() && !read.contains(&marker)
        })
    }

    pub(super) fn refusals(&self, out: &mut Vec<Record>) {
        // A paused shift goes on from its new place.
        if let Some((shift, who)) = crate::record::records_move::shifts_at_work(self.site).first() {
            out.push(Record::Refuse(crate::record::records_move::stop_first(
                shift, who,
            )));
        } else if let Some(p) = self.armed_elsewhere() {
            out.push(Record::Refuse(format!(
                "the shift is armed ({p}) - clock out, or run Reset, first"
            )));
        }
        for p in self.concrete_rows("watchman") {
            let Some([pid, start, ..]) = crate::shift::control::pidfile(&self.abs(&p)) else {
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
    pub(super) fn clash(&self, from: &str, to: &str) -> Record {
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
    pub(super) fn moves(&self, carry: &Moves, out: &mut Vec<Record>) -> Vec<(String, String)> {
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
    pub(super) fn schema(&self, out: &mut Vec<Record>) {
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
    pub(super) fn unknowns(&self, out: &mut Vec<Record>) {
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
