//! Layout 4, a whole folder at a time: every shift under `shifts/` with its `runtime/` and
//! `agents/` folders, every filed shift directly in its own archive folder, and every agent named
//! for its role.
//!
//! Each move is planned against the folders as they are on disk and written as the paths stand
//! when its turn comes, so the moves are made one after another, in the order they are listed.
//! A folder already at its place finds nothing to move.

use nightshift_domain::competition::{CANDIDATES_HEAD, SECTION, TITLE};
use nightshift_domain::layout::{
    is_per_shift, AGENTS_FOLDER, AGENT_RECORD, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER,
    LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, RUNTIME_FOLDER, SHIFTS_FOLDER, UNNAMED_SHIFT,
};
use nightshift_domain::shift_records::AgentRole;

use crate::competition::{CANDIDATE, FILE, FOLDER, TOLD};
use crate::rules_loader::LAST_SHIFT;

use super::{entry, fs, is_plain_file, is_plain_folder, ls, under, Plan, Record};

/// The record that names a shift's identity, in a shift's folder and a filed one.
pub(super) const SHIFT_ID_FILE: &str = ".shift-id";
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
/// What layout 3 called the last copy of a shift's own rules.
pub(super) const OLD_SHIFT_RULES: &str = "last-rules-run.json";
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
    /// The place each emptied folder's records went to, for a link to the folder itself.
    pub(super) renamed: Vec<(String, String)>,
    /// The archive's group folders that stay as filed.
    pub(super) kept: Vec<String>,
}

impl Moves {
    pub(super) fn add(&mut self, from: String, to: String, out: &mut Vec<Record>) {
        out.push(Record::Move(from.clone(), to.clone()));
        self.list.push((from, to));
    }
}

/// One folder that moves, as it is on disk now and where it is once the moves are made.
#[derive(Clone, Copy)]
pub(super) struct Place<'p> {
    pub(super) disk: &'p str,
    pub(super) now: &'p str,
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
                let (from, to) = (
                    format!("{LAYOUT_3_SHIFTS_FOLDER}/{name}"),
                    format!("{SHIFTS_FOLDER}/{name}"),
                );
                if is_litter(&name) && !entry(&self.abs(&to)) {
                    moves.add(from, to, out);
                    continue;
                }
                left += 1;
                out.push(Record::Note(format!(
                    "{LAYOUT_3_SHIFTS_FOLDER}/{name} stays: it is not a shift's folder"
                )));
            }
            if left == 0 {
                moves.emptied.push(LAYOUT_3_SHIFTS_FOLDER.to_owned());
                moves
                    .renamed
                    .push((LAYOUT_3_SHIFTS_FOLDER.to_owned(), SHIFTS_FOLDER.to_owned()));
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

    /// How the folder `from` meets `to`: `to` is free, an empty folder included, or holds what
    /// an empty `from` does not, or is taken.
    fn folder_meets(&self, from: &str, to: &str) -> Meet {
        let dst = self.abs(to);
        if self.parent_blocked(&dst) {
            return Meet::Taken;
        }
        if !entry(&dst) {
            return Meet::Free;
        }
        if is_plain_folder(&dst) && ls(&self.abs(from)).is_empty() {
            return Meet::Empty;
        }
        if is_plain_folder(&dst) && ls(&dst).is_empty() {
            return Meet::Free;
        }
        Meet::Taken
    }

    /// The runtime and agents folders inside one shift's folder, renamed, and each agent in it.
    pub(super) fn inside(&self, shift: Place<'_>, moves: &mut Moves, out: &mut Vec<Record>) {
        if let Some(runtime) =
            self.sub(shift, (LAYOUT_3_RUNTIME_FOLDER, RUNTIME_FOLDER), moves, out)
        {
            self.runtime_files(&runtime, shift.now, moves, out);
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

    /// The records whose own names change in the runtime folder `runtime` of the shift or the agent
    /// at `now`.
    pub(super) fn runtime_files(
        &self,
        runtime: &str,
        now: &str,
        moves: &mut Moves,
        out: &mut Vec<Record>,
    ) {
        let place = Place {
            disk: runtime,
            now: &under(now, RUNTIME_FOLDER),
        };
        for names in [(OLD_TOLD, TOLD), (OLD_SHIFT_RULES, LAST_SHIFT)] {
            self.renamed_file(place, names, moves, out);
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
    pub(super) fn agents(&self, agents: Place<'_>, moves: &mut Moves, out: &mut Vec<Record>) {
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
                self.runtime_files(&runtime, &now, moves, out);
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
    pub(super) fn competitions(&self, shift: Place<'_>, moves: &mut Moves, out: &mut Vec<Record>) {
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
