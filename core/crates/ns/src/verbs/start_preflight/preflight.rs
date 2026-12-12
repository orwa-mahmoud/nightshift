//! The preflight phase: everything before `.shift-armed`. Each section prints its verdicts; a
//! refusal ends the phase where the shell's does.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch::count_boxes;
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::fence::{self, Fence};
use nightshift_infra::policy_write::{restore_continued, Restored};
use nightshift_infra::process::{recorded, Alive};
use nightshift_infra::rules_check::{self, Check};
use nightshift_infra::site::Site;
use nightshift_infra::verdicts::Verdicts;
use nightshift_infra::work_mode::{propose, WorkMode};
use nightshift_infra::work_target::{work_mode, work_target, TargetError};
use nightshift_infra::{
    archive, control, gate_usage, lease, prefs, receipts, records, run_page, setup, shift_records,
    state_dir, usage, work_target as targets,
};

use super::Opts;

/// What the sections read and what the earlier ones resolved.
pub struct Main<'a> {
    pub site: Site,
    pub o: &'a Opts,
    pub mode: Option<WorkMode>,
    pub target: Option<PathBuf>,
    /// The folder the last shift filed into, read before its ending marker is cleared.
    pub ended_group: Option<PathBuf>,
    /// The folder the host opened.
    pub host_root: PathBuf,
    /// A finished run whose files stay for Archive.
    pub keep_finished: bool,
    /// Whether the rules read.
    pub rules_ok: bool,
    /// Whether tonight's snapshot was set aside.
    pub shelved: std::cell::Cell<bool>,
}

fn exists_or_link(p: &std::path::Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

fn state_version(site: &Site, kind: StateKind) -> String {
    match kind {
        StateKind::Current => LAYOUT_VERSION.to_string(),
        _ => site
            .path("state-version")
            .filter(|p| p.is_file())
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|t| t.lines().next().unwrap_or("").replace('\r', ""))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "0".to_owned()),
    }
}

fn layout_note(version: &str) -> &'static str {
    if matches!(version, "0" | "1") {
        "keeps every state file at the top of .nightshift/"
    } else {
        "keeps the shift's own files beside the shared ones, not in a run folder"
    }
}

