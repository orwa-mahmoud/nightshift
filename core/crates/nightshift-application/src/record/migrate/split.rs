//! Each list an earlier layout kept in one file, written as the contract and a file for each item
//! beside it, and every link to it written for the new files. The old file goes only once the new
//! ones hold every line of it; a list a program cannot place whole stays, and is named with what is
//! left in it.

use std::io;

use nightshift_domain::layout::{
    is_per_shift, LAYOUT_3_SHIFTS_FOLDER, ONE_FILE_LIST_LAYOUT, PLANS_FOLDER, SHIFTS_FOLDER,
};
use nightshift_domain::list_files::{
    self, composed, lost, parts, unclear, ListFiles, CONTRACT_FILE, HOME_FILE, ITEMS_FOLDER,
    ONE_FILE_LIST,
};
use nightshift_domain::migrate::{carried, resolve, Change, Record};
use nightshift_domain::path_text::relative;

use super::layout4::SHIFT_ID_FILE;
use super::moves::{before, Moves};
use super::place::is_proof_folder;
use super::steps::{Disk, Step};
use super::{entry, Plan};
use crate::planning::plan_record;
use crate::shift::punch_file;
use nightshift_domain::path_text::under;

/// The keys of the lists that were one file each: a shift's, and a waiting plan's.
pub(super) const LIST_KEYS: [&str; 2] = ["punch-list", "plan-list"];
/// How many of a list's lines without a place its record names.
const NAMED: usize = 3;

/// The folders each layout keeps its shifts and its plans in, one folder for each.
const GROUPS: [&str; 3] = [LAYOUT_3_SHIFTS_FOLDER, SHIFTS_FOLDER, PLANS_FOLDER];

/// The layout the moves take the file of `key` to. A list goes to the one place it had as one file,
/// and is split there.
pub(super) fn laid_in(key: &str) -> u32 {
    if LIST_KEYS.contains(&key) {
        ONE_FILE_LIST_LAYOUT
    } else {
        super::LAYOUT_VERSION
    }
}

/// One list that is split.
pub(super) struct Split {
    /// Where it is before the moves, and once they are made.
    pub(super) rel: String,
    pub(super) now: String,
    /// The file of each item, by its id.
    items: Vec<(String, String)>,
    /// Every file it is written as.
    pub(super) files: Vec<String>,
}

impl Split {
    pub(super) fn contract(&self) -> String {
        beside(&self.now, CONTRACT_FILE)
    }

    pub(super) fn step(&self) -> Step {
        Step::Split {
            file: self.now.clone(),
            files: self.files.clone(),
        }
    }
}

/// The path of `name` in the folder of the file `path`.
fn beside(path: &str, name: &str) -> String {
    under(path.rsplit_once('/').map_or("", |(dir, _)| dir), name)
}

/// The file in `folder` of each item of `list` that has an id, by it.
fn ids(list: &ListFiles, folder: &str) -> Vec<(String, String)> {
    list.items
        .iter()
        .map(|item| {
            let id = list_files::page(&item.name, &item.text).id;
            (id, under(folder, &item.name))
        })
        .filter(|(id, _)| !id.is_empty())
        .collect()
}

/// The lines `lines` as a record names them.
fn quoted(lines: &[String]) -> String {
    let more = lines.len().saturating_sub(NAMED);
    let named: Vec<String> = lines
        .iter()
        .take(NAMED)
        .map(|line| format!("`{}`", line.trim()))
        .collect();
    let named = named.join(", ");
    if more == 0 {
        named
    } else {
        format!("{named} and {more} more")
    }
}

