//! Archive folders that hold only what an earlier version filed each time a shift ended: its
//! settings, usage readings and findings. No shift was filed there, so each record goes back to the
//! shift it came from, live or filed, and the folder goes.

use crate::system::fs;
use nightshift_domain::path_text::name_of;
use std::path::Path;

use nightshift_domain::layout::{
    HISTORY_SUBJECTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER, LAYOUT_3_SHIFTS_FOLDER, RUNTIME_FOLDER,
    SHIFTS_FOLDER,
};
use nightshift_domain::migrate::carried;
use serde_json::Value;

use super::filed::UNKNOWN_ID;
use super::halves::{known, Home};
use super::layout4::{is_litter, outside, Moves, Place, SHIFT_ID_FILE};
use super::moves::{composed, inside_of, named};
use super::steps::is_empty_file;
use super::{ls, Plan, Record};
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use nightshift_domain::path_text::under;

const POLICY: &str = "shift-policy";
const EVIDENCE: &str = "evidence";
/// The runtime records an ending filed, by their keys.
const FILED_AT_AN_ENDING: [&str; 4] = [POLICY, "usage", "usage-shift", EVIDENCE];
/// The folder of a shift's runtime records, under either layout's name.
const RUNTIME_FOLDERS: [&str; 2] = [RUNTIME_FOLDER, LAYOUT_3_RUNTIME_FOLDER];

/// One such folder, by its paths on disk.
struct Leftover {
    at: String,
    /// Its runtime folders.
    folders: Vec<String>,
    records: Vec<String>,
    /// The identity of the shift that ended.
    id: Option<String>,
}

/// Where the records of one leftover go.
struct Destination {
    /// The folder they go into, as it stands once the moves planned so far are made.
    folder: String,
    /// The identity they are named by where a plain name would mislead or is taken.
    id: String,
    /// Whether that identity is the shift's own, so its settings are the ones the shift ran with.
    own: bool,
}

