//! Filed shifts into layout 4: every shift an earlier layout filed inside a group folder,
//! `<root>/<group>/runs/<name>/`, in an archive folder of its own.

use std::collections::BTreeSet;

use nightshift_domain::layout::{
    AGENTS_FOLDER, HISTORY_SUBJECTS_FOLDER, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER,
    LAYOUT_3_SHIFTS_FOLDER, RUNTIME_FOLDER,
};
use nightshift_domain::shift_records::archive_date;

use super::layout4::{is_litter, outside, Moves, Place, SHIFT_ID_FILE};
use super::steps::same_file;
use super::{entry, fs, is_plain_file, is_plain_folder, ls, under, Plan, Record};

/// The identity a shift filed before its id was known records.
const UNKNOWN_ID: &str = "unknown";

/// What one group folder holds, by name.
struct Group {
    /// The group's folder.
    at: String,
    /// Its `runs/` folder.
    runs: String,
    /// The shifts in `runs/`.
    shifts: Vec<String>,
    /// Folders in `runs/` with nothing in them.
    empty: Vec<String>,
    /// What else `runs/` holds.
    strays: Vec<String>,
    /// The group's own records, beside `runs/`.
    own: Vec<String>,
}

impl Group {
    /// What the group holds beside its shifts, the files the system left aside.
    fn shared(&self) -> Vec<String> {
        let runs = format!("{LAYOUT_3_SHIFTS_FOLDER}/");
        self.own
            .iter()
            .filter(|e| !is_litter(e))
            .cloned()
            .chain(
                self.strays
                    .iter()
                    .filter(|e| !is_litter(e))
                    .map(|e| format!("{runs}{e}")),
            )
            .collect()
    }
}

/// Where one shift of a group goes.
struct Filing {
    /// The shift's folder inside the group.
    shift: String,
    /// Its name under the archive root.
    folder: String,
    id: String,
}

