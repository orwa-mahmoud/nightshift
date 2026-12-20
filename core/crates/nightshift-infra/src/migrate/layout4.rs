//! Layout 4, a whole folder at a time: every shift under `shifts/` with its `runtime/` and
//! `agents/` folders, every filed shift directly in its own archive folder, and every agent named
//! for its role.
//!
//! Each move is planned against the folders as they are on disk and written as the paths stand
//! when its turn comes, so the moves are made one after another, in the order they are listed.
//! A step whose work is already done finds nothing to move, so an apply cut short is finished by
//! the next one.

use nightshift_domain::layout::{
    is_per_shift, AGENTS_FOLDER, AGENT_RECORD, HISTORY_SUBJECTS_FOLDER, LAYOUT_3_AGENTS_FOLDER,
    LAYOUT_3_RUNTIME_FOLDER, LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, RUNTIME_FOLDER, SHIFTS_FOLDER,
    UNNAMED_SHIFT,
};
use nightshift_domain::shift_records::{archive_date, AgentRole};

use nightshift_domain::competition::{CANDIDATES_HEAD, SECTION, TITLE};

use crate::competition::{CANDIDATE, FILE, FOLDER, TOLD};
use crate::rules_loader::LAST_SHIFT;

use super::{entry, fs, is_plain_file, is_plain_folder, ls, under, Plan, Record};

/// The record that names a shift's identity, in a shift's folder and a filed one.
const SHIFT_ID_FILE: &str = ".shift-id";
/// The identity a shift filed before its id was known records.
const UNKNOWN_ID: &str = "unknown";

/// What layout 3 called a competition's record and its accounts, beside the item's receipt.
const OLD_RECORD: &str = "attempts.md";
const OLD_ACCOUNTS: &str = "attempts";
const OLD_ACCOUNT: &str = "attempt-";
/// What layout 3 called the last copy of a shift's own rules.
const OLD_SHIFT_RULES: &str = "last-rules-run.json";
/// What layout 3 called the record of an agent.
const OLD_AGENT_RECORD: &str = "helper";
/// What layout 3 called the note of the verdicts a shift was told about.
const OLD_TOLD: &str = "attempts-told";
/// The words that record and the receipt's section opened with.
const OLD_TITLE: &str = "# Attempts at ";
const OLD_HEAD: &str = "| Attempt | Worked by | Run | Branch | Commits | Ended | Its account |";
const OLD_SECTION: &str = "## Attempts";

/// The moves planned so far, in the order they are made, and the folders they leave empty.
#[derive(Default)]
pub(super) struct Moves {
    pub(super) list: Vec<(String, String)>,
    pub(super) emptied: Vec<String>,
}

impl Moves {
    pub(super) fn add(&mut self, from: String, to: String, out: &mut Vec<Record>) {
        out.push(Record::Move(from.clone(), to.clone()));
        self.list.push((from, to));
    }
}

/// One folder that moves, as it is on disk now and where it is once the moves are made.
#[derive(Clone, Copy)]
struct Place<'p> {
    disk: &'p str,
    now: &'p str,
}