impl Main<'_> {
    fn state(&self, v: &mut Verdicts) {
        let kind = state_dir::kind(self.site.workspace());
        match kind {
            StateKind::Current => v.ok(&format!(
                "state-version {} (current)",
                state_version(&self.site, kind)
            )),
            StateKind::Legacy => {
                let ver = state_version(&self.site, kind);
                v.ok(&format!("state-version {ver} (legacy)"));
                v.warn(&format!(
                    "state-version {ver} {} - Doctor offers the move to version {LAYOUT_VERSION}, previewed by ns migrate-state and made only with --apply",
                    layout_note(&ver)
                ));
            }
            other => {
                v.refuse(&format!("state-version {}", refuse_message(other)));
                v.repair(
                    "Setup or Doctor repairs the marker with migrate-state; Start never writes it",
                );
            }
        }
    }

    fn plan_room(&self, v: &mut Verdicts) {
        let Some(room) = self
            .site
            .path("plan-room")
            .filter(|p| state_dir::is_plain_file(p))
        else {
            return;
        };
        let bound = nightshift_infra::records::first_line(&room)
            .unwrap_or_default()
            .replace('\r', "");
        let tail = if bound.is_empty() {
            String::new()
        } else {
            format!(", bound to conversation {bound}")
        };
        v.refuse(&format!(
            "plan-room the plan room is open{tail}, and a shift never arms over it"
        ));
    }

    /// One run with open work is the run; several are listed and refused.
    fn select_run(&mut self, v: &mut Verdicts) -> Result<(), u8> {
        if v.refused
            || super::super::named_run().is_some_and(|r| !r.is_empty())
            || !self.site.keeps_runs()
        {
            return Ok(());
        }
        let layout = self.site.layout();
        let mut facts = Vec::new();
        let mut open_run = String::new();
        for run in nightshift_domain::layout::runs(self.site.state()) {
            if layout.helper_field(&run, "parent").is_some() {
                continue;
            }
            let site = self.site.for_run(&run);
            let open = site
                .path("punch-list")
                .filter(|p| state_dir::is_plain_file(p))
                .and_then(|p| fs::read_to_string(p).ok())
                .map_or(0, |t| count_boxes(&t, ' '));
            if open == 0 {
                continue;
            }
            facts.push(format!(
                "run {run}: {}, {open} open",
                run_page::run_state(&site)
            ));
            open_run = run;
        }
        match facts.len() {
            0 => Ok(()),
            1 => {
                v.ok(&facts[0]);
                self.site = self.site.for_run(&open_run);
                Ok(())
            }
            _ => {
                for f in &facts {
                    v.ok(f);
                }
                v.refuse("run-selection named runs have open work; choose a run before arming");
                Err(1)
            }
        }
    }

    fn work_mode(&mut self, v: &mut Verdicts) {
        let Some(mode) = work_mode(&self.site) else {
            v.refuse("work-mode malformed - the site is unusable until Setup rewrites it");
            v.repair("run Setup to record repository or artifact as one word");
            return;
        };
        self.mode = Some(mode);
        v.ok(&format!("work-mode {}", mode.as_str()));
        let recorded = self
            .site
            .path("work-mode")
            .and_then(|p| fs::metadata(p).ok())
            .is_some_and(|m| m.len() > 0);
        if !recorded && matches!(propose(self.site.workspace()), Ok(WorkMode::Artifact)) {
            v.refuse("work-mode unset and Setup would propose artifact");
            v.repair("run Setup to record artifact mode; never git init a notes folder to make it a repository");
        }
        if mode == WorkMode::Artifact {
            let dir = receipts::dir(&self.site);
            if exists_or_link(&dir) && !state_dir::is_plain_folder(&dir) {
                v.refuse("receipts artifact receipts path exists but is not a usable directory");
                v.repair(&format!(
                    "replace {} with a real directory so receipts can land",
                    dir.display()
                ));
            }
        }
    }

    fn work_target(&mut self, v: &mut Verdicts) {
        let ws = self.site.workspace().to_path_buf();
        match work_target(&self.site) {
            Ok(target) => {
                v.ok(&format!("work-target {}", target.display()));
                if !self.o.dry_run && target != ws && target.is_dir() {
                    let linked =
                        nightshift_infra::workspace::workspace_root(&target).is_ok_and(|w| w == ws);
                    if !linked {
                        if let Err(e) = setup::record_workspace_link(&target, &ws) {
                            eprintln!(
                                "start-preflight: the work target's link was not written: {e}"
                            );
                        }
                    }
                }
                self.target = Some(target);
            }
            Err(TargetError::Scratch) => {
                v.refuse("work-target resolves to a disposable scratch path");
                v.repair("open the project from a persistent folder or Git repository, then run Setup there");
            }
            Err(TargetError::Ambiguous) => {
                v.refuse(&format!(
                    "work-target cannot be resolved from {} - several child repositories hold one",
                    ws.display()
                ));
                v.repair("run Setup to record one work target; several child repositories make the choice ambiguous and Nightshift never guesses");
            }
            Err(TargetError::Unresolved) => {
                if self
                    .site
                    .path("work-target")
                    .is_some_and(|p| exists_or_link(&p))
                {
                    v.refuse(&format!("work-target cannot be resolved from {} - the recorded target is not a usable folder", ws.display()));
                    v.repair("run Setup to record the work target again");
                } else {
                    v.refuse(&format!("work-target no Git repository at {} or in one immediate child folder, and none is recorded", ws.display()));
                    v.repair("open the project from its Git checkout, or link the workspace where the shift lives with ns link-workspace; run Setup here only to start a new site");
                }
            }
        }
    }

    /// What the owner left uncommitted beside a shift with no worktree of its own. Read-only.
    fn tree(&self, v: &mut Verdicts) {
        let (Some(target), Some(WorkMode::Repository)) = (&self.target, self.mode) else {
            return;
        };
        let isolation = prefs::pref(&self.site, "shift", "isolation");
        if !(isolation.is_empty() || isolation == "none") {
            return;
        }
        let Ok(out) = Command::new("git")
            .arg("-C")
            .arg(target)
            .args([
                "status",
                "--porcelain",
                "--",
                ".",
                ":(exclude).nightshift",
                ":(exclude).nightshift-link",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            return;
        };
        if !out.status.success() {
            return;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let lines: Vec<&str> = text.split_terminator('\n').collect();
        let untracked = lines.iter().filter(|l| l.starts_with("??")).count();
        let modified = lines
            .iter()
            .filter(|l| !l.is_empty() && !l.starts_with('?'))
            .count();
        if modified == 0 && untracked == 0 {
            v.ok(&format!(
                "tree clean - no uncommitted changes in {}",
                target.display()
            ));
        } else {
            v.warn(&format!("tree {modified} modified and {untracked} untracked path(s) in {} while shift.isolation is none - the shift works beside them", target.display()));
        }
    }
}

impl Main<'_> {
    /// One shift, one agent: a live session, a live lease holder or a recovering watchman refuse.
    fn ownership(&self, v: &mut Verdicts) -> Result<bool, u8> {
        let site = &self.site;
        let lease_file = site.path("lease").unwrap_or_default();
        let lease = lease::load(site);
        let lease_valid = lease.is_some();
        if exists_or_link(&lease_file) && !lease_valid {
            v.refuse("lease malformed - ownership cannot be proven, so this is unowned state");
            v.repair("issue STOP, then run ns stop-shift in a terminal and start again; never edit or delete .shift-lease by hand");
            v.repair("if the lease is still unowned after that, reset it yourself with: bash -c '. \"$NIGHTSHIFT_PLUGIN_ROOT/lib/lib.sh\"; ns_lease_reset_stale \"$NIGHTSHIFT_WORKSPACE/.nightshift\"' - a false result is a refusal, not permission to delete the lease directly");
        }
        let paused = fence::site_paused(site);
        if shift_records::session_present(site) {
            let pid: String = shift_records::session_line(site, 3)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            let start = shift_records::session_line(site, 4);
            let host = shift_records::session_host(site);
            let alive = (!pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()))
                .then(|| recorded(&pid, &start));
            if !paused && alive == Some(Alive::Yes) {
                v.refuse(&format!(
                    "session an agent is already working this punch list on {host}"
                ));
                v.repair("ask Nightshift for status, or pause it with ns stop-shift before starting a second shift");
                v.repair("if that shift is already stopped, clear the leftover session with ns reset-shift");
            } else if !paused && matches!(alive, Some(Alive::Unknown | Alive::Invalid)) {
                v.refuse("session process-evidence-unavailable - a pid that kill -0 cannot classify is not a dead session");
                v.repair("run Start from a shell that can see the recorded process, or pause the shift with ns stop-shift");
                v.repair("if that shift is already stopped, clear the leftover session with ns reset-shift");
            }
        }
        if let Some(l) = lease
            .as_ref()
            .filter(|l| !paused && fence::lease_pid_live(l))
        {
            v.refuse(&format!(
                "lease a live process holds generation {} of this shift",
                l.generation
            ));
            v.repair("wait for that worker to exit, or pause the shift with ns stop-shift");
            v.repair(
                "if that shift is already stopped, clear the leftover session with ns reset-shift",
            );
        }
        if fence::reason_code(site) == "clock-out-failed"
            && lease.as_ref().is_some_and(|l| l.nonce.is_empty())
        {
            v.warn("lease terminal clock-out failed without releasing the shift - reopen the recorded conversation rather than resetting the lease");
        }
        let open = site
            .path("punch-list")
            .filter(|p| state_dir::is_plain_file(p))
            .and_then(|p| fs::read_to_string(p).ok())
            .map_or(0, |t| count_boxes(&t, ' '));
        let watchman_live = site
            .path("watchman")
            .and_then(|p| control::pidfile(&p))
            .is_some_and(|[pid, start, _, _]| {
                !pid.is_empty()
                    && pid.bytes().all(|b| b.is_ascii_digit())
                    && recorded(&pid, &start) == Alive::Yes
            });
        let armed = site.path("armed").is_some_and(|a| a.is_file());
        if watchman_live && armed && open > 0 {
            v.refuse("watchman a live watchman is recovering this shift, including between recovery attempts");
            v.repair("ask Nightshift for status, or pause it with ns stop-shift; never kill that watchman as stale");
            v.repair(&format!(
                "if you cannot run that, write the marker yourself with: touch \"{}\" - the watchman then stands down at its next Stop event",
                site.path("stop").unwrap_or_default().display()
            ));
        }
        if v.refused {
            return Err(1);
        }
        Ok(lease_valid)
    }

    /// The cross-host handoff: a prior worker must be fenced before this one takes over.
    fn handoff(&self, v: &mut Verdicts, lease_valid: bool) -> Result<(), u8> {
        if lease_valid {
            match fence::check(&self.site) {
                Fence::Proceed => v.ok(
                    "fence takeover allowed - the prior worker is fenced and no duplicate is live",
                ),
                Fence::Refuse => {
                    v.refuse("fence the on-disk fence does not permit takeover");
                    v.repair("pause the shift with ns stop-shift, then start again");
                }
                Fence::Unavailable => {
                    v.refuse("fence the on-disk fence is missing or unreadable");
                    v.repair("pause the shift with ns stop-shift, then start again");
                }
            }
        } else {
            v.ok("fence no prior worker to fence");
        }
        if v.refused {
            return Err(1);
        }
        if fence::start_refuse_reason(&self.site).is_some() {
            v.refuse(
                "control a paused shift with an expired deadline does not get a silent new budget",
            );
            v.repair("run Reset then Start, or write the new UNIX epoch yourself; never clear STOP and never invent a time budget");
            return Err(1);
        }
        Ok(())
    }
}