impl Plan<'_> {
    /// Every filed shift: the shifts of each group folder in folders of their own, and the
    /// runtime and agents of every folder that is already one shift's.
    pub(super) fn filed_shifts(&self, moves: &mut Moves, out: &mut Vec<Record>) {
        let root = self.archive_root();
        if root.is_empty() || outside(&root) || !is_plain_folder(&self.abs(&root)) {
            return;
        }
        let mut claimed: Vec<(String, String)> = Vec::new();
        for group in ls(&self.abs(&root)) {
            let at = under(&root, &group);
            if group.starts_with('.')
                || group == HISTORY_SUBJECTS_FOLDER
                || !is_plain_folder(&self.abs(&at))
            {
                continue;
            }
            if is_plain_folder(&self.abs(&under(&at, LAYOUT_3_SHIFTS_FOLDER))) {
                let held = self.group(at);
                if held.shifts.is_empty() {
                    continue;
                }
                match self.filings(&root, &group, &held, &claimed) {
                    Ok((filings, owner)) => {
                        claimed.extend(filings.iter().map(|f| (f.folder.clone(), f.id.clone())));
                        self.separate(&root, &held, &filings, owner, moves, out);
                    }
                    Err(why) => {
                        out.push(Record::Note(format!("{} stays as filed: {why}", held.at)));
                        moves.kept.push(held.at);
                    }
                }
            } else if self.holds_a_shift(&at) {
                let place = Place {
                    disk: &at,
                    now: &at,
                };
                self.inside(place, moves, out);
            }
        }
    }

    /// Whether the folder at `rel` is one shift's: it names the shift's identity or holds its list.
    fn holds_a_shift(&self, rel: &str) -> bool {
        is_plain_file(&self.abs(&under(rel, SHIFT_ID_FILE)))
            || is_plain_file(&self.abs(&under(rel, "punch-list.md")))
    }

    fn group(&self, at: String) -> Group {
        let runs = under(&at, LAYOUT_3_SHIFTS_FOLDER);
        let (folders, strays): (Vec<String>, Vec<String>) = ls(&self.abs(&runs))
            .into_iter()
            .partition(|e| is_plain_folder(&self.abs(&under(&runs, e))));
        let (empty, shifts) = folders
            .into_iter()
            .partition(|f| ls(&self.abs(&under(&runs, f))).is_empty());
        let own = ls(&self.abs(&at))
            .into_iter()
            .filter(|e| e != LAYOUT_3_SHIFTS_FOLDER)
            .collect();
        Group {
            at,
            runs,
            shifts,
            empty,
            strays,
            own,
        }
    }

    /// Where each shift of `group` goes, and which of them the group's own records belong to: the
    /// only one, or the one the group's identity names. The shift whose folder the group's name
    /// already is stays there and gives the group its place.
    ///
    /// # Errors
    /// Why the group stays as filed: its shifts cannot be told apart, two records take one place,
    /// or a shift is filed elsewhere too.
    fn filings(
        &self,
        root: &str,
        name: &str,
        group: &Group,
        claimed: &[(String, String)],
    ) -> Result<(Vec<Filing>, Option<usize>), String> {
        let (ids, owner) = self.identities(group)?;
        for (n, shift) in group.shifts.iter().enumerate() {
            let shift = under(&group.runs, shift);
            self.one_layout(&shift)?;
            if owner == Some(n) {
                self.join(group, &shift)?;
            }
        }
        // Records of no single shift keep the group's folder, so no shift takes it.
        let shared = owner.is_none() && !group.shared().is_empty();
        let bases: Vec<String> = ids
            .iter()
            .zip(&group.shifts)
            .map(|(id, shift)| self.filed_base(name, id, &under(&group.runs, shift)))
            .collect();
        let first = owner
            .or_else(|| bases.iter().position(|base| names_folder(name, base)))
            .unwrap_or(0);
        let mut order: Vec<usize> = (0..ids.len()).collect();
        order.swap(0, first);
        order[1..].sort_unstable();
        let mut claimed = claimed.to_vec();
        let mut filings: Vec<Filing> = Vec::new();
        for n in order {
            let id = ids[n].clone();
            let folder = if n == first && !shared && names_folder(name, &bases[n]) {
                name.to_owned()
            } else {
                self.free_folder(root, &bases[n], &id, &claimed)?
            };
            claimed.push((folder.clone(), id.clone()));
            filings.push(Filing {
                shift: under(&group.runs, &group.shifts[n]),
                folder,
                id,
            });
        }
        // The filings are in their own order: the owner, when there is one, comes first.
        Ok((filings, owner.map(|_| 0)))
    }

    /// The identity of each shift of `group`, and the shift the group's own records belong to.
    ///
    /// # Errors
    /// Several shifts of which one has no identity, or two have the same.
    fn identities(&self, group: &Group) -> Result<(Vec<String>, Option<usize>), String> {
        let known = |dir: &str| {
            crate::archive::shift_id_of(&self.abs(dir))
                .map(|id| id.trim().to_owned())
                .filter(|id| !id.is_empty() && id != UNKNOWN_ID)
        };
        let of_group = known(&group.at);
        let mut ids: Vec<Option<String>> = group
            .shifts
            .iter()
            .map(|s| known(&under(&group.runs, s)))
            .collect();
        if let [only] = ids.as_mut_slice() {
            let id = of_group.or_else(|| only.take());
            return Ok((vec![id.unwrap_or_else(|| UNKNOWN_ID.to_owned())], Some(0)));
        }
        let mut owner = None;
        if let Some(id) = of_group {
            owner = ids.iter().position(|i| i.as_ref() == Some(&id));
            let nameless: Vec<usize> = (0..ids.len()).filter(|n| ids[*n].is_none()).collect();
            if let ([one], None) = (nameless.as_slice(), owner) {
                ids[*one] = Some(id);
                owner = Some(*one);
            }
        }
        let count = ids.len();
        let ids: Vec<String> = ids.into_iter().flatten().collect();
        if ids.len() < count {
            return Err(format!(
                "{} holds {count} shifts and not each has an identity of its own, so its records cannot be told apart",
                group.runs
            ));
        }
        if ids.iter().collect::<BTreeSet<_>>().len() < count {
            return Err(format!(
                "{} holds two filings of one shift - join them by hand, then run this again",
                group.runs
            ));
        }
        Ok((ids, owner))
    }

    /// Whether the shift in `shift` keeps its folders under one layout's names.
    ///
    /// # Errors
    /// It holds both an earlier layout's folder and the current one.
    fn one_layout(&self, shift: &str) -> Result<(), String> {
        let held = |name: &str| entry(&self.abs(&under(shift, name)));
        let both = [
            (LAYOUT_3_RUNTIME_FOLDER, RUNTIME_FOLDER),
            (LAYOUT_3_AGENTS_FOLDER, AGENTS_FOLDER),
        ]
        .iter()
        .any(|(old, new)| held(old) && held(new));
        if both {
            return Err(format!(
                "{shift} holds both an earlier layout's folder and the current one"
            ));
        }
        Ok(())
    }

    /// Whether the group's own records and the shift's fit in one folder.
    ///
    /// # Errors
    /// Both hold a name, other than an identity they record alike or a file the system left.
    fn join(&self, group: &Group, shift: &str) -> Result<(), String> {
        let beside = |dir: &str, names: &[String]| -> Vec<String> {
            names.iter().map(|e| under(dir, e)).collect()
        };
        let mut all = beside(&group.at, &group.own);
        all.extend(beside(&group.runs, &group.strays));
        let mut taken: Vec<(String, String)> = ls(&self.abs(shift))
            .into_iter()
            .map(|e| (inner_name(&e).to_owned(), under(shift, &e)))
            .collect();
        for path in all {
            let name = path.rsplit('/').next().unwrap_or_default();
            if is_litter(name) {
                continue;
            }
            let name = inner_name(name).to_owned();
            if let Some((_, other)) = taken.iter().find(|(n, _)| *n == name) {
                if name == SHIFT_ID_FILE && same_file(&self.abs(&path), &self.abs(other)) {
                    continue;
                }
                return Err(format!(
                    "{path} and {other} are both there and differ - keep one by hand, then run this again"
                ));
            }
            taken.push((name, path));
        }
        Ok(())
    }

    /// The first name the archive layout gives the filed shift in `shift`, tagged on a site that
    /// shares its records: named by the date the group's name opens with, its id and its title.
    fn filed_base(&self, group: &str, id: &str, shift: &str) -> String {
        let layout = nightshift_domain::archive::folder_layout(
            &self.rules_value("archive", "layout").unwrap_or_default(),
        )
        .to_owned();
        let title = fs::read_to_string(self.abs(&under(shift, "punch-list.md")))
            .map_or_default(|t| nightshift_domain::punch::shift_name(&t));
        let title = if title.is_empty() {
            shift.rsplit('/').next().unwrap_or_default().to_owned()
        } else {
            title
        };
        let date = archive_date(group).unwrap_or(group);
        let base = nightshift_domain::archive::named_base(&layout, date, id, &title);
        if self.shared {
            let tag: String = if id == UNKNOWN_ID {
                nightshift_domain::punch::digest_bytes(group.as_bytes())
            } else {
                id.to_owned()
            }
            .chars()
            .take(6)
            .collect();
            format!("{base}-{tag}")
        } else {
            base
        }
    }

    /// The first of `base`, `base-shift-2`, `base-shift-3` and so on that no folder holds and no
    /// earlier group of this move claimed. A folder already filed for the same shift is refused:
    /// two filings of one shift are joined by hand.
    fn free_folder(
        &self,
        root: &str,
        base: &str,
        id: &str,
        claimed: &[(String, String)],
    ) -> Result<String, String> {
        let known = id != UNKNOWN_ID;
        let mut name = base.to_owned();
        let mut n = 1;
        loop {
            let path = self.abs(&under(root, &name));
            let owner = claimed
                .iter()
                .find(|(f, _)| *f == name)
                .map(|(_, o)| o.clone())
                .or_else(|| {
                    entry(&path).then(|| crate::archive::shift_id_of(&path).unwrap_or_default())
                });
            match owner {
                None => return Ok(name),
                Some(o) if known && o.trim() == id => {
                    return Err(format!(
                        "{} is already filed for the same shift ({id}) - join the two by hand, then run this again",
                        under(root, &name)
                    ));
                }
                Some(_) => {}
            }
            n += 1;
            name = format!("{base}-shift-{n}");
        }
    }

    /// The moves that give each shift of `group` the folder `filings` names, the group's own
    /// records with the shift that owns them.
    fn separate(
        &self,
        root: &str,
        group: &Group,
        filings: &[Filing],
        owner: Option<usize>,
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) {
        for filing in filings {
            let now = under(root, &filing.folder);
            if now == group.at {
                self.move_up(filing, group, moves, out);
                continue;
            }
            moves.add(filing.shift.clone(), now.clone(), out);
            let place = Place {
                disk: &filing.shift,
                now: &now,
            };
            self.inside(place, moves, out);
        }
        moves
            .emptied
            .extend(group.empty.iter().map(|e| under(&group.runs, e)));
        let shared = if owner.is_some() {
            Vec::new()
        } else {
            group.shared()
        };
        if !shared.is_empty() {
            out.push(Record::Note(format!(
                "{} keeps {}: its shifts get folders of their own, and these records belong to no single one",
                group.at,
                shared.join(", ")
            )));
            if group.strays.is_empty() {
                moves.emptied.push(group.runs.clone());
            }
            return;
        }
        let first = under(root, &filings[0].folder);
        let mut taken: BTreeSet<String> = ls(&self.abs(&filings[0].shift)).into_iter().collect();
        if first == group.at {
            taken.extend(group.own.iter().cloned());
        } else {
            for e in &group.own {
                let name = free_name(&mut taken, e);
                moves.add(under(&group.at, e), under(&first, &name), out);
            }
        }
        for e in &group.strays {
            let name = free_name(&mut taken, e);
            moves.add(under(&group.runs, e), under(&first, &name), out);
        }
        moves.emptied.push(group.runs.clone());
        if filings.len() == 1 {
            moves.renamed.push((group.runs.clone(), first.clone()));
        }
        if first != group.at {
            moves.emptied.push(group.at.clone());
            moves.renamed.push((group.at.clone(), first));
        }
    }

    /// The shift of `filing` moved up into its group's folder, entry by entry, its runtime and
    /// agents folders renamed on the way.
    fn move_up(&self, filing: &Filing, group: &Group, moves: &mut Moves, out: &mut Vec<Record>) {
        let mut taken: BTreeSet<String> = group.own.iter().cloned().collect();
        let mut agents = None;
        for e in ls(&self.abs(&filing.shift)) {
            let from = under(&filing.shift, &e);
            if inner_name(&e) == AGENTS_FOLDER {
                agents = Some(from.clone());
            }
            let name = free_name(&mut taken, inner_name(&e));
            moves.add(from.clone(), under(&group.at, &name), out);
            if name == RUNTIME_FOLDER {
                self.runtime_files(&from, &group.at, moves, out);
            }
        }
        moves.emptied.push(filing.shift.clone());
        moves.renamed.push((filing.shift.clone(), group.at.clone()));
        if let Some(disk) = agents {
            let now = under(&group.at, AGENTS_FOLDER);
            let place = Place {
                disk: &disk,
                now: &now,
            };
            self.agents(place, moves, out);
        }
        let place = Place {
            disk: &filing.shift,
            now: &group.at,
        };
        self.competitions(place, moves, out);
    }
}

/// Whether the folder `name` is one the archive layout gives a shift whose first name is `base`:
/// that name, or the one a repeat of it gets.
fn names_folder(name: &str, base: &str) -> bool {
    name == base
        || name
            .strip_prefix(&format!("{base}-shift-"))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// `name`, or the first `name-2`, `name-3` and so on that is free when `taken` holds it: for a file
/// the system left, or a second copy of the shift's identity. Every other record was found to have
/// its name to itself.
fn free_name(taken: &mut BTreeSet<String>, name: &str) -> String {
    let mut free = name.to_owned();
    let mut n = 1;
    while (is_litter(name) || name == SHIFT_ID_FILE) && taken.contains(&free) {
        n += 1;
        free = format!("{name}-{n}");
    }
    taken.insert(free.clone());
    free
}

/// The current name of an entry of a shift's folder.
fn inner_name(name: &str) -> &str {
    match name {
        LAYOUT_3_RUNTIME_FOLDER => RUNTIME_FOLDER,
        LAYOUT_3_AGENTS_FOLDER => AGENTS_FOLDER,
        other => other,
    }
}
