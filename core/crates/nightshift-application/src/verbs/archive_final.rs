//! Filing a whole shift: its open work carried to the project, then its folder moved into the
//! archive. Every step finds what an earlier, interrupted attempt already did and goes on from
//! there, so the same filing can be tried until nothing is left.

use std::path::{Path, PathBuf};

use nightshift_infra::archive_files as files;
use nightshift_infra::archive_journal;
use nightshift_infra::carry_forward::{Shift, Unfiled};
use nightshift_infra::folder_move::{self, Recovered};
use nightshift_infra::shift_folder::{self, Filing};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::{is_plain_file, is_plain_folder};
use nightshift_infra::{decision_pages, drafts, plans, receipts_index, trail};

use super::archive_receipts::{release_agents, release_shift_worktree, VERB};

/// The exit status of a filing that left something where it was: nothing is lost, and the same
/// filing can be finished.
pub(super) const INCOMPLETE: u8 = 4;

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
}

impl Whole<'_> {
    /// What the shift's records are told apart by in the project: its id, or for a shift with
    /// none, the identity of its plan, or its folder's name.
    fn source(&self) -> String {
        if !self.shift_id.is_empty() && self.shift_id != "unknown" {
            return self.shift_id.to_owned();
        }
        self.site
            .path("shift-identity")
            .and_then(|f| plans::identity_at(&f))
            .map_or_else(|| self.run.to_owned(), |i| i.id)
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
        self.shift(&id).open_work()
    }

    fn shift<'a>(&'a self, id: &'a str) -> Shift<'a> {
        Shift {
            site: self.site,
            id,
            name: self.run,
            live: &self.live,
            filed: &self.filed,
            date: self.date,
        }
    }

    /// File the shift: 0 when its folder is in the archive and nothing is left, else
    /// [`INCOMPLETE`], with what is left and why.
    pub(super) fn file(&self) -> u8 {
        let left = if is_plain_folder(&self.live) {
            self.carry_and_move()
        } else {
            Vec::new()
        };
        if !left.is_empty() {
            return self.incomplete(&left);
        }
        let left = self.settle();
        if !left.is_empty() {
            return self.incomplete(&left);
        }
        archive_journal::close(self.site, self.run);
        println!("{}", self.filed.display());
        0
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
        if let Err(e) = files::adopt_agents(self.site, self.run) {
            return whole(format!("its agents could not be moved into it: {e}"));
        }
        release_shift_worktree(self.site);
        release_agents(self.site.workspace(), &self.live);
        let _held = match drafts::hold(self.site) {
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
        // A decision typed as a bullet in the parking lot gets a file of its own first.
        if let Err(why) = decision_pages::shift_page(self.site) {
            return whole(format!("its parking lot could not be read: {why}"));
        }
        let id = self.source();
        let shift = self.shift(&id);
        let mut left = self
            .site
            .path("receipts")
            .map_or_default(|dir| shift_folder::settle_receipts(&dir));
        let carried = shift.carry();
        for line in &carried.lines {
            println!("{VERB}: {line}");
        }
        left.extend(carried.failed);
        if left.is_empty() {
            match shift.open_work() {
                Ok(open) => left
                    .extend(open.into_iter().map(|what| {
                        Unfiled::new(what, "it was written while the shift was filed")
                    })),
                Err(e) => left.push(e),
            }
        }
        if !left.is_empty() {
            return left;
        }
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

    /// What follows the move: the filed pages' links, the receipts index, and the project's pages
    /// and records that name the shift. Doing it again changes nothing.
    fn settle(&self) -> Vec<Unfiled> {
        let mut left = Vec::new();
        let filed = self.filed.display().to_string();
        if !is_plain_folder(&self.filed) {
            return vec![Unfiled::new(
                filed,
                "neither this folder nor the live one is there; look for the shift's records by hand",
            )];
        }
        let mut note = |what: &str, why: String| left.push(Unfiled::new(what, why));
        if let Err(e) = self.filing().relink() {
            note(
                &filed,
                format!("the links of its pages could not be updated: {e}"),
            );
        }
        let receipts = self.in_filed("receipts").filter(|dir| dir.is_dir());
        if let Some(dir) = receipts {
            let open = self.unfinished_receipts(&dir);
            if let Err(e) = receipts_index::write_archive_index(&dir, &self.day(), &open) {
                note(
                    &dir.display().to_string(),
                    format!("its index was not written: {e}"),
                );
            }
        }
        if let Err(why) = decision_pages::index_page(self.site) {
            note("the decisions index", why);
        }
        if let Err(why) = drafts::hold(self.site).and_then(|_held| drafts::page_held(self.site)) {
            note("the drafting table", why);
        }
        let root = self.site.state().root();
        let rel = |p: &Path| {
            p.strip_prefix(root)
                .map_or_default(|r| r.to_string_lossy().replace('\\', "/"))
        };
        if let Err(why) = trail::refresh(self.site, &[(rel(&self.live), rel(&self.filed))]) {
            note("the links to the shift's records", why);
        }
        left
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
            .and_then(|f| std::fs::read_to_string(f).ok())
            .unwrap_or_default();
        let ids: Vec<String> = nightshift_domain::punch::items(&list)
            .into_iter()
            .filter(|i| i.state != nightshift_domain::punch::ItemState::Ticked && !i.id.is_empty())
            .map(|i| format!("-{}.md", i.id))
            .collect();
        nightshift_infra::named_files::files(receipts)
            .iter()
            .filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
            .filter(|n| ids.iter().any(|id| n.ends_with(id.as_str())))
            .collect()
    }
}
