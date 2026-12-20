//! Waiting plans into layout 4: each plan an earlier layout kept as `staging/plans/<plan>.md`
//! gets a folder of its own under `plans/`, with its record, the decision threads that belong to
//! it, and an identity. A staged plan that is the very revision a shift started from is that
//! shift's, so it makes no second waiting plan.

use std::collections::BTreeSet;

use nightshift_domain::layout::{LAYOUT_VERSION, PLANS_FOLDER};

use crate::plans::Identity;

use super::layout4::Moves;
use super::{entry, fs, is_plain_file, is_plain_folder, ls, record_started, under, Plan, Record};

/// Pairs of names: a thread and the plan it belongs to, or a revision and the shift started at it.
type Pairs = [(String, String)];

/// One staged plan: its key, its file, its text and its record when it has one.
struct Staged {
    key: String,
    file: String,
    text: String,
    record: Option<String>,
}

impl Plan<'_> {
    /// Every staged plan moved into a folder of its own, and the records it takes with it. Returns
    /// the staged records this step placed, which the plan-record step then leaves alone.
    pub(super) fn waiting_plans(&self, moves: &mut Moves, out: &mut Vec<Record>) -> Vec<String> {
        let Some(dir) = self.staged_plans() else {
            return Vec::new();
        };
        let records = self
            .site
            .table()
            .path_at(LAYOUT_VERSION, "plan-records")
            .map(str::to_owned);
        let mut staged = Vec::new();
        let mut left = 0;
        for name in ls(&self.abs(&dir)) {
            let file = under(&dir, &name);
            let key = name.strip_suffix(".md").filter(|k| {
                nightshift_domain::layout::shift_name_ok(k) && is_plain_file(&self.abs(&file))
            });
            let Some(key) = key else {
                left += 1;
                out.push(Record::Note(format!(
                    "{file} stays: it is not a plan, so it has no plan folder to move into"
                )));
                continue;
            };
            let record = records
                .as_deref()
                .map(|r| under(r, &name))
                .filter(|r| is_plain_file(&self.abs(r)));
            staged.push(Staged {
                key: key.to_owned(),
                text: fs::read_to_string(self.abs(&file)).unwrap_or_default(),
                file,
                record,
            });
        }
        let threads = self.thread_owners(&staged, out);
        let started = self.started_revisions();
        let mut placed = Vec::new();
        for plan in &staged {
            if !self.one_plan(plan, (&threads, &started), moves, &mut placed, out) {
                left += 1;
            }
        }
        if left == 0 {
            moves.renamed.push((dir.clone(), PLANS_FOLDER.to_owned()));
            moves.emptied.push(dir);
        }
        placed
    }

    /// The folder an earlier layout kept the plans in, when it is there.
    fn staged_plans(&self) -> Option<String> {
        let now = self.cur("plans")?;
        self.paths("plans")
            .into_iter()
            .find(|p| !p.is_empty() && *p != now && is_plain_folder(&self.abs(p)))
    }

    /// One staged plan into `plans/<key>/`: `true` when the staged file moves, `false` when it
    /// stays where it is.
    fn one_plan(
        &self,
        plan: &Staged,
        (threads, shifts): (&Pairs, &Pairs),
        moves: &mut Moves,
        placed: &mut Vec<String>,
        out: &mut Vec<Record>,
    ) -> bool {
        let started = plan
            .record
            .as_deref()
            .and_then(|r| record_started(&self.abs(r)));
        let revision = crate::plan_record::revision(&plan.text);
        let unnumbered = unnumbered_revision(&plan.text);
        let by_record = started
            .as_ref()
            .filter(|(_, at)| *at == revision)
            .map(|(run, _)| run.clone());
        let by_list = shifts
            .iter()
            .find(|(at, _)| *at == unnumbered)
            .map(|(_, folder)| folder.clone());
        if let Some(shift) = by_record.or(by_list) {
            out.push(Record::Note(format!(
                "{} stays: it is the revision {shift} started from, which that shift's punch list holds; nothing reads this copy",
                plan.file
            )));
            return false;
        }
        let folder = under(PLANS_FOLDER, &plan.key);
        let Some(list) = self.plan_path("plan-list", &plan.key) else {
            return false;
        };
        // An empty folder of the plan's name is its place, waiting for it.
        let taken = entry(&self.abs(&folder))
            && !(is_plain_folder(&self.abs(&folder)) && ls(&self.abs(&folder)).is_empty());
        if taken {
            if is_plain_file(&self.abs(&list))
                && fs::read(self.abs(&list)).ok() == fs::read(self.abs(&plan.file)).ok()
            {
                out.push(Record::Leave(plan.file.clone(), list, "same".into()));
            } else {
                out.push(self.clash(&plan.file, &folder));
            }
            return false;
        }
        moves.add(plan.file.clone(), list, out);
        if let Some(id) = self.plan_path("plan-identity", &plan.key) {
            out.push(Record::Write(id, self.waiting_identity(&plan.key).text()));
        }
        if let Some((run, _)) = &started {
            out.push(Record::Note(format!(
                "{} waits as its own plan: it changed after shift {run} started from it",
                plan.file
            )));
        }
        if let (Some(record), Some(to)) = (&plan.record, self.plan_path("plan-history", &plan.key))
        {
            moves.add(record.clone(), to, out);
            placed.push(record.clone());
        }
        if let Some(to_dir) = self.plan_path("plan-threads", &plan.key) {
            for (thread, owner) in threads {
                if *owner == plan.key {
                    let name = thread.rsplit('/').next().unwrap_or(thread);
                    moves.add(thread.clone(), under(&to_dir, name), out);
                }
            }
        }
        true
    }

    /// The identity of the waiting plan `key`: drawn from its name, so every clone of a project
    /// that migrates gives it the same one, unless a plan or shift has that one already.
    fn waiting_identity(&self, key: &str) -> Identity {
        let drawn = Identity::drawn_from(key);
        let mut folders: Vec<String> = [PLANS_FOLDER.to_owned(), self.archive_root()]
            .iter()
            .flat_map(|root| ls(&self.abs(root)).into_iter().map(|n| under(root, &n)))
            .collect();
        folders.extend(self.shift_folders());
        let path = self.plan_path("plan-identity", key).unwrap_or_default();
        let name = path.rsplit('/').next().unwrap_or_default();
        let used = folders.iter().any(|f| {
            let file = self.abs(&under(f, name));
            crate::plans::identity_at(&file).is_some_and(|i| i.id == drawn.id)
        });
        if used {
            Identity::fresh(None)
        } else {
            drawn
        }
    }

    /// The state-relative path of the per-plan key `key` inside the plan folder `plan`, in the
    /// current layout.
    pub(super) fn plan_path(&self, key: &str, plan: &str) -> Option<String> {
        self.site
            .table()
            .path_at(LAYOUT_VERSION, key)
            .map(|p| p.replacen('*', plan, 1))
    }

    /// The decision threads an earlier layout kept in staging that belong to exactly one staged
    /// plan, `(thread, plan key)`: the plan links to the thread, or the thread was written at a
    /// revision the plan or its record holds. A thread that matches several plans stays shared and
    /// is named; one that matches none is a project-wide thread and stays where it is.
    fn thread_owners(&self, staged: &[Staged], out: &mut Vec<Record>) -> Vec<(String, String)> {
        let Some(dir) = self
            .cur("decisions")
            .filter(|d| is_plain_folder(&self.abs(d)))
        else {
            return Vec::new();
        };
        let known: Vec<(String, BTreeSet<String>)> = staged
            .iter()
            .map(|p| (p.key.clone(), self.revisions_of(p)))
            .collect();
        let mut owned = Vec::new();
        for name in ls(&self.abs(&dir)) {
            let thread = under(&dir, &name);
            if name.starts_with('.') || !super::is_md(&name) || !is_plain_file(&self.abs(&thread)) {
                continue;
            }
            let text = fs::read_to_string(self.abs(&thread)).unwrap_or_default();
            let written = revisions_in(&text);
            let owners: Vec<&String> = staged
                .iter()
                .zip(&known)
                .filter(|(p, (_, revs))| {
                    p.text.contains(&format!("decisions/{name}")) || !written.is_disjoint(revs)
                })
                .map(|(p, _)| &p.key)
                .collect();
            match owners.as_slice() {
                [one] => owned.push((thread, (*one).clone())),
                [] => {}
                many => out.push(Record::Note(format!(
                    "{thread} stays: it matches the plans {}, so it belongs to no single one",
                    many.iter()
                        .map(|k| k.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))),
            }
        }
        owned
    }

    /// The revision of every started shift's punch list, live or filed, with the folder that
    /// holds it: a staged plan at one of these revisions is that shift's plan, already started.
    fn started_revisions(&self) -> Vec<(String, String)> {
        let mut lists: Vec<String> = Vec::new();
        for root in [
            nightshift_domain::layout::LAYOUT_3_SHIFTS_FOLDER,
            nightshift_domain::layout::SHIFTS_FOLDER,
        ] {
            lists.extend(
                ls(&self.abs(root))
                    .into_iter()
                    .map(|s| format!("{root}/{s}")),
            );
        }
        let live = lists.len();
        let archive = self.archive_root();
        if !archive.is_empty() && !super::layout4::outside(&archive) {
            for group in ls(&self.abs(&archive)) {
                let at = under(&archive, &group);
                let runs = under(&at, nightshift_domain::layout::LAYOUT_3_SHIFTS_FOLDER);
                lists.extend(ls(&self.abs(&runs)).into_iter().map(|s| under(&runs, &s)));
                lists.push(at);
            }
        }
        lists
            .into_iter()
            .enumerate()
            .filter_map(|(n, folder)| {
                let text = fs::read_to_string(self.abs(&under(&folder, "punch-list.md"))).ok()?;
                let name = if n < live {
                    format!("shift {}", folder.rsplit('/').next().unwrap_or_default())
                } else {
                    format!("the shift filed in {folder}")
                };
                Some((unnumbered_revision(&text), name))
            })
            .collect()
    }

    /// Every revision a staged plan has been at: its own, and each one its record names.
    fn revisions_of(&self, plan: &Staged) -> BTreeSet<String> {
        let mut revs = BTreeSet::new();
        revs.insert(crate::plan_record::revision(&plan.text));
        if let Some(r) = &plan.record {
            revs.extend(revisions_in(
                &fs::read_to_string(self.abs(r)).unwrap_or_default(),
            ));
        }
        revs
    }
}

/// The revision of a plan with the item ids Start gives each item left out, so a staged plan and
/// the punch list a shift started from it compare alike.
fn unnumbered_revision(text: &str) -> String {
    let plain: Vec<&str> = text
        .split('\n')
        .map(nightshift_domain::punch::without_id)
        .collect();
    crate::plan_record::revision(&plain.join("\n"))
}

/// Every revision a record's lines name, ` · revision <r>`.
fn revisions_in(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|l| l.starts_with("- "))
        .flat_map(|l| l.split(" · "))
        .filter_map(|part| part.strip_prefix("revision "))
        .map(|r| r.trim_end_matches('\r').to_owned())
        .filter(|r| !r.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::revisions_in;

    #[test]
    fn a_record_names_each_revision_it_was_written_at() {
        let text = "# Record — Night\n\n- proposed · A · 2026-12-01 10:00 · revision a.b.c\n- started · A · 2026-12-02 10:00 · revision d.e.f · run night\nrevision x.y.z in prose\n";
        let revs: Vec<String> = revisions_in(text).into_iter().collect();
        assert_eq!(revs, ["a.b.c", "d.e.f"]);
    }
}
