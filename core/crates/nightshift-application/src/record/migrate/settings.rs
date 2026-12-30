//! Migrating settings: fields renamed or retired in the rules and the shift policies.

use crate::system::fs;
use std::path::Path;

use nightshift_domain::layout::{Row, RowKind};
use nightshift_domain::migrate::{carried, Record};
use serde_json::Value;

use super::documents::{at, cached_doc, drop_key, renamed_setting};
use super::moves::{inside_of, Moves};
use super::place::{is_shift_record, samples};
use super::{walk, Plan};
use crate::project::state_dir::is_plain_file;

/// The file names of the copies of the rules a shift keeps: its own rules, and the last copy the
/// rules reader kept of each layer.
const RULES_COPIES: [&str; 5] = [
    "rules.json",
    "last-rules.json",
    "last-rules-member.json",
    super::layout4::OLD_SHIFT_RULES,
    crate::rules::rules_loader::LAST_SHIFT,
];
/// The folder of the settings a shift can be started with, one file each.
const MEMBERS: &str = "settings";
/// The file name of a shift's saved policy.
const POLICY_COPY: &str = "shift-policy.json";
/// Why a settings file's names cannot be brought up to date.
const UNREADABLE: &str = "is not readable JSON, so its settings cannot be checked";

/// The `output=` line for the log `log` in its new place, when the moves of `map` carry it.
fn moved_log(map: &Moves, root: &str, log: &str) -> Option<String> {
    let (inside, absolute) = match log.strip_prefix(&format!("{root}/")) {
        Some(r) => (r.to_owned(), true),
        None if !nightshift_domain::path_text::is_absolute(log) => (log.to_owned(), false),
        None => return None,
    };
    let moved = carried(map, &inside);
    if moved == inside {
        return None;
    }
    Some(if absolute {
        format!("output={root}/{moved}")
    } else {
        format!("output={moved}")
    })
}

