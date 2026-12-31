//! The contracts of an earlier version, sorted: the gates go to `gates.md`, who works the list to its
//! `rules.json`, and what Nightshift itself wrote goes, so the contract holds only the person's words.
//! It is done for each waiting plan and each shift that still has work. A finished or filed shift stays
//! as it was, and reads as it did.

use std::io;
use std::path::Path;

use nightshift_domain::contract_words::{sorted, Sorted};
use nightshift_domain::layout::{PLANS_FOLDER, SHIFTS_FOLDER};
use nightshift_domain::line_ends;
use nightshift_domain::list_files::{
    composed, split_whole, ListFiles, CONTRACT_FILE, ONE_FILE_LIST,
};
use nightshift_domain::migrate::{carried, Record};
use nightshift_domain::own_parts::{gates_file, gates_read, GATES_FILE};
use nightshift_domain::path_text::under;
use nightshift_domain::shift_records;
use nightshift_domain::words::counted;

use super::moves::Moves;
use super::steps::{Disk, Step};
use super::{entry, is_md, Plan};
use crate::planning::plan_record;
use crate::rules::own_rules;
use crate::shift::{list_history, punch_file};
use crate::system::fs;

/// The view of a shift's list as it was last recorded, in the shift's folder.
const LIST_SEEN: &str = "runtime/.list-seen";

/// The record of a plan, in its folder and in the folder of the shift it became.
const PLAN_RECORD: &str = "plan-record.md";

/// What the sorting does to a contract, as its record says it.
fn said(sorted: &Sorted) -> String {
    let mut out = Vec::new();
    out.push(if sorted.own.gates.is_empty() {
        format!("{GATES_FILE} says that there are no gates")
    } else {
        let lines = sorted.own.gates.lines().filter(|l| !l.trim().is_empty());
        format!(
            "its gates go to {GATES_FILE} ({})",
            counted(lines.count(), "line")
        )
    });
    if !sorted.own.team.is_empty() {
        let names: Vec<&str> = sorted
            .own
            .team
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        out.push(format!(
            "who works it goes to rules.json ({})",
            names.join(", ")
        ));
    }
    if sorted.went > 0 {
        out.push(format!(
            "{} of Nightshift's own text go",
            counted(sorted.went, "piece")
        ));
    }
    let left = sorted
        .contract
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with("# "))
        .count();
    if left > 0 {
        out.push(format!("your own words stay ({})", counted(left, "line")));
    }
    out.join("; ")
}

/// The folder of the plan or live shift that has its contract at `contract`.
fn folder_of(contract: &str) -> Option<&str> {
    let folder = contract.strip_suffix(CONTRACT_FILE)?.strip_suffix('/')?;
    let (root, name) = folder.split_once('/')?;
    ([PLANS_FOLDER, SHIFTS_FOLDER].contains(&root) && !name.contains('/')).then_some(folder)
}

impl Plan<'_> {
    /// Each contract where the moves of `map` and the splits `out` names will have it, and the file that
    /// holds it now.
    fn contracts_after(&self, map: &Moves, out: &[Record]) -> Vec<(String, String)> {
        let split: Vec<&String> = out
            .iter()
            .filter_map(|r| match r {
                Record::Split(list, _) => Some(list),
                _ => None,
            })
            .collect();
        let mut lists: Vec<(String, String)> = Vec::new();
        super::walk(&self.ns, &self.ns, &mut |rel, is_file| {
            if !is_file || !is_md(rel) {
                return;
            }
            let now = carried(map, rel);
            let contract = match now.strip_suffix(ONE_FILE_LIST) {
                Some(dir) if split.contains(&&now) => dir.to_owned() + CONTRACT_FILE,
                _ => now,
            };
            if folder_of(&contract).is_some() {
                lists.push((contract, rel.to_owned()));
            }
        });
        lists.sort_unstable();
        lists
    }

    /// The steps that sort the contracts among the Markdown files the moves of `map` leave and those
    /// `out` names as split. Each file a contract gives rise to is added to `made`, after the record it
    /// comes from.
    pub(super) fn own_words(
        &self,
        map: &Moves,
        made: &mut Vec<(String, String)>,
        out: &mut Vec<Record>,
    ) -> Vec<Step> {
        let mut steps = Vec::new();
        for (contract, rel) in self.contracts_after(map, out) {
            match self.own_words_of(&contract, &rel) {
                Ok(None) => {}
                Ok(Some((words, again))) => {
                    let folder = folder_of(&contract).unwrap_or_default();
                    for name in [GATES_FILE, own_rules::FILE] {
                        if !entry(&self.abs(&rel).with_file_name(name)) {
                            made.push((rel.clone(), under(folder, name)));
                        }
                    }
                    out.push(Record::Contract(contract.clone(), words));
                    out.extend(again.map(Record::Note));
                    steps.push(Step::Contract(contract));
                }
                Err(why) => out.push(Record::Note(format!("{contract} stays as it is: {why}"))),
            }
        }
        steps
    }

    /// What sorting the contract at `contract`, now in the file `rel`, does, and what to say of an approval
    /// it leaves behind; `None` for a list that has its parts in places of their own, has no work left, or is empty.
    fn own_words_of(
        &self,
        contract: &str,
        rel: &str,
    ) -> Result<Option<(String, Option<String>)>, String> {
        let list = self.abs(rel);
        let has_team = || own_rules::team(&own_rules::beside(&list)).map(|team| team.is_some());
        if entry(&list.with_file_name(GATES_FILE)) || has_team()? {
            return Ok(None);
        }
        let folder = folder_of(contract).unwrap_or_default();
        let text = punch_file::read(&list).map_err(|e| e.to_string())?;
        let whole = split_whole(&text);
        if whole.items.is_empty() && whole.contract.trim().is_empty() {
            return Ok(None);
        }
        let is_shift = folder.starts_with(SHIFTS_FOLDER);
        if is_shift && shift_records::work_left(&shift_records::items(Some(&text))) == Some(false) {
            return Ok(None);
        }
        let record = fs::read_to_string(list.with_file_name(PLAN_RECORD)).unwrap_or_default();
        let was = plan_record::revision(&text);
        let sorted = sorted(&whole.contract, &self.ns.to_string_lossy());
        let words = said(&sorted);
        let is = plan_record::revision(&composed(&own_files(&text, sorted)));
        let again = (was != is && plan_record::is_approved(&record, &was)).then(|| {
            format!("{folder} was approved as revision {was}, and reads as {is} without Nightshift's own text: approve it again")
        });
        Ok(Some((words, again)))
    }
}