impl Plan<'_> {
    /// The moves that give each leftover's records back to their shift, after those of `moves`. One
    /// whose shift is not known stays and is named.
    pub(super) fn settings_only(&self, moves: &mut Moves, out: &mut Vec<Record>) {
        let map = composed(&moves.list);
        let (mut leftovers, shifts) = self.leftovers_and_shifts();
        leftovers.retain(|left| !joined(&left.at, moves));
        for left in leftovers {
            match self.home_of(&left, &shifts) {
                Home::At(home) => self.give_back(&left, &home, &map, moves, out),
                Home::None => out.push(Record::Unplaced(format!(
                    "{} stays: it holds only the settings of an ended shift, and no shift of this project is known to be that one",
                    left.at
                ))),
                Home::Several(homes) => out.push(Record::Unplaced(format!(
                    "{} stays: it holds only the settings of an ended shift, and {} could each be it",
                    left.at,
                    homes.join(", ")
                ))),
            }
        }
    }

    /// The archive's leftovers, and the folder of every shift, live and filed.
    fn leftovers_and_shifts(&self) -> (Vec<Leftover>, Vec<String>) {
        let mut shifts = self.live_folders();
        let mut leftovers = Vec::new();
        let root = self.archive_root();
        if root.is_empty() || outside(&root) {
            return (leftovers, shifts);
        }
        for name in ls(&self.abs(&root)) {
            let at = under(&root, &name);
            if name.starts_with('.')
                || name == HISTORY_SUBJECTS_FOLDER
                || !is_plain_folder(&self.abs(&at))
            {
                continue;
            }
            let group = under(&at, LAYOUT_3_SHIFTS_FOLDER);
            if let Some(left) = self.as_leftover(&at) {
                leftovers.push(left);
            } else if is_plain_folder(&self.abs(&group)) {
                shifts.extend(ls(&self.abs(&group)).iter().map(|s| under(&group, s)));
            } else {
                shifts.push(at);
            }
        }
        shifts.retain(|shift| self.takes_records(shift));
        (leftovers, shifts)
    }

    /// The folder of every live shift, in either layout.
    fn live_folders(&self) -> Vec<String> {
        self.shift_names()
            .iter()
            .flat_map(|name| [SHIFTS_FOLDER, LAYOUT_3_SHIFTS_FOLDER].map(|root| under(root, name)))
            .collect()
    }

    /// Whether `shift` is a folder whose runtime folder is one too, or is not there yet.
    fn takes_records(&self, shift: &str) -> bool {
        is_plain_folder(&self.abs(shift))
            && RUNTIME_FOLDERS.iter().all(|name| {
                let path = self.abs(&under(shift, name));
                !super::entry(&path) || is_plain_folder(&path)
            })
    }

    /// The archive folder `at` as a leftover; `None` when it holds nothing, or anything an ending
    /// did not file.
    fn as_leftover(&self, at: &str) -> Option<Leftover> {
        let (folders, mut records): (Vec<String>, Vec<String>) = ls(&self.abs(at))
            .iter()
            .map(|name| under(at, name))
            .partition(|path| {
                RUNTIME_FOLDERS.contains(&name_of(path)) && is_plain_folder(&self.abs(path))
            });
        for folder in &folders {
            records.extend(ls(&self.abs(folder)).iter().map(|name| under(folder, name)));
        }
        let from_an_ending = records.iter().all(|r| self.filed_at_an_ending(r));
        if !from_an_ending || records.iter().all(|r| is_litter(name_of(r))) {
            return None;
        }
        let id = self
            .recorded_id(at)
            .or_else(|| records.iter().find_map(|r| self.policy_id(r)))
            .filter(|id| names_a_file(id));
        Some(Leftover {
            at: at.to_owned(),
            folders,
            records,
            id,
        })
    }

    /// Whether the archived record `path` is one an ending left: its claim of the folder, a runtime
    /// record it filed, or a file the system added.
    fn filed_at_an_ending(&self, path: &str) -> bool {
        let (name, file) = (name_of(path), is_plain_file(&self.abs(path)));
        if name == SHIFT_ID_FILE || is_litter(name) {
            return file;
        }
        let mut names: Vec<String> = FILED_AT_AN_ENDING
            .iter()
            .filter_map(|key| self.record_name(key))
            .collect();
        // The oldest layouts filed a policy under its shift's identity.
        names.extend(self.record_name(POLICY).map(|name| with(&name, "*")));
        named(name, &names) && (file || is_plain_folder(&self.abs(path)))
    }

    /// The identity of the shift whose policy the file `path` is, whichever version wrote it.
    fn policy_id(&self, path: &str) -> Option<String> {
        let text = fs::read_to_string(self.abs(path)).ok()?;
        let policy: Value = serde_json::from_str(&text).ok()?;
        known(policy.get("shiftId")?.as_str()?)
    }

    /// The shift among `shifts` that `left` came from: the live one its claim names, else the one
    /// that has its identity, else the one that keeps the morning page of that ending.
    fn home_of(&self, left: &Leftover, shifts: &[String]) -> Home {
        let Some(id) = &left.id else {
            return self.claimant(&left.at, shifts);
        };
        let mut homes: Vec<&String> = shifts
            .iter()
            .filter(|s| self.ids_of(s).contains(id))
            .collect();
        if homes.is_empty() {
            homes = shifts.iter().filter(|s| self.has_page(s, id)).collect();
        }
        if homes.len() > 1 {
            homes.retain(|s| self.has_list(s));
        }
        match homes.as_slice() {
            [] => Home::None,
            [one] => Home::At((*one).clone()),
            several => Home::Several(several.iter().map(|s| (*s).clone()).collect()),
        }
    }

    /// The live shift that claimed the folder `at` while it had no identity yet.
    fn claimant(&self, at: &str, shifts: &[String]) -> Home {
        let claim = self.abs(&under(at, SHIFT_ID_FILE));
        crate::record::records::field(&claim, crate::filing::archive::CLAIMED_FOR)
            .and_then(|name| {
                let live = [SHIFTS_FOLDER, LAYOUT_3_SHIFTS_FOLDER].map(|root| under(root, &name));
                shifts.iter().find(|s| live.contains(s)).cloned()
            })
            .map_or(Home::None, Home::At)
    }

    /// Every identity the shift in `shift` records as its own.
    fn ids_of(&self, shift: &str) -> Vec<String> {
        let mut ids: Vec<String> = self.recorded_id(shift).into_iter().collect();
        for runtime in RUNTIME_FOLDERS.map(|name| under(shift, name)) {
            let record = |key| Some(under(&runtime, &self.record_name(key)?));
            ids.extend(
                record("ended")
                    .and_then(|ended| crate::record::records::field(&self.abs(&ended), "shiftId"))
                    .and_then(|id| known(&id)),
            );
            ids.extend(record(POLICY).and_then(|policy| self.policy_id(&policy)));
        }
        ids
    }

    /// Whether the shift in `shift` keeps the morning page drawn when `id` ended.
    fn has_page(&self, shift: &str, id: &str) -> bool {
        let end = format!("-{id}.md");
        ls(&self.abs(&under(shift, "receipts")))
            .iter()
            .any(|page| page.starts_with("morning-") && page.ends_with(&end))
    }

    /// The moves of everything in `left` to the shift in `home`, and the folders they leave empty.
    /// `map` says where the moves planned before these take a path.
    fn give_back(
        &self,
        left: &Leftover,
        home: &str,
        map: &super::Moves,
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) {
        let to = Destination {
            folder: self.runtime_of(home, map),
            id: left.id.clone().unwrap_or_else(|| UNKNOWN_ID.to_owned()),
            own: left
                .id
                .as_ref()
                .is_none_or(|id| self.ids_of(home).contains(id)),
        };
        for record in &left.records {
            self.put(record, &to, map, moves, out);
        }
        for folder in &left.folders {
            moves.empty(place(folder, &carried(map, folder)), &to.folder);
        }
        moves.empty(Place::still(&left.at), &carried(map, home));
    }

    /// Where the runtime folder of the shift in `home` is once the moves of `map` are made.
    fn runtime_of(&self, home: &str, map: &super::Moves) -> String {
        RUNTIME_FOLDERS
            .iter()
            .map(|name| under(home, name))
            .find(|folder| is_plain_folder(&self.abs(folder)))
            .map_or_else(
                || under(&carried(map, home), RUNTIME_FOLDER),
                |folder| carried(map, &folder),
            )
    }

    /// The move of one record to a free name in `to`. The findings of the shift's own identity join
    /// the findings folder it has.
    fn put(
        &self,
        record: &str,
        to: &Destination,
        map: &super::Moves,
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) {
        let now = carried(map, record);
        let its = under(&to.folder, name_of(record));
        let findings = self.record_name(EVIDENCE).as_deref() == Some(name_of(record));
        let joins = to.own
            && findings
            && is_plain_folder(&self.abs(record))
            && self
                .held_at(&its, &its, true, moves)
                .is_some_and(|held| is_plain_folder(&self.abs(&held)));
        if !joins {
            let free = self.free_place(record, to, moves);
            moves.land(place(record, &now), &free, out);
            return;
        }
        let inside = Destination {
            folder: its.clone(),
            id: to.id.clone(),
            own: true,
        };
        for name in ls(&self.abs(record)) {
            self.put(&under(record, &name), &inside, map, moves, out);
        }
        moves.empty(place(record, &now), &its);
    }

    /// The path `record` takes in `to`: its plain name when it is of the shift's own identity and
    /// nothing holds that, else one that says which identity it is of, numbered when that is held
    /// too. A claim never takes the plain name: the shift has a claim of its own.
    fn free_place(&self, record: &str, to: &Destination, moves: &Moves) -> String {
        let file = is_plain_file(&self.abs(record));
        let name = name_of(record);
        let plain = name.replacen(&format!("-{}", to.id), "", 1);
        let first = under(&to.folder, &plain);
        if to.own && name != SHIFT_ID_FILE && !self.taken(&first, file, moves) {
            return first;
        }
        let by_id = with(&plain, &to.id);
        let mut free = under(&to.folder, &by_id);
        let mut n = 1;
        while self.taken(&free, file, moves) {
            n += 1;
            free = under(&to.folder, &with(&by_id, &n.to_string()));
        }
        free
    }

    /// Whether a record is at `path`, or is on its way there. An empty file gives way to another
    /// `file`, as an empty folder does to a folder.
    fn taken(&self, path: &str, file: bool, moves: &Moves) -> bool {
        self.held_at(path, path, !file, moves).is_some_and(|held| {
            let on_its_way = moves.list.iter().any(|(_, to)| to == path);
            on_its_way || !(file && is_empty_file(&self.abs(&held)))
        })
    }
}

/// Whether a move of `moves` puts another record into the folder `at`.
fn joined(at: &str, moves: &Moves) -> bool {
    moves
        .list
        .iter()
        .any(|(from, to)| inside_of(to, at).is_some() && inside_of(from, at).is_none())
}

fn place<'p>(disk: &'p str, now: &'p str) -> Place<'p> {
    Place { disk, now }
}

/// Whether `id` can be part of a file's name.
fn names_a_file(id: &str) -> bool {
    id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The file or folder name `name` with `-word` before its extension.
fn with(name: &str, word: &str) -> String {
    let path = Path::new(name);
    match (path.file_stem(), path.extension()) {
        (Some(stem), Some(extension)) => format!(
            "{}-{word}.{}",
            stem.to_string_lossy(),
            extension.to_string_lossy()
        ),
        _ => format!("{name}-{word}"),
    }
}
