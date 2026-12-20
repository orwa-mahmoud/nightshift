//! Layout 4, a whole folder at a time: every shift under `shifts/` with its `runtime/` and
//! `agents/` folders, every filed shift directly in its own archive folder, and every agent named
//! for its role.
//!
//! Each move is planned against the folders as they are on disk and written as the paths stand
//! when its turn comes, so the moves are made one after another, in the order they are listed.
//! A folder already at its place finds nothing to move.

use nightshift_domain::layout::{
    is_per_shift, AGENTS_FOLDER, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER,
    LAYOUT_3_SHIFTS_FOLDER, LAYOUT_VERSION, RUNTIME_FOLDER, SHIFTS_FOLDER, UNNAMED_SHIFT,
};
use nightshift_domain::run_records::HelperRole;

use super::{entry, fs, is_plain_file, is_plain_folder, ls, under, Plan, Record};

/// The record that names a shift's identity, in a shift's folder and a filed one.
pub(super) const SHIFT_ID_FILE: &str = ".shift-id";
/// The files a desktop system leaves in a folder a person opens.
const LITTER: [&str; 4] = [".DS_Store", ".localized", "Thumbs.db", "desktop.ini"];

/// Whether `name` is a file a desktop system left, and no record of anyone's.
pub(super) fn is_litter(name: &str) -> bool {
    LITTER.contains(&name) || name.starts_with("._")
}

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
        self.sub(shift, (LAYOUT_3_RUNTIME_FOLDER, RUNTIME_FOLDER), moves, out);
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
        self.competitions(shift, out);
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
                self.agent_record(&runtime, &now, out);
            }
        }
    }

    /// The `role=` line of the agent record in the runtime folder `runtime`, in the current words.
    fn agent_record(&self, runtime: &str, agent_now: &str, out: &mut Vec<Record>) {
        let Some(name) = self.record_name("helper") else {
            return;
        };
        let disk = self.abs(&under(runtime, &name));
        if !is_plain_file(&disk) {
            return;
        }
        let text = fs::read_to_string(&disk).unwrap_or_default();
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

    /// The rows of each competition record in the shift's receipts that name a candidate's
    /// Builder by its layout-3 run name, written with the current one. The number, the branch,
    /// the account and every verdict stay as they are.
    pub(super) fn competitions(&self, shift: Place<'_>, out: &mut Vec<Record>) {
        let receipts = under(shift.disk, "receipts");
        for base in ls(&self.abs(&receipts)) {
            let rel = format!("{receipts}/{base}/{}", crate::attempts::FILE);
            let file = self.abs(&rel);
            if !is_plain_file(&file) {
                continue;
            }
            let text = fs::read_to_string(&file).unwrap_or_default();
            let now = format!("{}/receipts/{base}/{}", shift.now, crate::attempts::FILE);
            for line in text.lines() {
                if let Some(row) = candidate_row(line) {
                    out.push(Record::Line(now.clone(), line.to_owned(), row));
                }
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
    HelperRole::from_word(word)
        .or_else(|| HelperRole::from_layout_3(word))
        .map(HelperRole::word)
}

/// A row of a competition record whose run names a candidate's Builder by its layout-3 run name,
/// with that name in the current words; `None` for any other line.
fn candidate_row(line: &str) -> Option<String> {
    let cells: Vec<&str> = line.split('|').collect();
    // `| n | worked by | run | branch | commits | ended | account |`
    let run = cells.get(3)?.trim();
    cells.get(1)?.trim().parse::<u32>().ok()?;
    let (rest, item) = run.rsplit_once('-')?;
    let (shift, role) = rest.rsplit_once('-')?;
    let word = HelperRole::from_layout_3(role)?.word();
    if word == role || !nightshift_domain::punch::is_item_id(item) {
        return None;
    }
    let mut cells: Vec<String> = cells.iter().map(|c| (*c).to_owned()).collect();
    cells[3] = cells[3].replacen(run, &format!("{shift}-{word}-{item}"), 1);
    Some(cells.join("|"))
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
            Some("| 2 | codex | night-builder2-aa11 | night-attempt2-aa11 | 1 | ended | attempts/attempt-2.md |")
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