impl Plan<'_> {
    /// The lists among the files `files`, each at its place before the moves of `map`, that are
    /// written as files of their own; a list that stays as it is gets a record that says why.
    pub(super) fn splits(
        &self,
        files: &[String],
        map: &Moves,
        out: &mut Vec<Record>,
    ) -> Vec<Split> {
        let mut found = Vec::new();
        for rel in files {
            let now = carried(map, rel);
            if !self.is_a_list(&now, map) {
                continue;
            }
            match self.split(rel, &now, map) {
                Ok(split) => {
                    let again = self.approval_left_behind(rel, &now, map);
                    out.push(Record::Split(now, split.files.clone()));
                    out.extend(again.map(Record::Note));
                    found.push(split);
                }
                Err(why) => out.push(Record::Unplaced(format!("{now} stays: {why}"))),
            }
        }
        found
    }

    /// What to tell the owner when the waiting plan at `rel`, which the moves take to `now`, is
    /// approved as it reads and its new files read as another revision.
    fn approval_left_behind(&self, rel: &str, now: &str, map: &Moves) -> Option<String> {
        let folder = now.strip_suffix(ONE_FILE_LIST)?.trim_end_matches('/');
        let key = folder.strip_prefix(PLANS_FOLDER)?.strip_prefix('/')?;
        let record = self.place_of("plan-history")?.replacen('*', key, 1);
        let record = crate::system::fs::read_to_string(self.abs(&before(map, &record))).ok()?;
        let text = punch_file::read(&self.abs(rel)).ok()?;
        let was = plan_record::revision(&text);
        let is = plan_record::revision(&composed(&list_files::split_whole(&text)));
        (was != is && plan_record::is_approved(&record, &was)).then(|| {
            format!("{folder} was approved as revision {was}, and its new files read as {is}: approve the plan again")
        })
    }

    /// The lists among the files `files` that are files of their own already, which another clone's
    /// migration made: a record only this clone holds may still link to the one file each was.
    pub(super) fn already_split(&self, files: &[String], map: &Moves) -> Vec<Split> {
        let lists = files.iter().filter_map(|rel| {
            let now = carried(map, rel);
            let one = beside(&now, ONE_FILE_LIST);
            let split = now.ends_with(&format!("/{CONTRACT_FILE}"))
                && self.is_a_list(&one, map)
                && !entry(&self.abs(&before(map, &one)));
            split.then(|| Split {
                items: ids(&Self::items_of(&self.abs(rel)), &beside(&now, ITEMS_FOLDER)),
                rel: one.clone(),
                now: one,
                files: Vec::new(),
            })
        });
        lists.collect()
    }

    /// Whether `now` is where a plan, a shift or a filed shift had its list as one file.
    fn is_a_list(&self, now: &str, map: &Moves) -> bool {
        let Some((folder, ONE_FILE_LIST)) = now.rsplit_once('/') else {
            return false;
        };
        let Some((root, _)) = folder.rsplit_once('/') else {
            return false;
        };
        let live = LIST_KEYS.iter().filter_map(|key| self.place_of(key));
        root == self.archive_root()
            || live
                .filter(|path| is_per_shift(path) || path.contains('*'))
                .any(|path| path.split_once("/*/").is_some_and(|(all, _)| all == root))
            || self.is_filed_deeper(folder, map)
    }

    /// Whether `folder`, further down in the archive than a filed shift stands, is one all the same:
    /// a shift filed in a group of them has its identity beside its list, and it or a plan may stand in
    /// a folder of its kind. What was saved as proof is not one.
    fn is_filed_deeper(&self, folder: &str, map: &Moves) -> bool {
        let root = self.archive_root();
        let inside = folder
            .strip_prefix(&root)
            .filter(|_| !root.is_empty())
            .and_then(|rest| rest.strip_prefix('/'));
        let Some(inside) = inside else {
            return false;
        };
        let mut names: Vec<&str> = inside.split('/').collect();
        if names.iter().any(|name| is_proof_folder(name)) {
            return false;
        }
        names.pop();
        names.last().is_some_and(|parent| GROUPS.contains(parent))
            || entry(&self.abs(&before(map, &under(folder, SHIFT_ID_FILE))))
    }

    /// The files of the list at `rel`, which the moves take to `now`.
    fn split(&self, rel: &str, now: &str, map: &Moves) -> Result<Split, String> {
        let old = self.abs(rel);
        if let Some(damaged) = punch_file::unread(&old) {
            return Err(damaged.why);
        }
        let text = punch_file::read(&old).map_err(|e| e.to_string())?;
        let unclear = unclear(&text);
        let told = [
            (
                &unclear.groups,
                "items of it stand under headings of their own",
            ),
            (
                &unclear.boxes,
                "lines of it open with a box that does not read as an item's",
            ),
            (
                &unclear.loose,
                "no `## Items` heading stands above its items",
            ),
        ];
        let told: Vec<String> = told
            .iter()
            .filter(|(lines, _)| !lines.is_empty())
            .map(|(lines, why)| format!("{why}: {}", quoted(lines)))
            .collect();
        if !told.is_empty() {
            return Err(told.join("; "));
        }
        let contract = self.abs(&before(map, &beside(now, CONTRACT_FILE)));
        let made = entry(&contract);
        let files = list_files::split_whole(&text);
        let kept = if made {
            // An earlier run, another clone or an agent wrote them.
            punch_file::read(&contract).map_err(|e| e.to_string())?
        } else {
            composed(&files)
        };
        let left = lost(&text, &kept);
        if !left.is_empty() {
            return Err(format!(
                "the files beside it do not hold {} of its lines: {}",
                left.len(),
                quoted(&left)
            ));
        }
        let items = if made {
            Self::items_of(&contract)
        } else {
            files
        };
        let folder = beside(now, ITEMS_FOLDER);
        let named: Vec<String> = items
            .items
            .iter()
            .map(|i| under(&folder, &i.name))
            .collect();
        if !made {
            let taken = named
                .iter()
                .find(|file| entry(&self.abs(&before(map, file))));
            if let Some(taken) = taken {
                return Err(format!("{taken} is there already and is no part of it"));
            }
        }
        let mut all = vec![beside(now, CONTRACT_FILE), beside(now, HOME_FILE)];
        all.extend(named);
        Ok(Split {
            rel: rel.to_owned(),
            now: now.to_owned(),
            items: ids(&items, &folder),
            files: all,
        })
    }

    /// The items' files that are beside `contract` already.
    fn items_of(contract: &std::path::Path) -> ListFiles {
        let items = punch_file::item_files(contract)
            .iter()
            .filter_map(|file| {
                Some(list_files::ItemFile {
                    name: file.file_name()?.to_string_lossy().into_owned(),
                    text: crate::system::fs::read_to_string(file).ok()?,
                })
            })
            .collect();
        ListFiles {
            contract: String::new(),
            own: None,
            items,
        }
    }
}

