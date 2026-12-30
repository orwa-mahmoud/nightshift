//! Layout 4, a whole folder at a time: every shift under `shifts/` with its `runtime/` and
//! `agents/` folders, every filed shift directly in its own archive folder, and every agent named
//! for its role.
//!
//! Each move is planned against the folders as they are on disk and written as the paths stand
//! when its turn comes, so the moves are made one after another, in the order they are listed.
//! A folder already at its place finds nothing to move.

use crate::system::fs;

use nightshift_domain::competition::{CANDIDATES_HEAD, SECTION, TITLE};
use nightshift_domain::layout::{
    is_per_shift, AGENTS_FOLDER, AGENT_RECORD, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER,
    LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, RUNTIME_FOLDER, SHIFTS_FOLDER, UNNAMED_SHIFT,
};
use nightshift_domain::migrate::Record;
use nightshift_domain::shift_records::AgentRole;

use super::moves::inside_of;
use super::steps::same_file;
use super::{entry, ls, Plan};
use crate::crew::competition::{CANDIDATE, FILE, FOLDER, TOLD};
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::rules::rules_loader::LAST_SHIFT;
use nightshift_domain::path_text::under;

/// The record that names a shift's identity, in a shift's folder and a filed one.
pub(super) const SHIFT_ID_FILE: &str = ".shift-id";
/// In place of a path inside a shift's folder: a folder whose entries keep their names.
pub(super) const AS_NAMED: &str = ".";
/// The files a desktop system leaves in a folder a person opens.
const LITTER: [&str; 4] = [".DS_Store", ".localized", "Thumbs.db", "desktop.ini"];

/// Whether `name` is a file a desktop system left, and no record of anyone's.
pub(super) fn is_litter(name: &str) -> bool {
    LITTER.contains(&name) || name.starts_with("._")
}

/// What layout 3 called a competition's record and its accounts, beside the item's receipt.
pub(super) const OLD_RECORD: &str = "attempts.md";
pub(super) const OLD_ACCOUNTS: &str = "attempts";
const OLD_ACCOUNT: &str = "attempt-";
/// What layout 3 called the note of the verdicts a shift was told about.
const OLD_TOLD: &str = "attempts-told";
/// What layout 3 called the last copy of a shift's own rules.
pub(super) const OLD_SHIFT_RULES: &str = "last-rules-run.json";
/// What layout 3 called the record of an agent.
const OLD_AGENT_RECORD: &str = "helper";
/// The words that record and the receipt's section opened with.
const OLD_TITLE: &str = "# Attempts at ";
const OLD_HEAD: &str = "| Attempt | Worked by | Run | Branch | Commits | Ended | Its account |";
const OLD_SECTION: &str = "## Attempts";

/// The moves planned so far, in the order they are made, and the folders they leave empty.
#[derive(Default)]
pub(super) struct Moves {
    pub(super) list: Vec<(String, String)>,
    pub(super) emptied: Vec<String>,
    /// The place each emptied folder's records went to, for a link to the folder itself.
    pub(super) renamed: Vec<(String, String)>,
    /// The archive's group folders that stay as filed.
    pub(super) kept: Vec<String>,
    /// Each thing a shift's move places, `(where it is on disk, where it ends)`.
    landed: Vec<(String, String)>,
}

impl Moves {
    pub(super) fn add(&mut self, from: String, to: String, out: &mut Vec<Record>) {
        out.push(Record::Move(from.clone(), to.clone()));
        self.list.push((from, to));
    }

    /// Move `from`, the place it has when its turn comes, to `to`.
    pub(super) fn land(&mut self, from: Place<'_>, to: &str, out: &mut Vec<Record>) {
        self.add(from.now.to_owned(), to.to_owned(), out);
        self.landed.push((from.disk.to_owned(), to.to_owned()));
    }

    /// A `prune` record for each folder the moves leave empty.
    pub(super) fn prunes(&mut self, out: &mut Vec<Record>) {
        out.extend(
            std::mem::take(&mut self.emptied)
                .into_iter()
                .map(Record::Prune),
        );
    }