/// The files of the list `text` with its contract as `sorted` gives it.
fn own_files(text: &str, sorted: Sorted) -> ListFiles {
    let mut files = split_whole(text);
    files.contract = sorted.contract;
    files.own = Some(sorted.own);
    files
}

/// Whether the contract at `contract`, in the records folder `root`, is still to be sorted.
pub(super) fn is_left(root: &Path, contract: &str) -> bool {
    let path = root.join(contract);
    !entry(&path.with_file_name(GATES_FILE))
        || fs::read_to_string(&path).is_ok_and(|text| {
            let now = sorted(&text, &root.to_string_lossy()).contract;
            line_ends::kept(&text, &now) != text
        })
}

/// Record the list at `path`, of the shift in `folder`, as it will read once its contract is `sorted`, so
/// that sorting it is no change of what it asks.
fn keep_view(disk: &Disk<'_>, path: &Path, folder: &str, sorted: &Sorted) -> io::Result<()> {
    let seen = under(folder, LIST_SEEN);
    let was = punch_file::read(path)?;
    let is = composed(&own_files(&was, sorted.clone()));
    if let Some(view) = list_history::rewritten(&disk.abs(&seen), &was, &is) {
        disk.write(&seen, &view)?;
    }
    Ok(())
}

/// Sort the contract at `contract`. It is written last, once the files that take what it gives up stand.
pub(super) fn take(disk: &Disk<'_>, contract: &str) -> io::Result<()> {
    let Some(text) = disk.text(contract)? else {
        return Ok(());
    };
    let path = disk.abs(contract);
    let sorted = sorted(&text, &disk.abs("").to_string_lossy());
    let gates = path.with_file_name(GATES_FILE);
    if entry(&gates) {
        let there = gates_read(&fs::read_to_string(&gates)?);
        if !sorted.own.gates.is_empty() && there != sorted.own.gates {
            eprintln!("migrate-state: {contract} stays as it is: {GATES_FILE} beside it holds other gates than it does");
            return Ok(());
        }
    }
    let time = |file: &Path| fs::metadata(file)?.modified();
    // What the person wrote is as old as it was, however often an apply was cut short.
    let mut changed = time(&path)?;
    if entry(&gates) {
        changed = changed.min(time(&gates)?);
    }
    let rules = own_rules::beside(&path);
    let has_team = own_rules::team(&rules).map_err(io::Error::other)?.is_some();
    let folder = folder_of(contract).unwrap_or_default();
    // First, while the contract still reads as it did: later nothing tells which words it had.
    if !has_team && !entry(&gates) {
        keep_view(disk, &path, folder, &sorted)?;
    }
    if !has_team && !sorted.own.team.is_empty() {
        disk.change(|| own_rules::set_team(&rules, &sorted.own.team))?;
    }
    if !entry(&gates) {
        disk.write(&under(folder, GATES_FILE), &gates_file(&sorted.own.gates))?;
    }
    let now = line_ends::kept(&text, &sorted.contract);
    if now != text {
        disk.write(contract, &now)?;
    }
    // Files written one after the other can have the same time, so the page that is written last says
    // whether this was done.
    if time(&path)? == time(&gates)? && punch_file::home_due(&path)?.is_none() {
        return Ok(());
    }
    disk.change(|| {
        punch_file::link(&path)?;
        for file in [&path, &gates] {
            fs::File::options()
                .write(true)
                .open(file)?
                .set_modified(changed)?;
        }
        Ok(())
    })
}
