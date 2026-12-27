//! Picking up where a shift ended: its punch list, its handover and its accounting.

use nightshift_infra::control::Left;

use super::{
    archive_journal, control, count_boxes, exists_or_link, fence, fs, gate_usage, records,
    restore_continued, shift_history, shift_records, state_dir, targets, usage, Main, PathBuf,
    PauseWhy, Restored, Verdicts,
};
use crate::watchman::WAIT_LOOK;

/// The markers a Start clears, in the order it names them.
pub(super) const CLEARED: [&str; 12] = [
    "stop",
    "stall",
    "notified",
    "ended",
    "session-end",
    "pulse",
    "mint-failed",
    "session",
    "armed",
    "watchman-tick",
    "lock",
    "idle-watch",
];

/// Whether a Start picks the shift of `site` up where it was left, keeping its readings, its policy
/// and its worktree: it ended with work still open, it was stopped, it is armed, or its readings
/// already charged an item that is still open.
pub(crate) fn picks_up(site: &nightshift_infra::site::Site) -> bool {
    let list = site
        .path("punch-list")
        .filter(|p| p.is_file())
        .and_then(|p| nightshift_infra::punch_file::read(&p).ok());
    let open_now = list.as_deref().map_or(0, |t| count_boxes(t, ' '));
    let plain = |key: &str| site.path(key).is_some_and(|p| state_dir::is_plain_file(&p));
    if plain("ended") {
        return open_now > 0;
    }
    let armed = site.path("armed").is_some_and(|a| a.is_file());
    plain("stop") || armed || (open_now > 0 && list.is_some_and(|t| usage::carries_open(site, &t)))
}

/// What a shift that goes on is told of the end that passed at `at`.
pub(crate) fn passed_deadline(at: i64) -> String {
    format!(
        "passed-deadline it passed at {}, so the shift goes on without one; its owner gives it a new one with ns start-shift --shift NAME --hours N, or --until TIME",
        nightshift_infra::deadline::spoken(at)
    )
}

pub(super) fn file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