impl Plan<'_> {
    /// Settings blocks under their current names, then settings no version reads.
    pub(super) fn settings(&self, out: &mut Vec<Record>) {
        let mut docs: Vec<(String, Value)> = Vec::new();
        self.renamed_settings(&mut docs, out);
        self.retired_settings(&mut docs, out);
    }

    /// Each field key's earlier names: renamed, dropped as a duplicate, or a conflict.
    pub(super) fn renamed_settings(&self, docs: &mut Vec<(String, Value)>, out: &mut Vec<Record>) {
        for fkey in self.kind_keys(RowKind::Field) {
            self.renamed_field(&fkey, docs, out);
        }
    }

    /// One field key's earlier names in the settings file it lives in. A file every shift keeps
    /// its own copy of is left to [`Plan::saved_settings`].
    pub(super) fn renamed_field(
        &self,
        fkey: &str,
        docs: &mut Vec<(String, Value)>,
        out: &mut Vec<Record>,
    ) {
        let paths = self.paths(fkey);
        let Some((last, earlier)) = paths.split_last() else {
            return;
        };
        let Some((file, newv)) = last.split_once('#') else {
            return;
        };
        if self.per_shift_file(file) {
            return;
        }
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
    pub(super) fn field_doc(&self, rel: &str, to: &str, out: &mut Vec<Record>) -> Option<Value> {
        let text = fs::read_to_string(self.abs(rel)).ok()?;
        let doc = serde_json::from_str::<Value>(&text).ok();
        // Said once, however many of its settings have a new name.
        let is_said = out
            .iter()
            .any(|said| matches!(said, Record::Conflict(from, _, why) if from == rel && why == UNREADABLE));
        if doc.is_none() && !is_said {
            out.push(Record::Conflict(
                rel.to_owned(),
                to.to_owned(),
                UNREADABLE.to_owned(),
            ));
        }
        doc
    }

    /// The settings file at `rel`, when it is readable JSON.
    pub(super) fn json_doc(&self, rel: &str) -> Option<Value> {
        let text = fs::read_to_string(self.abs(rel)).ok()?;
        serde_json::from_str::<Value>(&text).ok()
    }

    /// Each retired setting still present in its file.
    pub(super) fn retired_settings(&self, docs: &mut Vec<(String, Value)>, out: &mut Vec<Record>) {
        for key in self.kind_keys(RowKind::Retired) {
            for line in self.paths(&key) {
                let Some((file, p)) = line.split_once('#') else {
                    continue;
                };
                if self.per_shift_file(file) {
                    continue;
                }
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
}

impl Plan<'_> {
    /// Whether the settings file key `file` names a file each shift keeps a copy of.
    fn per_shift_file(&self, file: &str) -> bool {
        self.site
            .table()
            .path_at(nightshift_domain::layout::LAYOUT_VERSION, file)
            .is_some_and(nightshift_domain::layout::is_per_shift)
    }

    /// The settings a shift can be started with, and every copy of the settings one keeps, live or
    /// filed, in the folder the moves of `map` give it: its own rules and the last copies the rules reader kept, and its saved policy,
    /// each with the earlier names of its settings renamed and the retired ones removed as the
    /// project's own files are. A group in `kept` stays as filed, its settings included, and a
    /// file of one of these names anywhere else is no shift's settings.
    pub(super) fn saved_settings(&self, map: &Moves, kept: &[String], out: &mut Vec<Record>) {
        let project = self.cur("rules").unwrap_or_default();
        let archive = self.archive_root();
        let mut still = samples(&self.ns);
        still.extend(kept.iter().cloned());
        let mut copies: Vec<(String, String, &str)> = Vec::new();
        walk(&self.ns, &self.ns, &mut |rel, is_file| {
            if !is_file || still.iter().any(|s| inside_of(rel, s).is_some()) {
                return;
            }
            let now = carried(map, rel);
            let is = |name: &str| is_shift_record(rel, &archive, name);
            let member = rel.rsplit_once('/').is_some_and(|(dir, name)| {
                dir == MEMBERS && Path::new(name).extension().is_some_and(|x| x == "json")
            });
            if member || RULES_COPIES.iter().any(|name| is(name)) && now != project {
                copies.push((rel.to_owned(), now, "rules"));
            } else if is(POLICY_COPY) {
                copies.push((rel.to_owned(), now, "shift-policy"));
            }
        });
        copies.sort();
        for (rel, now, file) in copies {
            self.saved_copy((&rel, &now), file, out);
        }
    }

    /// One copy of the settings file `file`, at `rel` and moved to `now`: its settings under their
    /// current names, and the retired ones named.
    fn saved_copy(&self, (rel, now): (&str, &str), file: &str, out: &mut Vec<Record>) {
        let Some(mut doc) = self.json_doc(rel) else {
            return;
        };
        current_names(&self.rows, file, &mut doc, (rel, now), out);
    }
}

/// The settings of `doc`, a copy of the settings file `file` found at `rel` and moved to `now`, under
/// their current names, and the retired ones it still holds named in `out`.
fn current_names(
    rows: &[Row],
    file: &str,
    doc: &mut Value,
    (rel, now): (&str, &str),
    out: &mut Vec<Record>,
) {
    let inside = |row: &Row| {
        row.path
            .strip_prefix(file)
            .and_then(|rest| rest.strip_prefix('#'))
            .map(str::to_owned)
    };
    let fields: Vec<&Row> = rows.iter().filter(|r| r.kind == RowKind::Field).collect();
    for group in fields.chunk_by(|a, b| a.key == b.key) {
        let names: Vec<String> = group.iter().filter_map(|r| inside(r)).collect();
        let Some((newv, earlier)) = names.split_last() else {
            continue;
        };
        for oldv in earlier {
            renamed_setting(doc, (rel, now), oldv, newv, out);
        }
    }
    for row in rows.iter().filter(|r| r.kind == RowKind::Retired) {
        if let Some(p) = inside(row).filter(|p| at(doc, p).is_some()) {
            out.push(Record::Retire(now.to_owned(), p));
        }
    }
}

/// The rules in `text`, written by an earlier version, as the migration would leave them; `None`
/// when they are not JSON. Nothing is written: a shift under way when Nightshift was updated goes on
/// by its own rules, since its project moves only once it has ended.
pub(crate) fn current_rules(rows: &[Row], text: &str) -> Option<String> {
    let mut doc = serde_json::from_str::<Value>(text).ok()?;
    let mut changes = Vec::new();
    current_names(rows, "rules", &mut doc, ("", ""), &mut changes);
    for change in changes {
        if let Record::Retire(_, key) = change {
            drop_key(&mut doc, &key);
        }
    }
    Some(nightshift_domain::json::pretty(&doc))
}

impl Plan<'_> {
    /// The `output=` line of every agent's and shift's worker record that names a log the moves of
    /// `map` carry, written for the log's new place: as an absolute path when it was one, else
    /// relative to the state folder.
    pub(super) fn worker_records(&self, map: &Moves, out: &mut Vec<Record>) {
        let Some(name) = self
            .site
            .table()
            .path_at(nightshift_domain::layout::LAYOUT_VERSION, "worker-result")
            .and_then(|p| p.rsplit('/').next())
            .map(str::to_owned)
        else {
            return;
        };
        let root = crate::project::paths::shown(&self.ns);
        let archive = self.archive_root();
        let still = samples(&self.ns);
        let mut found: Vec<(String, String)> = Vec::new();
        walk(&self.ns, &self.ns, &mut |rel, is_file| {
            if is_file
                && is_shift_record(rel, &archive, &name)
                && !still.iter().any(|s| inside_of(rel, s).is_some())
            {
                found.push((rel.to_owned(), carried(map, rel)));
            }
        });
        found.sort();
        for (rel, now) in found {
            let text = fs::read_to_string(self.abs(&rel)).unwrap_or_default();
            for line in text.lines() {
                let Some(log) = line.strip_prefix("output=") else {
                    continue;
                };
                let Some(new) = moved_log(map, &root, log) else {
                    continue;
                };
                out.push(Record::Line(now.clone(), line.to_owned(), new));
            }
        }
    }
}
