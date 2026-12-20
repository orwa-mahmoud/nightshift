//! Migrating the catalogs and plan records: where each now belongs, and the links that follow it.

use nightshift_domain::migrate::carried;

use super::{
    carried_first, entry, is_plain_file, is_plain_folder, ls, record_run, shift_dir, Moves, Path,
    Plan, Record, LAYOUT_VERSION,
};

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

    /// A plan record left in staging by a shift that took its plan with it joins that shift, in
    /// the folder the moves of `map` give it. The records in `placed` already moved with their
    /// waiting plan.
    pub(super) fn plan_records(&self, map: &Moves, placed: &[String], out: &mut Vec<Record>) {
        let table = self.site.table();
        let (Some(dir), Some(to), Some(page_rel)) = (
            table.path_at(LAYOUT_VERSION, "plan-records"),
            table.path_at(LAYOUT_VERSION, "shift-plan-record"),
            table.path_at(LAYOUT_VERSION, "shift-page"),
        ) else {
            return;
        };
        if !is_plain_folder(&self.abs(dir)) {
            return;
        }
        let rests = (
            nightshift_domain::layout::shift_tail(to).unwrap_or(to),
            nightshift_domain::layout::shift_tail(page_rel).unwrap_or(page_rel),
        );
        for name in ls(&self.abs(dir))
            .into_iter()
            .filter(|n| !n.starts_with('.'))
        {
            if !placed.contains(&format!("{dir}/{name}")) {
                self.plan_record(&name, dir, (rests, map), out);
            }
        }
    }

    /// The record for one file `name` in the staging folder `dir`, whose plan waits no more.
    pub(super) fn plan_record(
        &self,
        name: &str,
        dir: &str,
        (rests, map): ((&str, &str), &Moves),
        out: &mut Vec<Record>,
    ) {
        let Some(key) = name.strip_suffix(".md") else {
            return;
        };
        let file = self.abs(&format!("{dir}/{name}"));
        if !is_plain_file(&file) {
            return;
        }
        let from = format!("{dir}/{key}.md");
        let Some(run) = record_run(&file).filter(|r| nightshift_domain::layout::shift_name_ok(r))
        else {
            self.pulled_plan_record(&from, key, out);
            return;
        };
        let Some(dest) = self.record_home(&run, rests) else {
            out.push(Record::Note(format!(
                "{from} stays: shift {run} has no single live or filed folder to take it"
            )));
            return;
        };
        let to = carried(map, &dest);
        // Another record may hold the place already where the shift's two halves meet.
        let held = if entry(&self.abs(&to)) { &to } else { &dest };
        match self.judge(&from, held, &[]) {
            "move" => out.push(Record::Move(from, to)),
            "same" => out.push(Record::Leave(from, to, "same".into())),
            _ => out.push(self.clash(&from, &to)),
        }
    }

    /// The private record `from` of the waiting plan `key`, in a clone that pulled the plan in its
    /// own folder, joins it there.
    fn pulled_plan_record(&self, from: &str, key: &str, out: &mut Vec<Record>) {
        let (Some(list), Some(to)) = (
            self.plan_path("plan-list", key),
            self.plan_path("plan-history", key),
        ) else {
            return;
        };
        if !is_plain_file(&self.abs(&list)) {
            return;
        }
        match self.judge(from, &to, &[]) {
            "move" => out.push(Record::Move(from.to_owned(), to)),
            "same" => out.push(Record::Leave(from.to_owned(), to, "same".into())),
            _ => out.push(self.clash(from, &to)),
        }
    }

    /// Where a plan record of the shift `run` goes, as the folders are now: its live folder, else
    /// the one filed folder that holds its page. `rests` are the record's and the page's paths
    /// inside a shift's folder.
    pub(super) fn record_home(
        &self,
        run: &str,
        (to_rest, page_rest): (&str, &str),
    ) -> Option<String> {
        if let Some(rdir) = shift_dir(self.site.state(), run).filter(|d| self.abs(d).is_dir()) {
            return Some(format!("{rdir}/{to_rest}"));
        }
        let root = self.archive_root();
        if super::layout4::outside(&root) {
            return None;
        }
        let shifts = nightshift_domain::layout::LAYOUT_3_SHIFTS_FOLDER;
        let found: Vec<String> = ls(&self.abs(&root))
            .into_iter()
            .filter(|f| !f.starts_with('.'))
            .flat_map(|f| {
                let flat = (f == run).then(|| format!("{root}/{f}/{page_rest}"));
                std::iter::once(format!("{root}/{f}/{shifts}/{run}/{page_rest}")).chain(flat)
            })
            .filter(|c| is_plain_file(&self.abs(c)))
            .collect();
        let [one] = found.as_slice() else {
            return None;
        };
        let folder = one.rsplit_once('/').map_or("", |(d, _)| d);
        Some(format!("{folder}/{to_rest}"))
    }

    /// The archive folder the project's rules name, else the layout's.
    pub(super) fn archive_root(&self) -> String {
        self.rules_value("archive", "root")
            .map(|r| r.trim_end_matches('/').to_owned())
            .or_else(|| self.cur("archive"))
            .unwrap_or_default()
    }
}
