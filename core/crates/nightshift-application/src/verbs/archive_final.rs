//! Filing a whole shift: its open work carried to the project, then its folder moved into the
//! archive. Every step finds what an earlier, interrupted attempt already did and goes on from
//! there, so the same filing can be tried until nothing is left.

use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::filing::archive;
use crate::filing::archive_files as files;
use crate::filing::archive_journal;
use crate::filing::carry_forward::{asked_in, Shift, Unfiled};
use crate::filing::filing_links::place;
use crate::filing::retention;
use crate::filing::shift_folder::{self, Filing};
use crate::planning::drafts;
use crate::planning::plans;
use crate::project::folder_move::{self, Recovered};
use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::receipt::receipts_index;
use crate::record::decision_pages;
use crate::record::history;
use crate::record::older_records;
use crate::record::revise::{revise, Revised};
use crate::record::trail;
use crate::shift::punch_file;
use crate::system::clock;
use crate::system::lock::FILING_WAIT;
use crate::system::open_files::{self, HeldOpen};
use nightshift_domain::bytes::size;
use nightshift_domain::item_closing::Closing;

use super::archive_receipts::{release_agents, release_shift_worktree, VERB};

/// The exit status of a filing that left something where it was: nothing is lost, and the same
/// filing can be finished.
pub(crate) const INCOMPLETE: u8 = 4;

/// The exit status of a filing that moved nothing, because another program holds a file of the
/// shift open.
pub(crate) const HELD: u8 = 5;

/// How the output of such a filing names that program; nothing follows when the system cannot tell.
pub(crate) const HELD_BY: &str = "held-by ";

/// The program `said` names as holding a file of the shift open, empty when it is not known; `None`
/// when no filing was held up.
#[must_use]
pub(crate) fn held_by(said: &str) -> Option<String> {
    said.lines()
        .find_map(|l| l.strip_prefix(HELD_BY.trim_end()))
        .map(|program| program.trim().to_owned())
}

/// How many bytes of raw data a filed shift holds before its filing names them.
const WORTH_NAMING: u64 = 1_000_000;

/// How often work written while the shift is filed is carried before what is still left is named.
const PASSES: u8 = 3;

/// What the records of the shift `run`, filed under `shift_id`, are told apart by in the project:
/// that id, or for a shift with none, the identity of its plan, or its folder's name.
pub(crate) fn source_of(site: &Site, shift_id: &str, run: &str) -> String {
    if !shift_id.is_empty() && shift_id != "unknown" {
        return shift_id.to_owned();
    }
    site.path("shift-identity")
        .and_then(|f| plans::identity_at(&f))
        .map_or_else(|| run.to_owned(), |i| i.id)
}

/// One shift to file whole.
pub(super) struct Whole<'a> {
    /// The site with the shift chosen.
    pub site: &'a Site,
    /// The name of the shift's folder.
    pub run: &'a str,
    pub shift_id: &'a str,
    pub live: PathBuf,
    pub filed: PathBuf,
    pub date: &'a str,
    /// The shift is in the archive already, and this is what it left behind.
    pub leftover: bool,
    /// The open items to close instead of carrying them, each by its id or its label.
    pub close: &'a [(String, Closing)],
}