    /// The folder `from` is left empty, its records now in `to`.
    pub(super) fn empty(&mut self, from: Place<'_>, to: &str) {
        self.emptied.push(from.now.to_owned());
        self.renamed.push((from.disk.to_owned(), to.to_owned()));
    }
}

/// One folder that moves, as it is on disk now and where it is once the moves are made.
#[derive(Clone, Copy)]
pub(super) struct Place<'p> {
    pub(super) disk: &'p str,
    pub(super) now: &'p str,
}

impl<'p> Place<'p> {
    /// A folder no move has taken yet.
    pub(super) fn still(at: &'p str) -> Self {
        Self { disk: at, now: at }
    }
}

/// Keep a record's earlier place and its present one, once.
fn remember(moves: &mut Moves, pair: (String, String)) {
    if !moves.renamed.contains(&pair) {
        moves.renamed.push(pair);
    }
}

impl Plan<'_> {
    /// The layout-4 moves of every shift, live and filed, and the record lines that follow them.
    pub(super) fn layout4(&self, out: &mut Vec<Record>) -> Moves {
        let mut moves = Moves::default();
        self.live_shifts(&mut moves, out);
        self.filed_shifts(&mut moves, out);
        moves.prunes(out);
        moves
    }

    /// Every folder under layout 3's `runs/`, moved to `shifts/`, and what each holds renamed.
    fn live_shifts(&self, moves: &mut Moves, out: &mut Vec<Record>) {
        let names = self.shift_names();
        let mut whole = true;
        for name in &names {
            let (old, new) = (
                under(LAYOUT_3_SHIFTS_FOLDER, name),
                under(SHIFTS_FOLDER, name),
            );
            if is_plain_folder(&self.abs(&old)) {
                whole &= self.live_shift(&old, &new, moves, out);
            } else {
                self.renames(Place::still(&new), moves, out);
            }
        }
        let root = LAYOUT_3_SHIFTS_FOLDER;
        if !is_plain_folder(&self.abs(root)) {
            return;
        }
        let (litter, strays): (Vec<String>, Vec<String>) = ls(&self.abs(root))
            .into_iter()
            .filter(|n| !names.contains(n))
            .partition(|n| is_litter(n) && is_plain_file(&self.abs(&under(root, n))));
        self.settle(
            (Place::still(root), Place::still(SHIFTS_FOLDER)),
            "",
            &litter,
            moves,
            out,
        );
        for name in &strays {
            out.push(Record::Note(format!(
                "{root}/{name} stays: it is not a shift's folder"
            )));
        }
        if whole && strays.is_empty() {
            moves.empty(Place::still(root), SHIFTS_FOLDER);
        }
    }

    /// The shift in `old` moved to `new`, or joined to the records of the same shift that are
    /// there already, as they are in a clone that pulled them; whether all of it moves.
    fn live_shift(&self, old: &str, new: &str, moves: &mut Moves, out: &mut Vec<Record>) -> bool {
        let (from, at) = (self.abs(old), self.abs(new));
        if self.parent_blocked(&at) || (entry(&at) && !is_plain_folder(&at)) {
            out.push(Record::Conflict(
                old.to_owned(),
                new.to_owned(),
                String::new(),
            ));
            return false;
        }
        let there = entry(&at) && !ls(&at).is_empty();
        let home = if there {
            let (id, its) = (self.identity(old), self.identity(new));
            if let (Some(id), Some(its)) = (id, its) {
                if id != its {
                    out.push(Record::Unplaced(format!(
                        "{old} stays: {new} is another shift ({its}, not {id})"
                    )));
                    return false;
                }
            }
            new.to_owned()
        } else if let Some(filed) = self.filed_since(old) {
            filed
        } else {
            moves.land(Place::still(old), new, out);
            let place = Place {
                disk: old,
                now: new,
            };
            self.renames(place, moves, out);
            return true;
        };
        let names = ls(&from);
        let places = (Place::still(old), Place::still(home.as_str()));
        let whole = self.settle(places, "", &names, moves, out);
        if whole {
            moves.empty(Place::still(old), &home);
            self.earlier_names(old, &home, moves);
        }
        whole
    }

    /// The places `home`, the folder a shift's halves meet in, had under layout 3's names in `old`,
    /// for a link written before the other half moved.
    pub(super) fn earlier_names(&self, old: &str, home: &str, moves: &mut Moves) {
        let mut folders = vec![(String::new(), String::new())];
        while let Some((was, now)) = folders.pop() {
            for name in ls(&self.abs(&under(home, &now))) {
                let inside = under(&now, &name);
                let path = self.abs(&under(home, &inside));
                let folder = is_plain_folder(&path);
                let earlier = earlier_name(&now, &name, folder);
                let before = under(&was, earlier.as_deref().unwrap_or(&name));
                if earlier.is_some() {
                    let pair = (under(old, &before), under(home, &inside));
                    remember(moves, pair);
                }
                let named = now.is_empty() || now == AGENTS_FOLDER || now == "receipts";
                if folder && (named || is_item_folder(&now)) {
                    folders.push((before, inside));
                }
            }
        }
    }

    /// The shift folders under `runs/` and `shifts/`, the folder no shift is given included.
    pub(super) fn shift_names(&self) -> Vec<String> {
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

    /// What the shift's folder `shift` holds under an earlier layout's names, in its place under
    /// the current ones.
    pub(super) fn renames(&self, shift: Place<'_>, moves: &mut Moves, out: &mut Vec<Record>) {
        let names = ls(&self.abs(shift.disk));
        self.settle((shift, shift), "", &names, moves, out);
    }

    /// The entries `names` of the folder `from`, each in its place in the folder `to` under its
    /// current name; whether all of them move. `rel` is the folder inside the shift's own. What
    /// finds its place free moves whole, two folders are joined entry by entry, and a file whose
    /// place holds another stays and is named.
    pub(super) fn settle(
        &self,
        (from, to): (Place<'_>, Place<'_>),
        rel: &str,
        names: &[String],
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) -> bool {
        let competes = is_item_folder(rel)
            && [(from.disk, OLD_RECORD), (from.disk, FILE), (to.disk, FILE)]
                .iter()
                .any(|(dir, name)| is_plain_file(&self.abs(&under(dir, name))));
        let mut whole = true;
        for name in names {
            let disk = under(from.disk, name);
            let folder = is_plain_folder(&self.abs(&disk));
            let current = current_name(rel, name, folder, competes);
            let inside = under(rel, &current);
            let now = under(from.now, name);
            let src = Place {
                disk: &disk,
                now: &now,
            };
            let (to_disk, to_now) = (under(to.disk, &current), under(to.now, &current));
            let walked = folder && !crate::checkout::git::holds_repository(&self.abs(&disk));
            if now == to_now {
                whole = false;
                self.follow(src, &inside, walked, moves, out);
                continue;
            }
            let there = self.held_at(&to_disk, &to_now, folder, moves);
            match there {
                None => {
                    moves.land(src, &to_now, out);
                    let place = Place {
                        disk: &disk,
                        now: &to_now,
                    };
                    self.follow(place, &inside, walked, moves, out);
                }
                Some(held) if walked && is_plain_folder(&self.abs(&held)) => {
                    let dst = Place {
                        disk: &held,
                        now: &to_now,
                    };
                    if self.settle((src, dst), &inside, &ls(&self.abs(&disk)), moves, out) {
                        moves.empty(src, &to_now);
                    } else {
                        whole = false;
                    }
                }
                Some(held) if self.repeats(name, &disk, &held) => {
                    let free = self.free_name(to, &current, moves);
                    moves.land(src, &under(to.now, &free), out);
                }
                Some(held) => {
                    whole = false;
                    out.push(self.unmoved(&disk, &held, now, to_now));
                }
            }
        }
        whole
    }

    /// Whether `name` is a file more than one of which a folder may hold under numbered names: one
    /// the system left, or a second copy of the shift's identity.
    fn repeats(&self, name: &str, disk: &str, held: &str) -> bool {
        (is_litter(name) && is_plain_file(&self.abs(disk)))
            || (name == SHIFT_ID_FILE && same_file(&self.abs(disk), &self.abs(held)))
    }

    /// Where on disk the thing is that will be at `now` once the moves planned so far are made:
    /// at `disk` already, or on its way. A folder with nothing in it gives way to another `folder`.
    pub(super) fn held_at(
        &self,
        disk: &str,
        now: &str,
        folder: bool,
        moves: &Moves,
    ) -> Option<String> {
        let holds = |rel: &str| {
            let path = self.abs(rel);
            entry(&path) && !(folder && is_plain_folder(&path) && ls(&path).is_empty())
        };
        if holds(disk) {
            return Some(disk.to_owned());
        }
        moves
            .landed
            .iter()
            .filter_map(|(d, n)| inside_of(now, n).map(|rest| format!("{d}{rest}")))
            .find(|d| holds(d))
    }

    /// What is inside `at`, which has its place: a folder's entries under their current names, and
    /// the lines of a record that name an earlier one. `rel` is its path inside the shift's folder.
    fn follow(
        &self,
        at: Place<'_>,
        rel: &str,
        walked: bool,
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) {
        if walked {
            self.settle((at, at), rel, &ls(&self.abs(at.disk)), moves, out);
            return;
        }
        let parts: Vec<&str> = rel.split('/').collect();
        match parts.as_slice() {
            [AGENTS_FOLDER, agent, RUNTIME_FOLDER, record]
                if is_agent(agent) && self.record_name(AGENT_RECORD).as_deref() == Some(record) =>
            {
                self.lines(at, &agent_line, out);
            }
            ["receipts", _, FILE] => self.lines(at, &record_line, out),
            ["receipts", _] => {
                let beside = at.disk.strip_suffix(".md");
                let competed = beside.is_some_and(|item| {
                    [OLD_RECORD, FILE]
                        .iter()
                        .any(|r| is_plain_file(&self.abs(&under(item, r))))
                });
                if competed {
                    self.lines(
                        at,
                        &|line| (line.trim_end() == OLD_SECTION).then(|| SECTION.to_owned()),
                        out,
                    );
                }
            }
            _ => {}
        }
    }

    /// The name of a per-shift runtime record `key` inside the runtime folder.
    pub(super) fn record_name(&self, key: &str) -> Option<String> {
        let path = self.site.table().path_at(LAYOUT_VERSION, key)?;
        let tail = nightshift_domain::layout::shift_tail(path)?;
        tail.strip_prefix(&format!("{RUNTIME_FOLDER}/"))
            .map(str::to_owned)
    }

    /// A `line` record for each line of the file `at` that `current` writes differently.
    fn lines(
        &self,
        at: Place<'_>,
        current: &dyn Fn(&str) -> Option<String>,
        out: &mut Vec<Record>,
    ) {
        let file = self.abs(at.disk);
        if !is_plain_file(&file) {
            return;
        }
        let text = fs::read_to_string(&file).unwrap_or_default();
        for line in text.lines() {
            if let Some(line_now) = current(line) {
                out.push(Record::Line(at.now.to_owned(), line.to_owned(), line_now));
            }
        }
    }

    /// The first name after `current`, numbered, that nothing holds in the folder `to`.
    fn free_name(&self, to: Place<'_>, current: &str, moves: &Moves) -> String {
        let mut free = current.to_owned();
        let mut n = 1;
        while self
            .held_at(&under(to.disk, &free), &under(to.now, &free), false, moves)
            .is_some()
        {
            n += 1;
            free = format!("{current}-{n}");
        }
        free
    }

    /// The record of the file `disk` that stays at `now`, since `held` has its place `to_now`.
    fn unmoved(&self, disk: &str, held: &str, now: String, to_now: String) -> Record {
        if same_file(&self.abs(disk), &self.abs(held)) {
            Record::Leave(now, to_now, "same".into())
        } else {
            Record::Stays(now, to_now)
        }
    }
}