/// `text` of the file that ends in the folder `dir`, with each link to one of the lists `splits`
/// going to the file that now holds what it names: an item's own, or the contract.
pub(super) fn followed(
    text: &str,
    dir: &str,
    splits: &[&Split],
    changes: &mut Vec<Change>,
) -> String {
    if splits.is_empty() {
        return text.to_owned();
    }
    let now = nightshift_domain::archive::links(text, |target| {
        let (path, id) = target.split_once('#').unwrap_or((target, ""));
        let there = resolve(dir, path);
        let split = splits
            .iter()
            .find(|s| !path.is_empty() && (there == s.now || there == s.contract()));
        let Some(split) = split else {
            return target.to_owned();
        };
        let item = split.items.iter().find(|(own, _)| own == id);
        let to = item.map_or_else(|| split.contract(), |(_, file)| file.clone());
        let mut new = relative(dir, &to);
        if item.is_none() && !id.is_empty() {
            new.push('#');
            new.push_str(id);
        }
        if new == target {
            return new;
        }
        let known = changes.iter_mut().find_map(|change| match change {
            Change::Link(_, to) if to == target => Some(to),
            _ => None,
        });
        match known {
            Some(to) => to.clone_from(&new),
            None => changes.push(Change::Link(target.to_owned(), new.clone())),
        }
        new
    });
    nightshift_domain::line_ends::kept(text, &now)
}

/// Write the list at `file` as its files, and take it away once they hold every line of it. What an
/// apply cut short wrote of them is written again.
pub(super) fn take(disk: &Disk<'_>, file: &str) -> io::Result<()> {
    let old = disk.abs(file);
    if !entry(&old) {
        return Ok(());
    }
    let Some(text) = disk.text(file)? else {
        return Ok(());
    };
    let changed = crate::system::fs::metadata(&old)?.modified()?;
    let contract = beside(file, CONTRACT_FILE);
    let path = disk.abs(&contract);
    if !entry(&path) {
        let (above, _) = parts(&text);
        for item in list_files::split_whole(&text).items {
            let to = under(&beside(file, ITEMS_FOLDER), &item.name);
            // One that an apply cut short wrote already.
            let is_there =
                crate::system::fs::read(disk.abs(&to)).is_ok_and(|t| t == item.text.as_bytes());
            if !is_there {
                disk.write(&to, &item.text)?;
            }
        }
        // The contract is what makes the folder a list, so it stands once every item does.
        disk.write(&contract, &above)?;
    }
    let left = lost(&text, &punch_file::read(&path)?);
    if !left.is_empty() {
        eprintln!(
            "migrate-state: {file} was written since the first apply and stays: the files beside it do not hold {}",
            quoted(&left)
        );
        return Ok(());
    }
    disk.change(|| {
        punch_file::link(&path)?;
        for file in punch_file::files(&path) {
            crate::system::fs::File::options()
                .write(true)
                .open(file)?
                .set_modified(changed)?;
        }
        Ok(())
    })?;
    disk.change(|| crate::system::fs::remove_file(&old))
        .map_err(|e| io::Error::new(e.kind(), format!("removing {file}: {e}")))
}
