//! Migrating the catalogs and plan records: where each now belongs, and the links that follow it.

use std::path::Path;

use nightshift_domain::list_files::CONTRACT_FILE;
use nightshift_domain::migrate::{carried, Record};

use super::moves::{carried_first, Moves};
use super::{entry, Plan};
use crate::project::state_dir::is_plain_file;
use crate::record::older_records::{self, Older, Owner};
use nightshift_domain::path_text::under;

impl Plan<'_> {
    /// The owner's top-level catalog entries, in the project and in the user folder, bound for the
    /// folder each one's name or title matches, and a note for each that matches none. `plugin`
    /// holds the shipped catalogs whose folders they are matched against. An entry inside a folder
    /// this plan moves waits for the run after it.
    pub(super) fn catalogs(
        &self,
        plugin: &Path,
        moves: &mut Vec<(String, String)>,
        out: &mut Vec<Record>,
    ) {
        for name in crate::rules::catalog::names() {
            let placements =
                crate::rules::catalog::placements("migrate-state", plugin, Some(self.site), &name);
            for placement in placements {
                self.placed(&name, placement, moves, out);
            }
        }
    }

    /// One catalog entry's placement as a `sort` record, or a note when it stays.
    pub(super) fn placed(
        &self,
        name: &str,
        placement: crate::rules::catalog::Placement,
        moves: &mut Vec<(String, String)>,
        out: &mut Vec<Record>,
    ) {
        match placement {
            crate::rules::catalog::Placement::Move { from, to, .. } => {
                let ((a, a_inside), (b, b_inside)) = (self.written(&from), self.written(&to));
                if a_inside && carried_first(moves, &a) != a {
                    return;
                }
                if a_inside && b_inside {
                    moves.push((a.clone(), b.clone()));
                }
                out.push(Record::Sort(a, b));
            }
            crate::rules::catalog::Placement::Stays { file, why } => {
                out.push(Record::Note(format!(
                    "{} stays at the top of the {name} catalog: {why}",
                    self.written(&file).0
                )));
            }
        }
    }

    /// What an earlier layout left of the planning outside a plan's folder: the record of a started
    /// plan joins its shift, in the folder the moves of `map` give it, and everything else is said
    /// with what it belongs to. The records in `placed` already moved with their waiting plan.
    pub(super) fn plan_records(&self, map: &Moves, placed: &[String], out: &mut Vec<Record>) {
        let older = match older_records::read(self.site) {
            Ok(older) => older,
            Err(why) => {
                out.push(Record::Note(format!("older planning records: {why}")));
                return;
            }
        };
        let now = |dir: &str| carried(map, dir);
        for one in older.iter().filter(|o| !placed.contains(&o.name())) {
            let key = one.name();
            let key = key.rsplit('/').next().and_then(|n| n.strip_suffix(".md"));
            if let (Owner::Plan(_), true, Some(key)) = (&one.owner, one.is_record(), key) {
                if self.pulled_plan_record(&one.name(), key, out) {
                    continue;
                }
            }
            let Some((from, dest)) = self.record_home(one) else {
                out.push(Record::Note(one.said(&now)));
                continue;
            };
            let to = now(&dest);
            // Another record may hold the place already where the shift's two halves meet.
            let held = if entry(&self.abs(&to)) { &to } else { &dest };
            match self.judge(&from, held, &[]) {
                "move" => out.push(Record::Move(from, to)),
                "same" => out.push(Record::Leave(from, to, "same".into())),
                _ => out.push(Record::Note(one.said(&now))),
            }
        }
    }

    /// The private record `from` of the waiting plan `key`, in a clone that pulled the plan in its
    /// own folder, joins it there. False when the plan has no folder of its own here.
    fn pulled_plan_record(&self, from: &str, key: &str, out: &mut Vec<Record>) -> bool {
        let (Some(list), Some(to)) = (
            self.plan_path("plan-list", key),
            self.plan_path("plan-history", key),
        ) else {
            return false;
        };
        // A teammate's clone may have brought the plan on this layout or on the one before.
        let brought = |rel: &str| is_plain_file(&self.abs(rel));
        let first = under(list.rsplit_once('/').map_or("", |(d, _)| d), CONTRACT_FILE);
        if !brought(&list) && !brought(&first) {
            return false;
        }
        match self.judge(from, &to, &[]) {
            "move" => out.push(Record::Move(from.to_owned(), to)),
            "same" => out.push(Record::Leave(from.to_owned(), to, "same".into())),
            _ => out.push(self.clash(from, &to)),
        }
        true
    }

    /// Where the plan record `one` is and where its one shift keeps it, as the folders are now;
    /// `None` for a record of no one shift and for an entry of the notebook.
    fn record_home(&self, one: &Older) -> Option<(String, String)> {
        let dir = one.shift().filter(|_| one.is_record())?;
        let tail = crate::filing::shift_folder::tail(self.site, "shift-plan-record")?;
        Some((one.name(), under(dir, tail)))
    }

    /// The archive folder the project's rules name, else the layout's.
    pub(super) fn archive_root(&self) -> String {
        let named = || {
            self.rules_value("archive", "root")
                .map(|r| r.trim_end_matches('/').to_owned())
                .or_else(|| self.cur("archive"))
                .unwrap_or_default()
        };
        self.archive.get_or_init(named).clone()
    }
}