/// The markers a Start clears, in the order it names them.
const CLEARED: [&str; 12] = [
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

fn file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Main<'_> {
    fn punch_text(&self) -> Option<String> {
        self.site
            .path("punch-list")
            .filter(|p| p.is_file())
            .and_then(|p| fs::read_to_string(p).ok())
    }

    fn ended_id(&self) -> String {
        self.site
            .path("ended")
            .and_then(|e| records::field(&e, "shiftId"))
            .unwrap_or_default()
    }

    /// A run that has ended and whose list has no open and no stopped item: its files stay for
    /// Archive to file.
    fn run_finished(&self) -> bool {
        let site = &self.site;
        if self.o.dry_run || !site.keeps_runs() || site.selected_run().is_none() {
            return false;
        }
        if !site
            .path("ended")
            .is_some_and(|e| state_dir::is_plain_file(&e))
        {
            return false;
        }
        let punch = site.path("punch-list").unwrap_or_default();
        let link = fs::symlink_metadata(&punch).is_ok_and(|m| m.file_type().is_symlink());
        if link || (punch.exists() && !punch.is_file()) {
            return false;
        }
        self.punch_text()
            .is_none_or(|t| count_boxes(&t, ' ') == 0 && count_boxes(&t, '-') == 0)
    }

    /// Copy (`keep`) or move aside the live readings as the ended shift's. A failure is named.
    fn handover(&self, v: &Verdicts, keep: bool, id: &str) -> Option<PathBuf> {
        let done = if keep {
            usage::snapshot(&self.site, id)
        } else {
            usage::retire(&self.site, id)
        };
        match done {
            Ok(dest) => dest,
            Err(e) => {
                eprintln!("start-preflight: {e}");
                let verb = if keep { "kept" } else { "set aside" };
                v.warn(&format!(
                    "usage readings of shift {id} could not be {verb} - {e}"
                ));
                None
            }
        }
    }

    /// Accounting follows the work: a finished list sets its readings aside, a continued one keeps
    /// them live. Returns whether the shift is continued.
    fn accounting(&self, v: &Verdicts, cleared: &mut Vec<String>, was_armed: bool) -> bool {
        let site = &self.site;
        let open_now = self.punch_text().map_or(0, |t| count_boxes(&t, ' '));
        let id = self.ended_id();
        let plain = |key: &str| site.path(key).is_some_and(|p| state_dir::is_plain_file(&p));
        let aside = |cleared: &mut Vec<String>| {
            if let Some(d) = self.handover(v, false, &id) {
                cleared.push(format!("usage->{}", file_name(&d)));
            }
        };
        if plain("ended") {
            if open_now > 0 {
                if let Some(d) = self.handover(v, true, &id) {
                    cleared.push(format!("usage=>{}", file_name(&d)));
                }
                return true;
            }
            aside(cleared);
            return false;
        }
        if plain("stop") || was_armed {
            return true;
        }
        if open_now > 0
            && self
                .punch_text()
                .is_some_and(|t| usage::carries_open(site, &t))
        {
            return true;
        }
        aside(cleared);
        false
    }

    /// A continued shift records where it broke off, keeps its item's time, comes back with its
    /// own policy and keeps its worktree.
    fn continue_shift(&self, v: &mut Verdicts, last_activity: Option<i64>) {
        let site = &self.site;
        let mut last_pause = usage::last_pause(site);
        let readings = usage::dir(site).is_some_and(|d| d.is_dir());
        if let Some(at) = last_activity.filter(|a| readings && *a > last_pause.unwrap_or(0)) {
            if usage::pause(
                site,
                "the shift broke off here and Start resumed it",
                Some(at),
            )
            .is_ok()
            {
                last_pause = Some(at);
            }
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
                        .map_or_else(|_| src.display().to_string(), |r| r.display().to_string());
                    v.ok(&format!(
                        "policy the continued shift resumes with the policy it ran with, from {shown}"
                    ));
                }
                Restored::Failed => v.warn("policy the continued shift's filed policy could not be brought back; this Start records start-defaults"),
                Restored::Nothing => {}
            }
        }
        if targets::shift_carry(site).is_err() {
            v.warn("worktree the continued shift could not keep its worktree record; the worktree step names what to do");
        }
    }

    /// Clear what the last shift left, hand its readings over, and reset the lease.
    fn reset(&mut self, v: &mut Verdicts) -> Result<(), u8> {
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
        if control::stop_watchman(&self.site).is_err() {
            v.refuse(
                "watchman a recorded watchman pid could not be verified, so it was left running",
            );
            v.repair("pause the shift with ns stop-shift, then start again");
            return Err(1);
        }
        self.ended_group = archive::group_if_claimed(&self.site, &self.ended_id());
        let last_activity = shift_records::pulse_epoch(&self.site);
        let was_armed = self.site.path("armed").is_some_and(|a| a.is_file());
        let mut cleared: Vec<String> = CLEARED
            .iter()
            .filter_map(|k| self.site.path(k))
            .filter(|p| exists_or_link(p))
            .map(|p| file_name(&p))
            .collect();
        if self.accounting(v, &mut cleared, was_armed) {
            self.continue_shift(v, last_activity);
        }
        if let Some(stop) = self.site.path("stop") {
            if let Err(e) = control::drop_path(&stop) {
                eprintln!("start-preflight: {} was not removed: {e}", stop.display());
            }
        }
        control::drop_runtime_markers(&self.site);
        if fence::deadline_passed(&self.site) {
            if let Some(d) = self.site.path("deadline") {
                if let Err(e) = control::drop_path(&d) {
                    eprintln!("start-preflight: {} was not removed: {e}", d.display());
                }
            }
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
}

/// The shipped rules template, written when a site has no rules file.
const RULES_TEMPLATE: &str =
    include_str!("../../../../../../plugins/nightshift/config/nightshift-rules-template.json");

/// The ask tools whose policy the rules must state.
const ASK_TOOLS: [&str; 3] = ["AskUserQuestion", "request_user_input", "AskQuestion"];

impl Main<'_> {
    fn log(&self, line: &str) {
        if let Err(e) = nightshift_infra::shift_log::append(&self.site, line) {
            eprintln!("start-preflight: the shift log was not written: {e}");
        }
    }

    /// The rules read strictly, or are written from the template when the file is missing.
    fn rules_readable(&self, v: &mut Verdicts) -> bool {
        let rules = self.site.path("rules").unwrap_or_default();
        match rules_check::check(&self.site) {
            Check::Readable => {
                v.ok("rules readable");
                true
            }
            Check::Broken(reason) => {
                v.refuse(&format!(
                    "rules rules.json is not the accepted shape: {reason}"
                ));
                v.repair(&format!(
                    "fix that named reason in {} or re-run Setup; never half-apply a broken file",
                    rules.display()
                ));
                false
            }
            Check::Missing if exists_or_link(&rules) => {
                v.refuse("rules rules.json is missing");
                v.repair("run Setup and accept the shipped rules template");
                false
            }
            Check::Missing if self.o.dry_run => {
                v.warn("rules rules.json is missing - would write it from the shipped template");
                false
            }
            Check::Missing => {
                let wrote = rules
                    .parent()
                    .is_some_and(|d| fs::create_dir_all(d).is_ok())
                    && fs::write(&rules, RULES_TEMPLATE).is_ok()
                    && rules_check::check(&self.site) == Check::Readable;
                if wrote {
                    v.warn("rules rules.json is missing - wrote it from the shipped template");
                    self.log("rules: rules.json was missing - wrote it from the shipped template");
                    v.ok("rules readable");
                    true
                } else {
                    if let Err(e) = fs::remove_file(&rules) {
                        if e.kind() != std::io::ErrorKind::NotFound {
                            eprintln!("start-preflight: {} was not removed: {e}", rules.display());
                        }
                    }
                    v.refuse("rules rules.json is missing");
                    v.repair("run Setup and accept the shipped rules template");
                    false
                }
            }
        }
    }

    /// The member settings the run selected, checked again: the file may have changed in Git.
    fn member_settings(&self, v: &mut Verdicts) {
        let Some(record) = self.site.path("member-settings").filter(|p| p.is_file()) else {
            return;
        };
        let name = records::first_line(&record).unwrap_or_default();
        let problems = rules_check::member_problems(&self.site, &name);
        if problems.is_empty() {
            v.ok(&format!(
                "settings settings/{name}.json over the team's rules.json"
            ));
        } else {
            v.refuse(&format!("settings {name} cannot be used for this run"));
            for p in problems {
                println!("explain {p}");
            }
            v.repair(&format!("fix settings/{name}.json"));
        }
    }

    /// The watchman's cadence and prompts, the knobs a plugin update brought, the ask tools.
    fn watch_settings(&self, v: &mut Verdicts) {
        let env = |name: &str| std::env::var(name).ok();
        let minutes = rules_check::rule(
            &self.site,
            "watchMinutes",
            env("NIGHTSHIFT_WATCH").as_deref(),
        );
        let minutes: u64 = if minutes.bytes().all(|b| b.is_ascii_digit()) {
            minutes.parse().unwrap_or(0)
        } else {
            0
        };
        if minutes > 0 {
            v.ok(&format!("watch-minutes {minutes}"));
            let ws = self.site.workspace().display().to_string();
            let run = self.site.selected_run().unwrap_or_default();
            let expand = |text: String| {
                nightshift_domain::layout::expand_injected(
                    self.site.table(),
                    &ws,
                    nightshift_domain::layout::layout_version(self.site.state()),
                    &run,
                    &text,
                )
            };
            for (key, var, injected) in [
                ("watchRetrySeconds", "NIGHTSHIFT_WATCH_RETRY", false),
                ("revivalPrompt", "NIGHTSHIFT_REVIVAL_PROMPT", true),
                ("freshRevivalPrompt", "NIGHTSHIFT_FRESH_PROMPT", true),
            ] {
                let value = rules_check::rule(&self.site, key, env(var).as_deref());
                let value = if injected { expand(value) } else { value };
                if value.is_empty() {
                    v.refuse(&format!(
                        "rules {key} is empty, so the watchman would refuse to arm"
                    ));
                    v.repair(&format!(
                        "restore {key} from the shipped rules template with Setup"
                    ));
                }
            }
        } else {
            v.ok("watch-minutes 0 (watchman disarmed)");
        }
        let rules = self.site.path("rules").unwrap_or_default();
        let present = rules_check::keys(&rules);
        let mut new_keys: Vec<String> = Vec::new();
        for row in nightshift_domain::rules::scan(RULES_TEMPLATE).unwrap_or_default() {
            if !row.p1.is_empty() && !present.contains(&row.p1) && !new_keys.contains(&row.p1) {
                new_keys.push(row.p1);
            }
        }
        for tool in ASK_TOOLS {
            if !matches!(rules_check::tool_state(&rules, tool), "allow" | "deny") {
                v.warn(&format!("rules toolDeny.{tool} has no explicit policy and must be repaired with Setup before that ask tool can run; a non-empty value denies, an empty value allows"));
            }
        }
        if !new_keys.is_empty() {
            v.warn(&format!(
                "rules a plugin update brought knobs this file lacks: {} - review them with Setup; Start never adds them",
                new_keys.join(" ")
            ));
        }
    }

    fn rules(&mut self, v: &mut Verdicts) {
        self.rules_ok = self.rules_readable(v);
        if self.rules_ok {
            self.member_settings(v);
            self.watch_settings(v);
        }
    }
}