impl Main<'_> {
    pub(super) fn punch_text(&self) -> Option<String> {
        self.site
            .path("punch-list")
            .filter(|p| p.is_file())
            .and_then(|p| nightshift_infra::punch_file::read(&p).ok())
    }

    pub(super) fn ended_id(&self) -> String {
        self.site
            .path("ended")
            .and_then(|e| records::field(&e, "shiftId"))
            .unwrap_or_default()
    }

    /// A shift that has ended, or was stopped with every item done, and whose list has no open item to
    /// go on with: its files stay as they are, for Archive, or for the owner to open a stopped item again.
    pub(super) fn run_finished(&self) -> bool {
        let site = &self.site;
        if self.o.dry_run || !site.keeps_shifts() || site.selected_shift().is_none() {
            return false;
        }
        // Its list has items, all of them ticked or halted, or it ended without any.
        let over = shift_history::done(site) || shift_history::unfinished(site) == Some(true);
        if !fence::site_paused(site) || !over {
            return false;
        }
        let punch = site.path("punch-list").unwrap_or_default();
        let link = fs::symlink_metadata(&punch).is_ok_and(|m| m.file_type().is_symlink());
        if link || (punch.exists() && !punch.is_file()) {
            return false;
        }
        self.punch_text().is_none_or(|t| count_boxes(&t, ' ') == 0)
    }

    /// Move aside the live readings as the ended shift's. A failure is named.
    pub(super) fn handover(&self, v: &Verdicts, id: &str) -> Option<PathBuf> {
        match usage::retire(&self.site, id) {
            Ok(dest) => dest,
            Err(e) => {
                eprintln!("start-preflight: {e}");
                v.warn(&format!(
                    "usage readings of shift {id} could not be set aside - {e}"
                ));
                None
            }
        }
    }

    /// Accounting follows the work: a finished list sets its readings aside, a continued one keeps
    /// them live. Returns whether the shift is continued.
    pub(super) fn accounting(&self, v: &Verdicts, cleared: &mut Vec<String>) -> bool {
        if picks_up(&self.site) {
            return true;
        }
        if let Some(d) = self.handover(v, &self.ended_id()) {
            cleared.push(format!("usage->{}", file_name(&d)));
        }
        false
    }

    /// A continued shift records where it broke off, keeps its item's time, comes back with its
    /// own policy and keeps its worktree.
    pub(super) fn continue_shift(&self, v: &mut Verdicts, last_activity: Option<i64>) {
        let site = &self.site;
        let readings = usage::dir(site)
            .is_some_and(|d| d.is_dir() && !nightshift_infra::conversation_size::is_alone_in(&d));
        // One that nobody stopped left its work when it was last seen at it.
        let left = last_activity.max(usage::last_pause(site));
        if let Some(at) = left.filter(|_| readings) {
            if let Err(e) = shift_history::pause(site, PauseWhy::BrokeOff, "", at) {
                v.warn(&format!(
                    "usage the pause before this Start was not recorded: {e}"
                ));
            }
        }
        let last_pause = usage::last_pause(site);
        if let Some(pause) = shift_history::read(site).open() {
            v.ok(&format!(
                "resume {} goes on in its own folder, paused since {}: {}",
                site.selected_shift().unwrap_or_default(),
                nightshift_infra::deadline::spoken(pause.from),
                pause.why.words()
            ));
        }
        let open_now = self.punch_text().map_or(0, |t| count_boxes(&t, ' '));
        if open_now > 0 && gate_usage::start(site, last_pause).is_err() {
            v.warn("usage the accounting baseline for this Start could not be recorded");
        }
        if site
            .path("ended")
            .is_some_and(|e| state_dir::is_plain_file(&e))
        {
            match restore_continued(site, &self.ended_id()) {
                Restored::From(src) => {
                    let shown = src
                        .strip_prefix(site.workspace())
                        .map_or_else(|_| src.display().to_string(), nightshift_infra::paths::shown);
                    v.ok(&format!(
                        "policy the continued shift resumes with the policy it ran with, from {shown}"
                    ));
                }
                Restored::Failed => v.warn("policy the continued shift's filed policy could not be brought back; this Start records start-defaults"),
                Restored::Nothing => {}
            }
        }
        if let Some(at) = nightshift_infra::deadline::in_force(site)
            .filter(|at| nightshift_infra::clock::epoch_now() >= *at)
        {
            v.warn(&passed_deadline(at));
        }
        if let Err(e) = nightshift_infra::deadline::lift_passed(site) {
            v.warn(&format!(
                "policy the passed deadline still stands in it: {e}"
            ));
        }
        self.budgets(v);
        if targets::shift_carry(site).is_err() {
            v.warn("worktree the continued shift could not keep its worktree record; the worktree step names what to do");
        }
    }

    /// Refuses a shift whose filing for good was begun: its open work may be in the project already.
    fn being_filed(&self, v: &mut Verdicts) -> Result<(), u8> {
        let run = self.site.selected_shift().unwrap_or_default();
        if !archive_journal::of(&self.site, &run).is_some_and(|j| j.whole) {
            return Ok(());
        }
        v.refuse(&format!(
            "filing {run} is being filed for good, and that was cut short"
        ));
        v.repair(&format!(
            "finish it with ns repair archive --shift {run}; its open items are then drafts of the project"
        ));
        Err(1)
    }

    /// The limits reached before the shift went on, read again: a budget the owner raised opens its
    /// item, and one still spent is named.
    fn budgets(&self, v: &Verdicts) {
        match shift_history::settle_budgets(&self.site) {
            Ok(spent) => {
                for label in spent {
                    v.warn(&format!("budget {label} is open and has spent its hard budget, so only its wrap-up is allowed; raise its Budget line to have it worked"));
                }
            }
            Err(e) => v.warn(&format!(
                "budget the limits reached earlier could not be read again: {e}"
            )),
        }
    }

    /// Refuses while a recorded watchman runs on, or may: it would bring the shift's worker back
    /// beside this Start's.
    fn watchman_left(&self, v: &mut Verdicts, left: &Left) {
        let stop = fence::shift_command(&self.site, "stop-shift");
        match left {
            Left::Unverified => {
                v.refuse(
                    "watchman a recorded watchman pid could not be verified, so it was left running",
                );
                v.repair("pause the shift with ns stop-shift, then start again");
            }
            Left::Unseen(why) => {
                v.refuse(&format!(
                    "watchman {why}, and it may be bringing this shift back"
                ));
                v.repair(&format!(
                    "leave the shift to it, or pause the shift with {stop}, wait {WAIT_LOOK} seconds for the watchman to obey, and start again"
                ));
                v.repair(&format!(
                    "if Start still refuses then, the watchman is gone and only its record is left: run {stop} in a terminal of your own, which clears it, and start again"
                ));
            }
        }
    }

    /// Clear what the last shift left, hand its readings over, and reset the lease.
    pub(super) fn reset(&mut self, v: &mut Verdicts) -> Result<(), u8> {
        self.being_filed(v)?;
        let keep = self.run_finished();
        self.keep_finished = keep;
        if keep {
            v.ok("markers kept");
            return Ok(());
        }
        if self.o.dry_run {
            v.ok("markers dry-run");
            v.ok("lease dry-run");
            return Ok(());
        }
        if let Err(left) = control::stop_watchman(&self.site) {
            self.watchman_left(v, &left);
            return Err(1);
        }
        let last_activity = shift_records::pulse_epoch(&self.site);
        let mut cleared: Vec<String> = CLEARED
            .iter()
            .filter_map(|k| self.site.path(k))
            .filter(|p| exists_or_link(p))
            .map(|p| file_name(&p))
            .collect();
        if self.accounting(v, &mut cleared) {
            self.continue_shift(v, last_activity);
        }
        self.drop_marker("stop");
        control::drop_runtime_markers(&self.site);
        if fence::deadline_passed(&self.site) {
            self.drop_marker("deadline");
            cleared.push("deadline".to_owned());
        }
        if let Some(parent) = self
            .site
            .path("armed")
            .and_then(|a| a.parent().map(PathBuf::from))
        {
            if let Err(e) = fs::create_dir_all(&parent) {
                eprintln!("start-preflight: {} was not created: {e}", parent.display());
            }
        }
        let shown = if cleared.is_empty() {
            "none".to_owned()
        } else {
            cleared.join(" ")
        };
        v.ok(&format!("markers {shown}"));
        v.ok("lease reset");
        Ok(())
    }

    /// Removes the marker the layout names `key`, naming one that stays.
    pub(super) fn drop_marker(&self, key: &str) {
        if let Some(path) = self.site.path(key) {
            if let Err(e) = nightshift_infra::write::drop_path(&path) {
                eprintln!("start-preflight: {} was not removed: {e}", path.display());
            }
        }
    }
}
