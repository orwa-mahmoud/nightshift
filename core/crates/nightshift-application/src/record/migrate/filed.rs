//! Filed shifts into layout 4: every shift an earlier layout filed inside a group folder,
//! `<root>/<group>/runs/<name>/`, in an archive folder of its own.

use std::collections::BTreeSet;

use nightshift_domain::layout::{
    AGENTS_FOLDER, HISTORY_SUBJECTS_FOLDER, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER,
    LAYOUT_3_SHIFTS_FOLDER, RUNTIME_FOLDER,
};
use nightshift_domain::list_files::{CONTRACT_FILE, ONE_FILE_LIST};
use nightshift_domain::migrate::Record;
use nightshift_domain::shift_records::archive_date;

use super::halves::Home;
use super::layout4::{is_litter, outside, Moves, Place, SHIFT_ID_FILE};
use super::steps::same_file;
use super::{entry, ls, Plan};
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use nightshift_domain::path_text::under;

/// The identity a shift filed before its id was known records.
pub(super) const UNKNOWN_ID: &str = "unknown";

/// How many characters of a shift's identity end its folder's name where the archive is shared.
pub(super) const TAG_LENGTH: usize = 6;

/// What one group folder holds, by name.
pub(super) struct Group {
    /// The group's folder.
    pub(super) at: String,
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
                let held = self.send_home(&group, self.group(at), moves, out);
                if held.shifts.is_empty() {
                    continue;
                }
                match self.filings(&root, &group, &held, &claimed) {
                    Ok((filings, owner)) => {
                        claimed.extend(filings.iter().map(|f| (f.folder.clone(), f.id.clone())));
                        self.separate(&root, &held, &filings, owner, moves, out);
                    }
                    Err(why) => {
                        out.push(Record::Unplaced(format!(
                            "{} stays as filed: {why}",
                            held.at
                        )));
                        moves.kept.push(held.at);
                    }
                }
            } else if self.holds_a_shift(&at) {
                let place = Place {
                    disk: &at,
                    now: &at,
                };
                self.renames(place, moves, out);
            }
        }
    }

    /// The private halves in `group`, each joined to the filed shift whose other half a pull
    /// brought, and what is left of the group: the shifts that are whole.
    fn send_home(
        &self,
        name: &str,
        mut group: Group,
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) -> Group {
        let mut homes: Vec<String> = Vec::new();
        let mut whole = true;
        for shift in std::mem::take(&mut group.shifts) {
            let at = under(&group.runs, &shift);
            match self.other_half(name, &group, &at) {
                Home::None => group.shifts.push(shift),
                Home::At(home) => {
                    let places = (Place::still(at.as_str()), Place::still(home.as_str()));
                    if self.settle(places, "", &ls(&self.abs(&at)), moves, out) {
                        moves.empty(Place::still(&at), &home);
                        self.earlier_names(&at, &home, moves);
                    } else {
                        whole = false;
                    }
                    homes.push(home);
                }
                Home::Several(filed) => {
                    whole = false;
                    out.push(Record::Unplaced(format!(
                        "{at} stays: it holds the private files of a shift filed elsewhere, and {} could each be it",
                        filed.join(", ")
                    )));
                }
            }
        }
        if !group.shifts.is_empty() || homes.is_empty() {
            return group;
        }
        for empty in &group.empty {
            moves.emptied.push(under(&group.runs, empty));
        }
        self.send_own(&group, &homes, whole, moves, out);
        group
    }

    /// Whether the folder at `rel` is one shift's: it names the shift's identity or holds its list.
    pub(super) fn holds_a_shift(&self, rel: &str) -> bool {
        is_plain_file(&self.abs(&under(rel, SHIFT_ID_FILE))) || self.has_list(rel)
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
        let of_group = self.recorded_id(&group.at);
        let mut ids: Vec<Option<String>> = group
            .shifts
            .iter()
            .map(|s| self.recorded_id(&under(&group.runs, s)))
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
            return Err(format!("{} holds two filings of one shift", group.runs));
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
                return Err(format!("{path} and {other} are both there and differ"));
            }
            taken.push((name, path));
        }
        Ok(())
    }

    /// The first name the archive layout gives the filed shift in `shift`, tagged on a site that
    /// shares its records: named by the date the group's name opens with, its id and its title.
    pub(super) fn filed_base(&self, group: &str, id: &str, shift: &str) -> String {
        let base = self.untagged_base(group, id, shift);
        if self.shared {
            let tag: String = if id == UNKNOWN_ID {
                nightshift_domain::digest::sha256_hex(group.as_bytes())
            } else {
                id.to_owned()
            }
            .chars()
            .take(TAG_LENGTH)
            .collect();
            format!("{base}-{tag}")
        } else {
            base
        }
    }

    /// That name without its tag.
    pub(super) fn untagged_base(&self, group: &str, id: &str, shift: &str) -> String {
        let layout = nightshift_domain::archive::folder_layout(
            &self.rules_value("archive", "layout").unwrap_or_default(),
        )
        .to_owned();
        let date = archive_date(group).unwrap_or(group);
        nightshift_domain::archive::named_base(&layout, date, id, &self.title_of(shift))
    }

    /// The title of the shift in the folder `shift`: its punch list's, else the folder's name.
    pub(super) fn title_of(&self, shift: &str) -> String {
        let list = [ONE_FILE_LIST, CONTRACT_FILE].map(|name| self.abs(&under(shift, name)));
        let title = list
            .iter()
            .find_map(|list| crate::shift::punch_file::read(list).ok())
            .map_or_default(|t| nightshift_domain::punch::shift_name(&t));
        if title.is_empty() {
            shift.rsplit('/').next().unwrap_or_default().to_owned()
        } else {
            title
        }
    }

    /// The first of `base`, `base-shift-2`, `base-shift-3` and so on that no folder holds and no
    /// earlier group of this move claimed. A folder already filed for the same shift is refused:
    /// which records of two filings of one shift go together is not for a program to say.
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
                    entry(&path)
                        .then(|| crate::filing::archive::shift_id_of(&path).unwrap_or_default())
                });
            match owner {
                None => return Ok(name),
                Some(o) if known && o.trim() == id => {
                    return Err(format!(
                        "{} is already filed for the same shift ({id})",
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
            moves.land(Place::still(&filing.shift), &now, out);
            let place = Place {
                disk: &filing.shift,
                now: &now,
            };
            self.renames(place, moves, out);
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
            out.push(Record::Unplaced(format!(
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
        let to = if first == group.at {
            Place::still(&group.at)
        } else {
            Place {
                disk: &filings[0].shift,
                now: &first,
            }
        };
        if first != group.at {
            self.settle((Place::still(&group.at), to), "", &group.own, moves, out);
        }
        self.settle(
            (Place::still(&group.runs), to),
            "",
            &group.strays,
            moves,
            out,
        );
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
        let places = (Place::still(&filing.shift), Place::still(&group.at));
        self.settle(places, "", &ls(&self.abs(&filing.shift)), moves, out);
        moves.empty(Place::still(&filing.shift), &group.at);
    }

    /// What the group held beside its shifts, joined to the one filed shift they went to; `whole`
    /// when nothing of them stayed.
    fn send_own(
        &self,
        group: &Group,
        homes: &[String],
        mut whole: bool,
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) {
        // The group's own records went with its one shift; so do the private ones among them.
        let home = homes[0].clone();
        let own: Vec<String> = group
            .own
            .iter()
            .filter(|e| !is_litter(e))
            .cloned()
            .collect();
        if homes.len() > 1 && !own.is_empty() && home != group.at {
            out.push(Record::Unplaced(format!(
                "{} keeps {}: they belong to no single one of its shifts",
                group.at,
                own.join(", ")
            )));
            return;
        }
        let to = Place::still(home.as_str());
        if self.settle(
            (Place::still(&group.runs), to),
            "",
            &group.strays,
            moves,
            out,
        ) && whole
        {
            moves.empty(Place::still(&group.runs), &home);
        } else {
            whole = false;
        }
        if home != group.at {
            let own = self.settle((Place::still(&group.at), to), "", &group.own, moves, out);
            if own && whole {
                moves.empty(Place::still(&group.at), &home);
            }
        }
    }
}

/// Whether the folder `name` is one the archive layout gives a shift whose first name is `base`:
/// that name, or the one a repeat of it gets.
pub(super) fn names_folder(name: &str, base: &str) -> bool {
    name == base
        || name
            .strip_prefix(&format!("{base}-shift-"))
            .is_some_and(nightshift_domain::words::is_digits)
}

/// The current name of an entry of a shift's folder.
fn inner_name(name: &str) -> &str {
    match name {
        LAYOUT_3_RUNTIME_FOLDER => RUNTIME_FOLDER,
        LAYOUT_3_AGENTS_FOLDER => AGENTS_FOLDER,
        other => other,
    }
}