/// Whether `rel`, inside a shift's folder, is the folder beside one item's receipt.
fn is_item_folder(rel: &str) -> bool {
    rel.strip_prefix("receipts/")
        .is_some_and(|item| !item.is_empty() && !item.contains('/'))
}

/// Whether `name` is the folder of an agent, named for its role and its item.
fn is_agent(name: &str) -> bool {
    agent_name(name).is_some()
}

/// The current name of the agent folder `name`; `None` when it is no agent's.
fn agent_name(name: &str) -> Option<String> {
    let (role, item) = name.split_once('-')?;
    let word = current_role(role).filter(|_| nightshift_domain::punch::is_item_id(item))?;
    Some(format!("{word}-{item}"))
}

/// The current name of the entry `name` of the folder `rel` inside a shift's folder. `competes`
/// says whether `rel` holds a competition's record, so `attempts/` beside it is its accounts.
fn current_name(rel: &str, name: &str, folder: bool, competes: bool) -> String {
    let in_agent = || {
        rel.strip_prefix(AGENTS_FOLDER)
            .and_then(|r| r.strip_prefix('/'))
            .is_some_and(is_agent)
    };
    let accounts = || {
        rel.strip_suffix(FOLDER)
            .and_then(|r| r.strip_suffix('/'))
            .is_some_and(is_item_folder)
    };
    let agent_runtime = || {
        rel.strip_suffix(RUNTIME_FOLDER)
            .and_then(|r| r.strip_suffix('/'))
            .and_then(|r| r.strip_prefix(AGENTS_FOLDER))
            .and_then(|r| r.strip_prefix('/'))
            .is_some_and(is_agent)
    };
    let current = match (folder, name) {
        (true, LAYOUT_3_RUNTIME_FOLDER) if rel.is_empty() || in_agent() => Some(RUNTIME_FOLDER),
        (true, LAYOUT_3_AGENTS_FOLDER) if rel.is_empty() => Some(AGENTS_FOLDER),
        (false, OLD_TOLD) if rel == RUNTIME_FOLDER => Some(TOLD),
        (false, OLD_SHIFT_RULES) if rel == RUNTIME_FOLDER || agent_runtime() => Some(LAST_SHIFT),
        (false, OLD_AGENT_RECORD) if agent_runtime() => Some(AGENT_RECORD),
        (false, OLD_RECORD) if competes => Some(FILE),
        (true, OLD_ACCOUNTS) if competes => Some(FOLDER),
        _ => None,
    };
    let current = current.map(str::to_owned).or_else(|| {
        if folder && rel == AGENTS_FOLDER {
            agent_name(name)
        } else if !folder && accounts() {
            account_file(name)
        } else {
            None
        }
    });
    current.unwrap_or_else(|| name.to_owned())
}

