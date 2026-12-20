//! Migrating the catalogs and plan records: where each now belongs, and the links that follow it.

use nightshift_domain::migrate::carried;

use super::{carried_first, under, Moves, Path, Plan, Record};
use crate::older_records::{self, Older};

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
        for name in crate::catalog::names() {
            let placements =
                crate::catalog::placements("migrate-state", plugin, Some(self.site), &name);
            for placement in placements {
                self.placed(&name, placement, moves, out);
            }
        }
    }

    /// One catalog entry's placement as a `sort` record, or a note when it stays.
    pub(super) fn placed(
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
            match self.record_home(one) {
                Some((from, dest)) => match self.judge(&from, &dest, &[]) {
                    "move" => out.push(Record::Move(from, now(&dest))),
                    "same" => out.push(Record::Leave(from, now(&dest), "same".into())),
                    _ => out.push(Record::Note(one.said(&now))),
                },
                None => out.push(Record::Note(one.said(&now))),
            }
        }
    }

    /// Where the plan record `one` is and where its one shift keeps it, as the folders are now;
    /// `None` for a record of no one shift and for an entry of the notebook.
    fn record_home(&self, one: &Older) -> Option<(String, String)> {
        let dir = one.shift().filter(|_| one.is_record())?;
        let tail = crate::shift_folder::tail(self.site, "shift-plan-record")?;
        Some((one.name(), under(dir, tail)))
    }

    /// The archive folder the project's rules name, else the layout's.
    pub(super) fn archive_root(&self) -> String {
        self.rules_value("archive", "root")
            .map(|r| r.trim_end_matches('/').to_owned())
            .or_else(|| self.cur("archive"))
            .unwrap_or_default()
    }
}