impl Main<'_> {
    /// An interrupted install must be proven recoverable before a shift arms over it.
    fn provisioning(&self, v: &mut Verdicts) {
        let tx = self.site.path("provision-transaction").unwrap_or_default();
        if !exists_or_link(&tx) {
            v.ok("provision none pending");
            return;
        }
        let line = nightshift_infra::provision::diagnose(&self.site).unwrap_or_default();
        if line.split('\t').next() == Some("provable") {
            v.ok("provision an interrupted install is proven recovered");
        } else {
            v.refuse("provision an interrupted install cannot be proven recovered");
            v.repair(&format!(
                "{} and {}/, restore by hand or run ns provision rollback after fixing the target, then Start again",
                self.site.name("provision-transaction"),
                self.site.name("provision-baseline")
            ));
        }
    }
}

impl Main<'_> {
    /// Move the live snapshot beside itself under a dated name; a link stays where it is.
    fn aside_policy(&self) -> Option<PathBuf> {
        let policy = self.site.path("shift-policy")?;
        if !state_dir::is_plain_file(&policy) {
            return None;
        }
        let stamp = nightshift_infra::clock::file_stamp();
        let dir = policy.parent()?;
        let mut dest = dir.join(format!("shift-policy.{stamp}.json"));
        let mut n = 2;
        while exists_or_link(&dest) {
            dest = dir.join(format!("shift-policy.{stamp}-{n}.json"));
            n += 1;
            if n > 1000 {
                return None;
            }
        }
        fs::rename(&policy, &dest).ok()?;
        Some(dest)
    }

    /// Set a snapshot aside and arm from the rules. `what` is the warning before the clause that
    /// says where it went, `logged` the shift log's wording of it.
    fn shelve(&self, v: &mut Verdicts, what: &str, logged: &str, next: &str, repair: &str) {
        if self.o.dry_run {
            self.shelved.set(true);
            v.warn(&format!("{what} - would set aside and arm from rules.json"));
            v.ok("policy none - arming from rules.json");
        } else if let Some(aside) = self.aside_policy() {
            self.shelved.set(true);
            let tail = format!(" - set aside as {}; {next}", aside.display());
            v.warn(&format!("{what}{tail}"));
            self.log(&format!("{logged}{tail}"));
            v.ok("policy none - arming from rules.json");
        } else {
            v.refuse(what);
            v.repair(repair);
        }
    }

    /// Tonight's snapshot: a malformed one, or one whose shift the archive has already filed, is
    /// set aside, and the shift arms from the rules.
    fn policy(&self, v: &mut Verdicts) {
        let policy = self.site.path("shift-policy").unwrap_or_default();
        match nightshift_infra::policy_view::shift_policy(&self.site) {
            ShiftPolicy::Malformed(reason) => self.shelve(
                v,
                &format!("policy shift-policy.json is malformed: {reason}"),
                &format!("policy: shift-policy.json is malformed ({reason})"),
                "arming from rules.json",
                &format!(
                    "repair the named field in {}, or delete the file so the next Start writes safe defaults",
                    policy.display()
                ),
            ),
            ShiftPolicy::Ok(snapshot) if policy.is_file() => {
                match archive::archived_policy(&self.site, &snapshot.shift_id) {
                    Some(filed) => {
                        let id = &snapshot.shift_id;
                        let what = format!(
                            "replay shift-policy.json is shift {id}, which has already run and is filed as {}",
                            filed.display()
                        );
                        self.shelve(
                            v,
                            &what,
                            &what.replacen("replay ", "replay: ", 1),
                            "the next snapshot draws a fresh id",
                            &format!(
                                "remove {} so the next Start writes a fresh snapshot, or compose the shift again with Hunt or Quality",
                                policy.display()
                            ),
                        );
                    }
                    None => v.ok("policy resolved"),
                }
            }
            _ => v.ok("policy none - arming from rules.json"),
        }
    }
}