/// The name layout 3 gave the entry `name` of the folder `rel` inside a shift's folder, when it was
/// another one.
fn earlier_name(rel: &str, name: &str, folder: bool) -> Option<String> {
    let candidates = [
        LAYOUT_3_RUNTIME_FOLDER.to_owned(),
        LAYOUT_3_AGENTS_FOLDER.to_owned(),
        OLD_TOLD.to_owned(),
        OLD_SHIFT_RULES.to_owned(),
        OLD_AGENT_RECORD.to_owned(),
        OLD_RECORD.to_owned(),
        OLD_ACCOUNTS.to_owned(),
    ];
    let digits = |text: &str| {
        text.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    };
    let (word, item) = name.split_once('-').unwrap_or((name, ""));
    let lane = digits(word);
    let agent = if lane.is_empty() {
        format!("helper-{item}")
    } else {
        format!("attempt{lane}-{item}")
    };
    let account = format!("{OLD_ACCOUNT}{}.md", digits(name));
    candidates
        .into_iter()
        .chain([agent, account])
        .find(|was| was != name && current_name(rel, was, folder, true) == name)
}

/// A line of an agent's record that names its role in the words of layout 3, in the current ones.
fn agent_line(line: &str) -> Option<String> {
    let role = line.strip_prefix("role=")?;
    let word = current_role(role).filter(|w| w != role)?;
    Some(format!("role={word}"))
}

/// Whether the state-relative path `rel` climbs out of the state folder.
pub(super) fn outside(rel: &str) -> bool {
    nightshift_domain::path_text::is_absolute(rel)
        || rel == ".."
        || rel.starts_with("../")
        || rel.contains("/../")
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

/// Whether a layout row's earlier path is one the layout-4 step moves a whole folder at a time:
/// the layout-3 shifts folder and every path inside one shift's folder.
pub(super) fn moved_whole(path: &str) -> bool {
    path == LAYOUT_3_SHIFTS_FOLDER || is_per_shift(path)
}

#[cfg(test)]
mod tests {
    use super::*;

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