impl Plan<'_> {
    /// The layout-4 moves of every shift, live and filed, and the record lines that follow them.
    pub(super) fn layout4(&self, out: &mut Vec<Record>) -> Moves {
        let mut moves = Moves::default();
        self.live_shifts(&mut moves, out);
        self.filed_shifts(&mut moves, out);
        for dir in std::mem::take(&mut moves.emptied) {
            out.push(Record::Prune(dir));
        }
        moves
    }

    /// Every folder under layout 3's `runs/`, moved to `shifts/`, and what each holds renamed.
    fn live_shifts(&self, moves: &mut Moves, out: &mut Vec<Record>) {
        let names = self.shift_names();
        let mut left = 0;
        for name in &names {
            let (old, new) = (
                format!("{LAYOUT_3_SHIFTS_FOLDER}/{name}"),
                format!("{SHIFTS_FOLDER}/{name}"),
            );
            if !is_plain_folder(&self.abs(&old)) {
                self.inside(
                    Place {
                        disk: &new,
                        now: &new,
                    },
                    moves,
                    out,
                );
                continue;
            }
            match self.folder_meets(&old, &new) {
                Meet::Free => {
                    moves.add(old.clone(), new.clone(), out);
                    self.inside(
                        Place {
                            disk: &old,
                            now: &new,
                        },
                        moves,
                        out,
                    );
                }
                Meet::Empty => {
                    out.push(Record::Leave(old.clone(), new.clone(), "empty".into()));
                    self.inside(
                        Place {
                            disk: &new,
                            now: &new,
                        },
                        moves,
                        out,
                    );
                    left += 1;
                }
                Meet::Taken => {
                    out.push(Record::Conflict(old, new, String::new()));
                    left += 1;
                }
            }
        }
        let root = self.abs(LAYOUT_3_SHIFTS_FOLDER);
        if is_plain_folder(&root) {
            for name in ls(&root).into_iter().filter(|n| !names.contains(n)) {
                left += 1;
                out.push(Record::Note(format!(
                    "{LAYOUT_3_SHIFTS_FOLDER}/{name} stays: it is not a shift's folder"
                )));
            }
            if left == 0 {
                moves.emptied.push(LAYOUT_3_SHIFTS_FOLDER.to_owned());
            }
        }
    }

    /// The shift folders under `runs/` and `shifts/`, the folder no shift is given included.
    fn shift_names(&self) -> Vec<String> {
        let mut names: Vec<String> = [LAYOUT_3_SHIFTS_FOLDER, SHIFTS_FOLDER]
            .iter()
            .flat_map(|root| {
                ls(&self.abs(root))
                    .into_iter()
                    .filter(|n| nightshift_domain::layout::shift_name_ok(n) || n == UNNAMED_SHIFT)
                    .filter(move |n| is_plain_folder(&self.abs(&format!("{root}/{n}"))))
            })
            .collect();
        names.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        names.dedup();
        names
    }

    /// How the folder `from` meets `to`: `to` is free, holds an empty `from`'s twin, or is taken.
    fn folder_meets(&self, from: &str, to: &str) -> Meet {
        let dst = self.abs(to);
        if !entry(&dst) && !self.parent_blocked(&dst) {
            return Meet::Free;
        }
        if is_plain_folder(&dst) && ls(&self.abs(from)).is_empty() {
            return Meet::Empty;
        }
        Meet::Taken
    }

    /// The runtime and agents folders inside one shift's folder, renamed, and each agent in it.
    fn inside(&self, shift: Place<'_>, moves: &mut Moves, out: &mut Vec<Record>) {
        if let Some(runtime) =
            self.sub(shift, (LAYOUT_3_RUNTIME_FOLDER, RUNTIME_FOLDER), moves, out)
        {
            let now = under(shift.now, RUNTIME_FOLDER);
            let place = Place {
                disk: &runtime,
                now: &now,
            };
            self.runtime_files(place, moves, out);
        }
        if let Some(agents) = self.sub(shift, (LAYOUT_3_AGENTS_FOLDER, AGENTS_FOLDER), moves, out) {
            let now = format!("{}/{AGENTS_FOLDER}", shift.now);
            self.agents(
                Place {
                    disk: &agents,
                    now: &now,
                },
                moves,
                out,
            );
        }
        self.competitions(shift, moves, out);
    }

    /// The records in the runtime folder `runtime` whose own names change.
    fn runtime_files(&self, runtime: Place<'_>, moves: &mut Moves, out: &mut Vec<Record>) {
        for names in [(OLD_TOLD, TOLD), (OLD_SHIFT_RULES, LAST_SHIFT)] {
            self.renamed_file(runtime, names, moves, out);
        }
    }

    /// The folder `old` inside `shift` renamed `new`: the folder on disk that holds what will be
    /// at `new`, or `None` when there is none or the two clash.
    fn sub(
        &self,
        shift: Place<'_>,
        (old, new): (&str, &str),
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) -> Option<String> {
        let (disk_old, disk_new) = (under(shift.disk, old), under(shift.disk, new));
        let (now_old, now_new) = (under(shift.now, old), under(shift.now, new));
        if !is_plain_folder(&self.abs(&disk_old)) {
            return is_plain_folder(&self.abs(&disk_new)).then_some(disk_new);
        }
        match self.folder_meets(&disk_old, &disk_new) {
            Meet::Free => {
                moves.add(now_old, now_new, out);
                Some(disk_old)
            }
            Meet::Empty => {
                out.push(Record::Leave(now_old, now_new, "empty".into()));
                Some(disk_new)
            }
            Meet::Taken => {
                out.push(Record::Conflict(now_old, now_new, String::new()));
                None
            }
        }
    }

    /// Each agent folder in `agents`, named for its role, with its runtime folder renamed and its
    /// record's role written in the current words.
    fn agents(&self, agents: Place<'_>, moves: &mut Moves, out: &mut Vec<Record>) {
        for name in ls(&self.abs(agents.disk)) {
            let disk = under(agents.disk, &name);
            if !is_plain_folder(&self.abs(&disk)) {
                continue;
            }
            let Some((role, item)) = name.split_once('-') else {
                continue;
            };
            let Some(word) = current_role(role) else {
                continue;
            };
            if !nightshift_domain::punch::is_item_id(item) {
                continue;
            }
            let renamed = format!("{word}-{item}");
            let now = under(agents.now, &renamed);
            if renamed != name {
                if entry(&self.abs(&under(agents.disk, &renamed))) {
                    out.push(Record::Conflict(
                        under(agents.now, &name),
                        now,
                        String::new(),
                    ));
                    continue;
                }
                moves.add(under(agents.now, &name), now.clone(), out);
            }
            let agent = Place {
                disk: &disk,
                now: &now,
            };
            if let Some(runtime) =
                self.sub(agent, (LAYOUT_3_RUNTIME_FOLDER, RUNTIME_FOLDER), moves, out)
            {
                let records = Place {
                    disk: &runtime,
                    now: &under(&now, RUNTIME_FOLDER),
                };
                self.runtime_files(records, moves, out);
                self.agent_record(&runtime, &now, moves, out);
            }
        }
    }

    /// The agent record in the runtime folder `runtime` under its current name, with its `role=`
    /// line in the current words.
    fn agent_record(
        &self,
        runtime: &str,
        agent_now: &str,
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) {
        let Some(name) = self.record_name(AGENT_RECORD) else {
            return;
        };
        let place = Place {
            disk: runtime,
            now: &under(agent_now, RUNTIME_FOLDER),
        };
        let Some(disk) = self.renamed_file(place, (OLD_AGENT_RECORD, &name), moves, out) else {
            return;
        };
        let text = fs::read_to_string(self.abs(&disk)).unwrap_or_default();
        for line in text.lines() {
            let Some(role) = line.strip_prefix("role=") else {
                continue;
            };
            if let Some(word) = current_role(role).filter(|w| w != role) {
                out.push(Record::Line(
                    format!("{agent_now}/{RUNTIME_FOLDER}/{name}"),
                    line.to_owned(),
                    format!("role={word}"),
                ));
            }
        }
    }

    /// The name of a per-shift runtime record `key` inside the runtime folder.
    fn record_name(&self, key: &str) -> Option<String> {
        let path = self.site.table().path_at(LAYOUT_VERSION, key)?;
        let tail = nightshift_domain::layout::shift_tail(path)?;
        tail.strip_prefix(&format!("{RUNTIME_FOLDER}/"))
            .map(str::to_owned)
    }

    /// Each item's competition in the shift's receipts under its current names: the record and the
    /// folder of accounts beside the receipt, the receipt's own section, the record's title and
    /// table, and each candidate's Builder. The number, the branch and every verdict stay as they
    /// are.
    fn competitions(&self, shift: Place<'_>, moves: &mut Moves, out: &mut Vec<Record>) {
        let (disk, now) = (under(shift.disk, "receipts"), under(shift.now, "receipts"));
        for base in ls(&self.abs(&disk)) {
            let item = Place {
                disk: &under(&disk, &base),
                now: &under(&now, &base),
            };
            let Some(record) = self.renamed_file(item, (OLD_RECORD, FILE), moves, out) else {
                continue;
            };
            self.accounts(item, moves, out);
            self.lines(&record, &under(item.now, FILE), &record_line, out);
            let receipt = format!("{base}.md");
            self.lines(
                &under(&disk, &receipt),
                &under(&now, &receipt),
                &|line| (line.trim_end() == OLD_SECTION).then(|| SECTION.to_owned()),
                out,
            );
        }
    }

    /// The file `old` inside `at` renamed `new`: the file on disk that holds what will be at
    /// `new`, or `None` when there is none or both are there.
    fn renamed_file(
        &self,
        at: Place<'_>,
        (old, new): (&str, &str),
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) -> Option<String> {
        let (disk_old, disk_new) = (under(at.disk, old), under(at.disk, new));
        if !is_plain_file(&self.abs(&disk_old)) {
            return is_plain_file(&self.abs(&disk_new)).then_some(disk_new);
        }
        let (now_old, now_new) = (under(at.now, old), under(at.now, new));
        if entry(&self.abs(&disk_new)) {
            out.push(Record::Conflict(now_old, now_new, String::new()));
            return None;
        }
        moves.add(now_old, now_new, out);
        Some(disk_old)
    }

    /// The folder of the candidates' own accounts in `item`'s receipt folder, and each account in
    /// it, renamed.
    fn accounts(&self, item: Place<'_>, moves: &mut Moves, out: &mut Vec<Record>) {
        let Some(folder) = self.sub(item, (OLD_ACCOUNTS, FOLDER), moves, out) else {
            return;
        };
        let now = under(item.now, FOLDER);
        let place = Place {
            disk: &folder,
            now: &now,
        };
        for name in ls(&self.abs(&folder)) {
            if let Some(current) = account_file(&name) {
                self.renamed_file(place, (&name, &current), moves, out);
            }
        }
    }

    /// A `line` record for each line of the file `disk`, at `now` once the moves are made, that
    /// `current` writes differently.
    fn lines(
        &self,
        disk: &str,
        now: &str,
        current: &dyn Fn(&str) -> Option<String>,
        out: &mut Vec<Record>,
    ) {
        let file = self.abs(disk);
        if !is_plain_file(&file) {
            return;
        }
        let text = fs::read_to_string(&file).unwrap_or_default();
        for line in text.lines() {
            if let Some(line_now) = current(line) {
                out.push(Record::Line(now.to_owned(), line.to_owned(), line_now));
            }
        }
    }

    /// Every filed shift: a group folder that holds `runs/<name>/` flattened into the shift's
    /// own folder, and the runtime and agents of every folder that is already one shift's.
    fn filed_shifts(&self, moves: &mut Moves, out: &mut Vec<Record>) {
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
                self.filed_group(&root, &group, &mut claimed, moves, out);
            } else if self.holds_a_shift(&at) {
                self.inside(
                    Place {
                        disk: &at,
                        now: &at,
                    },
                    moves,
                    out,
                );
            }
        }
    }

    /// Whether the folder at `rel` is one shift's: it names the shift's identity or holds its list.
    fn holds_a_shift(&self, rel: &str) -> bool {
        is_plain_file(&self.abs(&under(rel, SHIFT_ID_FILE)))
            || is_plain_file(&self.abs(&under(rel, "punch-list.md")))
    }

    /// One group folder of the archive, `<root>/<group>/runs/<name>/`, flattened into the folder
    /// the archive layout gives that shift: in place when the group's name is that folder, else
    /// a folder of its own, with the group's own records moved in beside the shift's. A group
    /// that holds several shifts, or records whose names clash with the shift's, stays as it is.
    fn filed_group(
        &self,
        root: &str,
        group: &str,
        claimed: &mut Vec<(String, String)>,
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) {
        let at = under(root, group);
        let runs = under(&at, LAYOUT_3_SHIFTS_FOLDER);
        let inner = ls(&self.abs(&runs));
        let [name] = inner.as_slice() else {
            out.push(Record::Note(format!(
                "{at} stays as filed: {runs} holds {} entries, so its records belong to no single shift's folder",
                inner.len()
            )));
            return;
        };
        let shift = under(&runs, name);
        if !is_plain_folder(&self.abs(&shift)) {
            out.push(Record::Note(format!(
                "{at} stays as filed: {shift} is not a shift's folder"
            )));
            return;
        }
        let own: Vec<String> = ls(&self.abs(&at))
            .into_iter()
            .filter(|e| e != LAYOUT_3_SHIFTS_FOLDER)
            .collect();
        let held = ls(&self.abs(&shift));
        if let Some(why) = self.clash(&at, &shift, &own, &held) {
            out.push(Record::Note(format!("{at} stays as filed: {why}")));
            return;
        }
        let id = self.filed_id(&at, &shift);
        let base = self.filed_base(group, &id, &shift);
        let in_place = group == base
            || group
                .strip_prefix(&format!("{base}-shift-"))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if in_place {
            claimed.push((group.to_owned(), id));
            self.flatten_in_place(&at, &shift, &held, moves, out);
            return;
        }
        let dest = match self.free_folder(root, &base, &id, claimed) {
            Ok(d) => d,
            Err(why) => {
                out.push(Record::Note(format!("{at} stays as filed: {why}")));
                return;
            }
        };
        claimed.push((dest.clone(), id));
        let now = under(root, &dest);
        moves.add(shift.clone(), now.clone(), out);
        for e in &own {
            if e == SHIFT_ID_FILE && held.contains(e) {
                out.push(Record::Leave(under(&at, e), under(&now, e), "same".into()));
                continue;
            }
            moves.add(under(&at, e), under(&now, e), out);
        }
        moves.emptied.push(runs);
        if !own.iter().any(|e| e == SHIFT_ID_FILE && held.contains(e)) {
            moves.emptied.push(at.clone());
        }
        self.inside(
            Place {
                disk: &shift,
                now: &now,
            },
            moves,
            out,
        );
    }

    /// Why the group's own entries `own` and the shift's `held` cannot share one folder: a name
    /// both hold, other than an identity they record alike.
    fn clash(&self, at: &str, shift: &str, own: &[String], held: &[String]) -> Option<String> {
        for e in own.iter().filter(|e| held.contains(e)) {
            let (a, b) = (self.abs(&under(at, e)), self.abs(&under(shift, e)));
            let same =
                is_plain_file(&a) && is_plain_file(&b) && fs::read(&a).ok() == fs::read(&b).ok();
            if !(e == SHIFT_ID_FILE && same) {
                return Some(format!(
                    "{} and {} are both there and differ - keep one by hand, then run this again",
                    under(at, e),
                    under(shift, e)
                ));
            }
        }
        let renamed =
            |old: &str, new: &str| held.iter().any(|h| h == old) && held.iter().any(|h| h == new);
        if renamed(LAYOUT_3_RUNTIME_FOLDER, RUNTIME_FOLDER)
            || renamed(LAYOUT_3_AGENTS_FOLDER, AGENTS_FOLDER)
        {
            return Some(format!(
                "{shift} holds both an earlier layout's folder and the current one"
            ));
        }
        None
    }

    /// A filed shift's identity: the group's record, else the shift folder's own.
    fn filed_id(&self, at: &str, shift: &str) -> String {
        [at, shift]
            .iter()
            .filter_map(|d| crate::archive::shift_id_of(&self.abs(d)))
            .map(|id| id.trim().to_owned())
            .find(|id| !id.is_empty() && id != UNKNOWN_ID)
            .unwrap_or_else(|| UNKNOWN_ID.to_owned())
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
        if crate::archive::site_shares(self.site, "summaries") {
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

    /// The shift at `shift` moved up into its group folder `at`, entry by entry, its runtime and
    /// agents folders renamed on the way.
    fn flatten_in_place(
        &self,
        at: &str,
        shift: &str,
        held: &[String],
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) {
        let mut kept = false;
        let mut agents = None;
        for e in held {
            let target = match e.as_str() {
                LAYOUT_3_RUNTIME_FOLDER => RUNTIME_FOLDER,
                LAYOUT_3_AGENTS_FOLDER => AGENTS_FOLDER,
                other => other,
            };
            let (from, to) = (under(shift, e), under(at, target));
            if e == SHIFT_ID_FILE && entry(&self.abs(&to)) {
                out.push(Record::Leave(from, to, "same".into()));
                kept = true;
                continue;
            }
            if target == AGENTS_FOLDER {
                agents = Some(from.clone());
            }
            moves.add(from.clone(), to.clone(), out);
            if target == RUNTIME_FOLDER {
                let runtime = Place {
                    disk: &from,
                    now: &to,
                };
                self.runtime_files(runtime, moves, out);
            }
        }
        if !kept {
            moves.emptied.push(shift.to_owned());
            moves.emptied.push(under(at, LAYOUT_3_SHIFTS_FOLDER));
        }
        if let Some(disk) = agents {
            let now = under(at, AGENTS_FOLDER);
            self.agents(
                Place {
                    disk: &disk,
                    now: &now,
                },
                moves,
                out,
            );
        }
        self.competitions(
            Place {
                disk: shift,
                now: at,
            },
            moves,
            out,
        );
    }

    /// The Git ignore lines of the state folder that name a layout-3 path, each written for the
    /// path it names now.
    pub(super) fn ignore_lines(&self, out: &mut Vec<Record>) {
        let Some(file) = self.cur("gitignore") else {
            return;
        };
        if !is_plain_file(&self.abs(&file)) {
            return;
        }
        let text = fs::read_to_string(self.abs(&file)).unwrap_or_default();
        let archive = self.archive_root();
        let plans = self.cur("plans").unwrap_or_default();
        let staged: Vec<String> = self
            .paths("plans")
            .into_iter()
            .filter(|p| !p.is_empty() && *p != plans)
            .collect();
        let have: Vec<&str> = text.lines().collect();
        let mut now_have: Vec<String> = Vec::new();
        for line in &have {
            let now = ignore_now(line, &archive)
                .or_else(|| moved_folder_line(line, &staged, &plans))
                .filter(|n| n != line);
            match now {
                Some(now) if !have.contains(&now.as_str()) => {
                    out.push(Record::Line(file.clone(), (*line).to_owned(), now.clone()));
                    now_have.push(now);
                }
                _ => now_have.push((*line).to_owned()),
            }
        }
        for line in self.shared_plan_lines(&have, &now_have) {
            out.push(Record::Ignore(file.clone(), line));
        }
    }

    /// The lines a shared state folder needs so the plan files a shift took with it stay shared:
    /// a site that shared the staged plan records and each shift's punch list shares the record,
    /// identity, discussion and decision threads now inside each shift's folder.
    fn shared_plan_lines(&self, was: &[&str], now: &[String]) -> Vec<String> {
        let line_of = |key: &str| {
            let path = self.site.table().path_at(LAYOUT_VERSION, key)?;
            let dir = self
                .site
                .table()
                .rows()
                .iter()
                .any(|r| r.key == key && r.kind == nightshift_domain::layout::RowKind::Dir);
            Some(format!("!/{path}{}", if dir { "/" } else { "" }))
        };
        let shared = |key: &str| line_of(key).is_some_and(|l| now.contains(&l));
        let records = self
            .site
            .table()
            .path_at(LAYOUT_VERSION, "plan-records")
            .is_some_and(|r| was.contains(&format!("!/{r}/").as_str()));
        if !records || !shared("punch-list") {
            return Vec::new();
        }
        [
            "shift-identity",
            "shift-plan-record",
            "shift-discussion",
            "shift-threads",
        ]
        .iter()
        .filter_map(|k| line_of(k))
        .filter(|l| !now.contains(l))
        .collect()
    }
}

/// Whether the state-relative path `rel` climbs out of the state folder.
pub(super) fn outside(rel: &str) -> bool {
    nightshift_domain::path_text::is_absolute(rel)
        || rel == ".."
        || rel.starts_with("../")
        || rel.contains("/../")
}

/// How a folder meets the place it moves to.
enum Meet {
    Free,
    Empty,
    Taken,
}

/// The current word for an agent role a folder or record names, in either layout.
fn current_role(word: &str) -> Option<String> {
    AgentRole::from_word(word)
        .or_else(|| AgentRole::from_layout_3(word))
        .map(AgentRole::word)
}

/// The current name of a candidate's own account, `candidate-<n>.md`, for the name layout 3 gave
/// it.
fn account_file(name: &str) -> Option<String> {
    let number = name.strip_prefix(OLD_ACCOUNT)?.strip_suffix(".md")?;
    nightshift_domain::layout::agent_number_ok(number).then(|| format!("{CANDIDATE}{number}.md"))
}

/// A line of a competition record in the current words; `None` for one that already is, and for
/// every other line.
fn record_line(line: &str) -> Option<String> {
    if line == OLD_HEAD {
        return Some(CANDIDATES_HEAD.to_owned());
    }
    line.strip_prefix(OLD_TITLE)
        .map(|item| format!("{TITLE}{item}"))
        .or_else(|| candidate_row(line))
}

/// A row of a competition record that names a candidate's Builder or its account in the words of
/// layout 3, with them in the current ones; `None` for any other line.
fn candidate_row(line: &str) -> Option<String> {
    let mut cells: Vec<String> = line.split('|').map(str::to_owned).collect();
    // `| n | built by | agent | branch | commits | ended | account |`
    cells.get(1)?.trim().parse::<u32>().ok()?;
    let agent = cells.get(3)?.trim().to_owned();
    if let Some(current) = builder_name(&agent) {
        cells[3] = cells[3].replacen(&agent, &current, 1);
    }
    let account = cells.get(7)?.trim().to_owned();
    if let Some(current) = account
        .strip_prefix(&format!("{OLD_ACCOUNTS}/"))
        .and_then(account_file)
    {
        cells[7] = cells[7].replacen(&account, &under(FOLDER, &current), 1);
    }
    let row = cells.join("|");
    (row != line).then_some(row)
}

/// The current name of the agent layout 3 named `name`; `None` when it already is one.
fn builder_name(name: &str) -> Option<String> {
    let (rest, item) = name.rsplit_once('-')?;
    let (shift, role) = rest.rsplit_once('-')?;
    let word = AgentRole::from_layout_3(role)?.word();
    (word != role && nightshift_domain::punch::is_item_id(item))
        .then(|| format!("{shift}-{word}-{item}"))
}

/// A Git ignore line that names a layout-3 path, written for the path it names in layout 4:
/// `runs/` is `shifts/`, a `run/` folder is `runtime/`, `helpers/` is `agents/`, and a filed
/// shift's `<group>/runs/<name>/` is its own folder under the archive root `archive`.
fn ignore_now(line: &str, archive: &str) -> Option<String> {
    let (neg, body) = line.strip_prefix('!').map_or(("", line), |b| ("!", b));
    let (lead, body) = body.strip_prefix('/').map_or(("", body), |b| ("/", b));
    if body.is_empty() || body.starts_with('#') {
        return None;
    }
    let mut segs: Vec<String> = body.split('/').map(str::to_owned).collect();
    let shift_root = |segs: &mut Vec<String>| -> Option<usize> {
        if segs.first().map(String::as_str) == Some(LAYOUT_3_SHIFTS_FOLDER) {
            SHIFTS_FOLDER.clone_into(&mut segs[0]);
            return Some(2);
        }
        if segs.first().map(String::as_str) == Some(LAYOUT_3_RUNTIME_FOLDER) {
            RUNTIME_FOLDER.clone_into(&mut segs[0]);
            return None;
        }
        let arch: Vec<&str> = archive.split('/').filter(|s| !s.is_empty()).collect();
        if arch.is_empty() || segs.len() <= arch.len() + 1 || segs[..arch.len()] != arch[..] {
            return None;
        }
        let group = arch.len() + 1;
        if segs.get(group).map(String::as_str) == Some(LAYOUT_3_SHIFTS_FOLDER)
            && segs.len() > group + 1
        {
            segs.drain(group..group + 2);
        }
        Some(group)
    };
    if let Some(at) = shift_root(&mut segs) {
        rename_inside(&mut segs, at);
    }
    let now = format!("{neg}{lead}{}", segs.join("/"));
    (now != line).then_some(now)
}

/// A Git ignore line that names a folder an earlier layout kept, one of `old`, written for the
/// folder `now` that holds it in layout 4.
fn moved_folder_line(line: &str, old: &[String], now: &str) -> Option<String> {
    let (neg, body) = line.strip_prefix('!').map_or(("", line), |b| ("!", b));
    let (lead, body) = body.strip_prefix('/').map_or(("", body), |b| ("/", b));
    let (path, slash) = body.strip_suffix('/').map_or((body, ""), |p| (p, "/"));
    old.iter()
        .any(|o| o == path)
        .then(|| format!("{neg}{lead}{now}{slash}"))
}

/// The runtime and agents folders at `at` of a path's segments, renamed, and the runtime folder
/// inside an agent's folder below them.
fn rename_inside(segs: &mut [String], at: usize) {
    let Some(seg) = segs.get_mut(at) else { return };
    if seg == LAYOUT_3_RUNTIME_FOLDER {
        RUNTIME_FOLDER.clone_into(seg);
    } else if seg == LAYOUT_3_AGENTS_FOLDER {
        AGENTS_FOLDER.clone_into(seg);
        if let Some(inner) = segs.get_mut(at + 2) {
            if inner == LAYOUT_3_RUNTIME_FOLDER {
                RUNTIME_FOLDER.clone_into(inner);
            }
        }
    }
}

/// Whether a layout row's earlier path is one the layout-4 step moves a whole folder at a time:
/// the layout-3 shifts folder and every path inside one shift's folder.
pub(super) fn moved_whole(path: &str) -> bool {
    path == LAYOUT_3_SHIFTS_FOLDER || is_per_shift(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ignore_line_follows_each_folder_it_names() {
        let cases = [
            ("/run/", Some("/runtime/")),
            ("/runs/*/run/", Some("/shifts/*/runtime/")),
            ("/runs/*/receipts/*.log", Some("/shifts/*/receipts/*.log")),
            ("!/runs/", Some("!/shifts/")),
            (
                "/runs/*/helpers/*/run/",
                Some("/shifts/*/agents/*/runtime/"),
            ),
            ("/archive/*/runs/*/run/", Some("/archive/*/runtime/")),
            ("/archive/*/runs/*/helpers/", Some("/archive/*/agents/")),
            ("/archive/*/run/", Some("/archive/*/runtime/")),
            ("**/receipts/size01/", None),
            ("/receipts/*.log", None),
            ("work/", None),
            ("# a comment about runs/", None),
        ];
        for (line, want) in cases {
            assert_eq!(ignore_now(line, "archive").as_deref(), want, "{line}");
        }
    }

    #[test]
    fn a_candidate_row_names_its_builder_and_keeps_its_branch() {
        let row = "| 2 | codex | night-attempt2-aa11 | night-attempt2-aa11 | 1 | ended | attempts/attempt-2.md |";
        assert_eq!(
            candidate_row(row).as_deref(),
            Some("| 2 | codex | night-builder2-aa11 | night-attempt2-aa11 | 1 | ended | candidates/candidate-2.md |")
        );
        assert_eq!(candidate_row("| Attempt | Worked by | Run |"), None);
        assert_eq!(
            candidate_row("| 1 | claude | night-builder1-aa11 | b | 1 | ended | — |"),
            None
        );
    }

    #[test]
    fn a_layout_3_role_is_named_in_the_current_words() {
        assert_eq!(current_role("helper").as_deref(), Some("builder"));
        assert_eq!(current_role("attempt3").as_deref(), Some("builder3"));
        assert_eq!(current_role("review").as_deref(), Some("review"));
        assert_eq!(current_role("judge2").as_deref(), Some("judge2"));
        assert_eq!(current_role("builder").as_deref(), Some("builder"));
        assert_eq!(current_role("attempt0"), None);
        assert_eq!(current_role("notes"), None);
    }
}