impl Whole<'_> {
    /// What the shift's records are told apart by in the project: its id, or for a shift with
    /// none, the identity of its plan, or its folder's name.
    fn source(&self) -> String {
        source_of(self.site, self.shift_id, self.run)
    }

    /// The id the filed folder is claimed by.
    fn claim(&self) -> &str {
        if self.shift_id.is_empty() {
            "unknown"
        } else {
            self.shift_id
        }
    }

    fn filing(&self) -> Filing<'_> {
        Filing {
            site: self.site,
            live: &self.live,
            filed: &self.filed,
            id: self.claim(),
        }
    }

    /// Whether a record called `name` is anywhere in the shift's folder.
    pub(super) fn holds(&self, name: &str) -> bool {
        shift_folder::entries(&self.live).is_ok_and(|all| {
            all.iter()
                .any(|rel| rel.file_name().is_some_and(|n| n == name))
        })
    }

    /// The records still open in the shift's folder, as a message names them.
    pub(super) fn open_work(&self) -> Result<Vec<String>, Unfiled> {
        let id = self.source();
        self.shift(&id, &self.live).open_work()
    }

    /// The shift with its records in the folder `at`: live, or filed already.
    fn shift<'a>(&'a self, id: &'a str, at: &'a Path) -> Shift<'a> {
        Shift {
            site: self.site,
            id,
            name: self.run,
            live: at,
            filed: &self.filed,
            date: self.date,
        }
    }

    /// File the shift: 0 when its folder is in the archive and nothing is left, else
    /// [`INCOMPLETE`], with what is left and why.
    pub(super) fn file(&self) -> u8 {
        for _ in 0..PASSES {
            if is_plain_folder(&self.live) {
                if let Err(code) = self.move_live() {
                    return code;
                }
            }
            let left = self.settle();
            if !left.is_empty() {
                return self.incomplete(&left);
            }
            // Something wrote to the shift where it was live, and a folder is there again.
            if !is_plain_folder(&self.live) {
                archive_journal::close(self.site, self.run);
                self.file_older_records();
                self.write_history_entry();
                self.name_raw_data();
                println!("{}", self.filed.display());
                return 0;
            }
        }
        self.incomplete(&[Unfiled::new(
            self.live.display().to_string(),
            "something writes to it again each time it is filed",
        )])
    }

    /// Take the shift's folder from where it is live into the archive.
    ///
    /// # Errors
    /// The exit status, with why it stays said: a file of it is open, or something is left.
    fn move_live(&self) -> Result<(), u8> {
        if let Some(held) = self.held() {
            // Nothing of this filing has begun, so no name is kept in the archive and no
            // unfinished filing is left to settle.
            match shift_folder::give_up_name(&self.filed) {
                Ok(()) => archive_journal::close(self.site, self.run),
                Err(e) => eprintln!("{VERB}: {} was not given up: {e}", self.filed.display()),
            }
            return Err(self.blocked(&held));
        }
        let left = self.carry_and_move();
        if left.is_empty() {
            return Ok(());
        }
        let Some(held) = self.held() else {
            return Err(self.incomplete(&left));
        };
        for u in &left {
            eprintln!("  {u}");
        }
        Err(self.blocked(&held))
    }

    /// The file that keeps the shift's folder from moving whole. A filing that has begun to move
    /// records goes on record by record, and names each that waits.
    fn held(&self) -> Option<HeldOpen> {
        if shift_folder::holds_records(&self.filed) {
            return None;
        }
        open_files::held_in(&self.live)
    }

    /// Nothing of the shift moved: say which file is open, and in which program.
    fn blocked(&self, held: &HeldOpen) -> u8 {
        let by = held.by.as_deref();
        println!("{HELD_BY}{}", by.unwrap_or_default());
        eprintln!(
            "{VERB}: not archived: a file of {} is open in {}: {}. Nothing was moved. Close it, then archive the shift again.",
            self.run,
            by.unwrap_or("another program"),
            held.file.display()
        );
        HELD
    }

    /// File the planning records an earlier layout kept outside the shift's folder with it. One that
    /// stays is named, and `ns repair archive` lists it again; the shift itself is filed.
    fn file_older_records(&self) {
        let dir = self
            .filed
            .strip_prefix(self.site.state().root())
            .map_or_default(place);
        match older_records::settle::settle(self.site, Some(&dir)) {
            Ok(done) => {
                for line in done.lines.iter().chain(&done.left) {
                    println!("{VERB}: {line}");
                }
            }
            Err(why) => eprintln!("{VERB}: its older planning records were not looked at: {why}"),
        }
        // What only the owner can tell is of this shift.
        for one in older_records::read(self.site).unwrap_or_default() {
            if one.unsure() && one.concerns(&dir) {
                println!("{VERB}: {}", one.said(&str::to_owned));
            }
        }
    }

    /// Write the filed folder's entry in the history index. One that cannot be written is said, with
    /// what writes it later; the shift itself is filed.
    fn write_history_entry(&self) {
        if let Err(e) = history::write_folder(self.site, &self.filed) {
            eprintln!("{VERB}: the shift is filed, but its history entry was not written: {e}");
            eprintln!("{VERB}: put that right, then run: ns {VERB} --index-missing");
        }
    }

    /// Say how much of what was filed is raw data, when it takes room, and what offers to remove it.
    fn name_raw_data(&self) {
        let bytes = retention::raw_bytes(self.site, &self.filed);
        if bytes >= WORTH_NAMING {
            println!(
                "{VERB}: {} of it is raw data: what programs printed, event logs and evidence files. It stays with the shift; ns retain-history --raw offers it for removal and changes nothing by itself",
                size(bytes)
            );
        }
    }

    fn incomplete(&self, left: &[Unfiled]) -> u8 {
        eprintln!(
            "{VERB}: incomplete: the filing of {} is not finished. Left as it is:",
            self.run
        );
        for u in left {
            eprintln!("  {u}");
        }
        eprintln!(
            "{VERB}: what is filed stays filed, and nothing is lost. Put right what each line names, then run: ns repair archive --shift {}",
            self.run
        );
        INCOMPLETE
    }

    /// Everything up to the move, under one hold of the site lock, so no other filing takes the
    /// archive folder's name and nothing filed is carried twice.
    fn carry_and_move(&self) -> Vec<Unfiled> {
        let whole = |why: String| vec![Unfiled::new(self.live.display().to_string(), why)];
        let _held = match drafts::hold_for(self.site, FILING_WAIT) {
            Ok(held) => held,
            Err(why) => return whole(why),
        };
        let left = self.recover_moves();
        if !left.is_empty() || !is_plain_folder(&self.live) {
            return left;
        }
        if let Some(who) = shift_folder::at_work(self.site, &self.live) {
            return whole(format!("{who}; let it end, or stop it with ns stop-shift"));
        }
        if let Err(e) = shift_folder::recover_records(self.site, &self.live, &self.filed) {
            return whole(format!("a record was left half changed: {e}"));
        }
        if let Err(e) = files::adopt_agents(self.site, self.run) {
            return whole(format!("its agents could not be moved into it: {e}"));
        }
        // The Builders' first: what they made is looked for in the shift's own branch.
        release_agents(self.site, &self.live);
        release_shift_worktree(self.site);
        crate::shift::shift_log::fold_outages(self.site);
        let mut left = self
            .site
            .path("receipts")
            .map_or_default(|dir| shift_folder::settle_receipts(&dir));
        left.extend(self.close_items());
        if !left.is_empty() {
            return left;
        }
        left.extend(self.carry(&self.live).0);
        if !left.is_empty() {
            return left;
        }
        // The filed items name the receipts they have by now.
        if let Some(list) = self.site.path("punch-list") {
            if let Err(e) = punch_file::link(&list) {
                return whole(format!("the links of its items could not be written: {e}"));
            }
        }
        // What somebody goes on writing here comes along with the folder and is carried from there,
        // where nobody writes any more.
        let left = self.filing().file();
        if left.is_empty() {
            println!(
                "{VERB}: filed the folder of {} as {}",
                self.run,
                self.filed.display()
            );
        }
        left
    }

    /// Close the items its owner said are done already or not needed, so no draft is made of them: what
    /// could not be closed. Items an earlier attempt closed stay as they are.
    fn close_items(&self) -> Vec<Unfiled> {
        let Some(list) = self.site.path("punch-list").filter(|l| is_plain_file(l)) else {
            return Vec::new();
        };
        let mut left = Vec::new();
        for (item, closing) in self.close {
            match punch_file::close_item(&list, item, *closing, self.date) {
                Ok(Some(label)) => {
                    let label = label.trim_end_matches('.');
                    println!("{VERB}: closed item {label} as {}", closing.words());
                }
                Ok(None) => {}
                Err(why) => left.push(Unfiled::new(format!("item {item}"), why)),
            }
        }
        left
    }

    /// Carry the open work of the shift's records in the folder `at`, and what is written to them
    /// meanwhile: what could not be carried, and what was written since the last pass.
    fn carry(&self, at: &Path) -> (Vec<Unfiled>, Vec<Unfiled>) {
        let id = self.source();
        let shift = self.shift(&id, at);
        let mut open = Vec::new();
        for _ in 0..PASSES {
            // A decision typed as a bullet in the parking lot gets a file of its own first.
            if at == self.live {
                if let Err(why) = decision_pages::shift_page(self.site) {
                    let lot = Unfiled::new(
                        at.display().to_string(),
                        format!("its parking lot could not be read: {why}"),
                    );
                    return (vec![lot], Vec::new());
                }
            }
            let carried = shift.carry();
            for line in &carried.lines {
                println!("{VERB}: {line}");
            }
            if !carried.failed.is_empty() {
                return (carried.failed, Vec::new());
            }
            open = match shift.open_work() {
                Ok(open) => open,
                Err(e) => return (vec![e], Vec::new()),
            };
            if open.is_empty() {
                break;
            }
        }
        let late = open
            .into_iter()
            .map(|what| Unfiled::new(what, "it was written while the shift was filed"))
            .collect();
        (Vec::new(), late)
    }

    /// Give a decision typed into the parking lot just before the folder moved back to the live
    /// side, where the next pass files it like any other.
    fn return_late_decisions(&self) -> Result<(), String> {
        let (Some(filed), Some(live)) =
            (self.in_filed("parking-lot"), self.site.path("parking-lot"))
        else {
            return Ok(());
        };
        if !is_plain_file(&filed) {
            return Ok(());
        }
        let why = |e: std::io::Error| format!("{}: {e}", filed.display());
        let text = crate::system::fs::read_to_string(&filed).map_err(why)?;
        let asked = asked_in(&text);
        if asked.is_empty() {
            return Ok(());
        }
        let mut left = text.clone();
        for bullet in &asked {
            left = left.replacen(bullet.as_str(), "", 1);
        }
        if let Some(dir) = live.parent() {
            crate::system::fs::create_dir_all(dir).map_err(why)?;
        }
        let mut back = format!("{}\n", asked.join("\n"));
        if !is_plain_file(&live) {
            back.insert_str(0, "# Parking lot\n\n---\n\n");
        }
        crate::system::write::append(&live, &back).map_err(why)?;
        match revise(&filed, text.as_bytes(), Some(left.as_bytes())).map_err(why)? {
            Revised::Done => Ok(()),
            Revised::Changed => Err(format!("{} is still being edited", filed.display())),
        }
    }

    /// Settle a move an earlier attempt left part way, so the folder is in one place.
    fn recover_moves(&self) -> Vec<Unfiled> {
        let Some(journals) = self.site.path("moves") else {
            return Vec::new();
        };
        match folder_move::recover(&journals) {
            Ok(done) => done
                .into_iter()
                .filter_map(|r| match r {
                    Recovered::Conflict { from, to } if from == self.live => Some(Unfiled::new(
                        from.display().to_string(),
                        format!(
                            "an interrupted move left a different copy at {}; both are kept: compare them, and delete the one that lacks records",
                            to.display()
                        ),
                    )),
                    _ => None,
                })
                .collect(),
            Err(e) => vec![Unfiled::new(
                journals.display().to_string(),
                format!("an interrupted move could not be settled: {e}"),
            )],
        }
    }

    /// Carries what was written between the last look at the open work and the move, which came along.
    fn carry_late(&self) -> Vec<Unfiled> {
        let mut left = Vec::new();
        if let Err(why) = self.return_late_decisions() {
            left.push(Unfiled::new(
                "a decision typed into the parking lot while it was filed",
                why,
            ));
        }
        let (unfiled, late) = self.carry(&self.filed);
        left.extend(unfiled);
        left.extend(late);
        if let Some(list) = self.in_filed("punch-list").filter(|l| is_plain_file(l)) {
            if let Err(e) = punch_file::home(&list) {
                left.push(Unfiled::new(
                    list.display().to_string(),
                    format!("its home page was not written: {e}"),
                ));
            }
        }
        left
    }

    /// What follows the move: the filed pages' links, the receipts index, the day the shift was
    /// archived, and the project's pages and records that name the shift. Doing it again changes
    /// nothing.
    fn settle(&self) -> Vec<Unfiled> {
        let mut left = Vec::new();
        let filed = self.filed.display().to_string();
        if !is_plain_folder(&self.filed) {
            return vec![Unfiled::new(
                filed,
                "neither this folder nor the live one is there; look for the shift's records by hand",
            )];
        }
        let _held = match drafts::hold_for(self.site, FILING_WAIT) {
            Ok(held) => held,
            Err(why) => return vec![Unfiled::new(filed, why)],
        };
        if let Err(e) = shift_folder::recover_records(self.site, &self.live, &self.filed) {
            return vec![Unfiled::new(
                filed,
                format!("a record was left half changed: {e}"),
            )];
        }
        if let Err(e) = self.filing().relink() {
            left.push(Unfiled::new(
                filed.as_str(),
                format!("the links of its pages could not be updated: {e}"),
            ));
        }
        if !self.leftover {
            left.extend(self.carry_late());
        }
        let mut note = |what: &str, why: String| left.push(Unfiled::new(what, why));
        if let Err((dir, why)) = self.index_receipts() {
            note(&dir.display().to_string(), why);
        }
        if let Err(why) = self.record_day() {
            note(&filed, why);
        }
        if let Err(why) = decision_pages::index_page(self.site) {
            note("the decisions index", why);
        }
        if let Err(why) = drafts::page_held(self.site) {
            note("the drafting table", why);
        }
        let root = self.site.state().root();
        let rel = |p: &Path| {
            p.strip_prefix(root)
                .map_or_default(crate::project::paths::shown)
        };
        if let Err(why) = trail::refresh(self.site, &[(rel(&self.live), rel(&self.filed))]) {
            note("the links to the shift's records", why);
        }
        left
    }

    /// Write the index of the filed receipts, when there are any.
    fn index_receipts(&self) -> Result<(), (PathBuf, String)> {
        let Some(dir) = self.in_filed("receipts").filter(|dir| dir.holds_folder()) else {
            return Ok(());
        };
        let open = self.unfinished_receipts(&dir);
        receipts_index::write_archive_index(self.site, &dir, &self.day(), &open)
            .map_err(|e| (dir, format!("its index was not written: {e}")))
    }

    /// Record today as the day the shift was archived. What a shift left behind when it was
    /// archived says nothing of the day that was.
    fn record_day(&self) -> Result<(), String> {
        if self.leftover {
            return Ok(());
        }
        archive::record_archived_on(&self.filed, &clock::today())
            .map_err(|e| format!("the day it was archived was not recorded: {e}"))
    }

    /// Where the shift's record `key` is in the filed folder.
    fn in_filed(&self, key: &str) -> Option<PathBuf> {
        self.site
            .layout()
            .relative(key, "")
            .map(|rel| self.filed.join(nightshift_domain::layout::filed_rel(&rel)))
    }

    /// The day the receipts index names.
    fn day(&self) -> String {
        receipts_index::shift_date_of(
            self.in_filed("punch-list").as_deref(),
            self.in_filed("shift-policy").as_deref(),
            self.in_filed("usage").as_deref(),
        )
    }

    /// The names of the filed receipts whose items were not done.
    fn unfinished_receipts(&self, receipts: &Path) -> Vec<String> {
        let list = self
            .in_filed("punch-list")
            .filter(|f| is_plain_file(f))
            .and_then(|f| crate::shift::punch_file::read(&f).ok())
            .unwrap_or_default();
        let ids: Vec<String> = nightshift_domain::punch::items(&list)
            .into_iter()
            .filter(|i| i.state != nightshift_domain::punch::ItemState::Ticked && !i.id.is_empty())
            .map(|i| format!("-{}.md", i.id))
            .collect();
        crate::record::named_files::files(receipts)
            .iter()
            .filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
            .filter(|n| ids.iter().any(|id| n.ends_with(id.as_str())))
            .collect()
    }
}