impl Main<'_> {
    fn count(&self, key: &str, count: fn(&str) -> usize) -> usize {
        self.site
            .path(key)
            .filter(|p| p.is_file())
            .and_then(|p| fs::read_to_string(p).ok())
            .map_or(0, |t| count(&t))
    }

    /// The work in hand and staged, and whether a revival could happen at all.
    fn work(&self, v: &mut Verdicts) {
        let text = self.punch_text().filter(|_| {
            self.site
                .path("punch-list")
                .is_some_and(|p| state_dir::is_plain_file(&p))
        });
        let (open, ticked, stopped) = text.as_deref().map_or((0, 0, 0), |t| {
            (
                count_boxes(t, ' '),
                count_boxes(t, 'x'),
                count_boxes(t, '-'),
            )
        });
        if stopped > 0 {
            v.ok(&format!(
                "punch-list open={open} ticked={ticked} stopped={stopped}"
            ));
        } else {
            v.ok(&format!("punch-list open={open} ticked={ticked}"));
        }
        let orders = self.count("work-orders", nightshift_domain::punch::open_boxes_anywhere);
        let drafts = self.count("drafting-table", nightshift_domain::punch::open_drafts);
        let plans = self
            .site
            .path("plans")
            .filter(|d| state_dir::is_plain_folder(d))
            .and_then(|d| fs::read_dir(d).ok())
            .map_or(0, |e| {
                e.filter_map(Result::ok)
                    .filter(|e| {
                        e.path().extension().is_some_and(|x| x == "md")
                            && state_dir::is_plain_file(&e.path())
                    })
                    .count()
            });
        v.ok(&format!(
            "staged orders={orders} drafts={drafts} plans={plans}"
        ));
        if open == 0 {
            if orders > 0 || drafts > 0 || plans > 0 {
                v.warn("punch-list empty - offer the staged orders, drafts and plans, and cut the owner's choice");
            } else {
                v.warn("punch-list empty and nothing is staged - Setup, Hunt, or a hand-written item is the next step");
            }
        }
        let scope = nightshift_infra::recovery::effective_scope(&self.site, &self.o.host);
        let rules = self.site.name("rules");
        if scope == "unavailable:unrecorded" {
            match nightshift_infra::hosts::field(&self.o.host, "UNRECORDED_SCOPE").filter(|s| !s.is_empty()) {
                Some(note) => v.warn(&format!("recovery {note} Set recovery.launchScope to host-default in {rules} to allow them.")),
                None => v.warn(&format!("recovery {} - an unattended revival will refuse rather than launch at permissions it cannot show are no broader. Configure permissions directly in the host and set recovery.launchScope to host-default in {rules} to authorize one.", nightshift_infra::recovery::refusal(&scope).unwrap_or_default())),
            }
        } else if scope.starts_with("unavailable:") {
            v.warn(&format!("recovery {} - an unattended revival will refuse rather than launch at permissions it cannot show are no broader. Configure permissions directly in the host and set recovery.launchScope to host-default in {rules} to authorize one.", nightshift_infra::recovery::refusal(&scope).unwrap_or_default()));
        } else if !scope.is_empty() {
            v.ok(&format!("recovery revival scope {scope}"));
        }
        if self
            .site
            .path("pending-filing")
            .is_some_and(|p| state_dir::is_plain_file(&p))
        {
            v.warn(&format!("pending-filing the last shift asked for filing at clock-out and ended before it could - the next explicit Archive picks it up from {}", self.site.name("pending-filing")));
        }
        self.deadline(v, text.as_deref());
    }

    fn deadline(&self, v: &mut Verdicts, text: Option<&str>) {
        let open_ended = text.is_some_and(|t| {
            nightshift_domain::punch::items_section(t).any(|l| l.contains("Ending: open-ended"))
        });
        let deadline = self.site.path("deadline").unwrap_or_default();
        let from_file = state_dir::is_plain_file(&deadline)
            .then(|| fs::read_to_string(&deadline).ok())
            .flatten()
            .map(|t| t.chars().filter(|c| !c.is_whitespace()).collect::<String>())
            .filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()));
        let from_policy = (!self.shelved.get())
            .then(
                || match nightshift_infra::policy_view::shift_policy(&self.site) {
                    ShiftPolicy::Ok(s) => s
                        .document
                        .get("deadlineEpoch")
                        .and_then(serde_json::Value::as_u64)
                        .map(|e| e.to_string()),
                    _ => None,
                },
            )
            .flatten();
        if let Some(epoch) = from_policy {
            v.ok(&format!(
                "deadline {epoch} (policy - write it to {})",
                deadline.display()
            ));
        } else if let Some(epoch) = from_file {
            v.ok(&format!(
                "deadline {epoch} (file - keep it and adopt it as the policy deadlineEpoch)"
            ));
        } else if open_ended {
            v.refuse("deadline an open-ended item has no clock, and a walkthrough with no clock never ends");
            v.repair("compose the shift through Hunt, which asks for hours; never invent a number");
        } else {
            v.ok("deadline none (finite list - the last tick is the natural end)");
        }
    }

    /// An oversized journal joins the folder of the shift that ended last.
    fn journal(&self, v: &mut Verdicts) {
        if self.o.dry_run || self.keep_finished {
            return;
        }
        let Some(log) = self
            .site
            .path("shift-log")
            .filter(|p| state_dir::is_plain_file(p))
        else {
            return;
        };
        if fs::metadata(&log).map_or(0, |m| m.len()) <= 512_000 {
            return;
        }
        let ns = self.site.state().root();
        let shown = |p: &std::path::Path| {
            p.strip_prefix(ns)
                .map_or_else(|_| p.display().to_string(), |r| r.display().to_string())
        };
        let group = self.ended_group.clone().or_else(|| {
            archive::archive_dir(&self.site, &nightshift_infra::clock::today(), "unknown", "").ok()
        });
        match group.map(|g| nightshift_infra::archive_files::journal(&self.site, &g)) {
            Some(Ok(Some(rotated))) => v.ok(&format!("journal rotated to {}", shown(&rotated))),
            Some(Ok(None)) => {}
            _ => v.warn(&format!(
                "journal could not be rotated into the archive; it stays at {}",
                shown(&log)
            )),
        }
    }

    /// What a headless worker or revival of this host may do, its question tool, its phone.
    fn host_notes(&self, v: &mut Verdicts) {
        let host = &self.o.host;
        let target = self
            .target
            .clone()
            .unwrap_or_else(|| self.site.workspace().to_path_buf());
        if !nightshift_infra::host_checks::check_permissions(&self.site, host, &target, v) {
            v.ok("permissions host unknown - no permission-mode note");
        }
        if let Some(note) =
            nightshift_infra::hosts::field(host, "UNFENCED_QUESTIONS").filter(|n| !n.is_empty())
        {
            v.warn(&format!("questions {note}"));
        }
        if !self.rules_ok || !ask_owner_enabled(&self.site) {
            return;
        }
        match nightshift_infra::hosts::field(host, "OWNER_PING").filter(|p| !p.is_empty()) {
            Some(ping) => {
                v.ok(&format!(
                    "ask-owner on: wait {} minutes for a reply; ping with {ping}",
                    ask_owner_wait(&self.site)
                ));
                let gaps = nightshift_infra::host_checks::owner_ping_gaps(host, &self.host_root);
                if !gaps.is_empty() {
                    v.warn(&format!("ask-owner-phone {} - Customize offers the fix", gaps.join("; ")));
                }
            }
            None => v.warn("ask-owner on, but this host has no phone channel that carries a reply back; owner decisions are parked as usual"),
        }
    }

    /// With `baselineGates` on, each gate runs once before arming, so a gate already red is the
    /// baseline and not tonight's failure.
    fn gate_baseline(&self, v: &mut Verdicts) {
        let Some(target) = self
            .target
            .as_ref()
            .filter(|_| !v.refused && !self.o.dry_run)
        else {
            return;
        };
        if rules_check::rule(&self.site, "baselineGates", None) != "true" {
            return;
        }
        let block = self
            .punch_text()
            .map(|t| nightshift_domain::punch::gates_block(&t))
            .unwrap_or_default();
        let commands: Vec<String> = block
            .lines()
            .filter_map(|l| {
                let rest = l.trim_start().strip_prefix("- `")?;
                let inner = rest.trim_end().strip_suffix('`')?;
                Some(inner.to_owned())
            })
            .filter(|c| !c.is_empty())
            .collect();
        for cmd in &commands {
            let status = Command::new("sh")
                .arg("-c")
                .arg(cmd)
                .current_dir(target)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match status.map(|s| s.code().unwrap_or(1)) {
                Ok(0) => v.ok(&format!("gate-baseline green before the shift: {cmd}")),
                other => {
                    let code = other.unwrap_or(127);
                    v.warn(&format!(
                        "gate-baseline red before the shift (exit {code}): {cmd}"
                    ));
                    self.log(&format!(
                        "gate-baseline: red before the shift (exit {code}): {cmd}"
                    ));
                }
            }
        }
        if commands.is_empty() {
            v.ok("gate-baseline no gate commands in the punch list");
        }
    }
}

