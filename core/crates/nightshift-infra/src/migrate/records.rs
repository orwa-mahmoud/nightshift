//! Migrating the catalogs and plan records: where each now belongs, and the links that follow it.

use super::{
    carried_first, entry, fs, is_plain_file, is_plain_folder, ls, record_run, shift_dir, Path,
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

    /// A plan record left in staging by a run that took its plan with it joins that run.
    pub(super) fn plan_records(&self, out: &mut Vec<Record>) {
        let table = self.site.table();
        let (Some(dir), Some(to), Some(plans), Some(page_rel)) = (
            table.path_at(LAYOUT_VERSION, "plan-records"),
            table.path_at(LAYOUT_VERSION, "shift-plan-record"),
            table.path_at(LAYOUT_VERSION, "plans"),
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
            self.plan_record(&name, (dir, plans), rests, out);
        }
    }

    /// The record for one file `name` in the staging folder `dir`, whose plan is not in `plans`.
    pub(super) fn plan_record(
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
        let Some(run) = record_run(&file).filter(|r| nightshift_domain::layout::shift_name_ok(r))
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
    pub(super) fn record_home(
        &self,
        run: &str,
        (to_rest, page_rest): (&str, &str),
    ) -> Option<(String, String)> {
        if let Some(rdir) = shift_dir(self.site.state(), run).filter(|d| self.abs(d).is_dir()) {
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
    pub(super) fn relink_record(
        &self,
        file: &Path,
        dest: &str,
        page: String,
        out: &mut Vec<Record>,
    ) {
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

    pub(super) fn archive_root(&self) -> String {
        let root = crate::prefs::pref_read_only(self.site, "archive", "root");
        if root.is_empty() {
            self.cur("archive").unwrap_or_default()
        } else {
            root
        }
    }
}