/// Whether the owner asks for decisions by phone: the session override, else the rules.
fn ask_owner_enabled(site: &Site) -> bool {
    match std::env::var("NIGHTSHIFT_ASK_OWNER").as_deref() {
        Ok("1") => return true,
        Ok("0") => return false,
        _ => {}
    }
    site.path("rules").is_some_and(|r| r.is_file())
        && nightshift_infra::rules_loader::load(
            site,
            nightshift_infra::rules_loader::Strictness::Lenient,
            &nightshift_infra::decisions::ParkNotice,
        )
        .ok()
        .and_then(|r| r.get_in("askOwner", "enabled"))
        .as_deref()
            == Some("true")
}

/// Whole minutes the shift waits for a reply, at least one.
fn ask_owner_wait(site: &Site) -> u64 {
    let minutes = |t: &str| {
        (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse::<u64>().ok())
            .flatten()
            .filter(|m| *m > 0)
    };
    if let Some(m) = std::env::var("NIGHTSHIFT_ASK_OWNER_WAIT")
        .ok()
        .as_deref()
        .and_then(minutes)
    {
        return m;
    }
    site.path("rules")
        .filter(|r| r.is_file())
        .and_then(|_| {
            nightshift_infra::rules_loader::load(
                site,
                nightshift_infra::rules_loader::Strictness::Lenient,
                &nightshift_infra::decisions::ParkNotice,
            )
            .ok()
        })
        .and_then(|r| r.get_in("askOwner", "waitMinutes"))
        .as_deref()
        .and_then(minutes)
        .unwrap_or(10)
}

/// Run the phase. Returns the exit status.
pub fn run(site: Site, host_root: PathBuf, o: &Opts, v: &mut Verdicts) -> u8 {
    let mut m = Main {
        site,
        o,
        mode: None,
        target: None,
        ended_group: None,
        host_root,
        keep_finished: false,
        rules_ok: false,
        shelved: std::cell::Cell::new(false),
    };
    m.state(v);
    m.plan_room(v);
    if let Err(code) = m.select_run(v) {
        return code;
    }
    m.work_mode(v);
    m.work_target(v);
    m.tree(v);
    let lease_valid = match m.ownership(v) {
        Ok(valid) => valid,
        Err(code) => return code,
    };
    if let Err(code) = m.handoff(v, lease_valid) {
        return code;
    }
    if let Err(code) = m.reset(v) {
        return code;
    }
    m.rules(v);
    m.provisioning(v);
    m.policy(v);
    m.work(v);
    m.journal(v);
    m.host_notes(v);
    m.gate_baseline(v);
    if v.refused {
        return 1;
    }
    if !o.dry_run && !m.keep_finished && nightshift_infra::decision_pages::build(&m.site).is_err() {
        v.warn("decisions the decisions pages were not rebuilt");
    }
    0
}
