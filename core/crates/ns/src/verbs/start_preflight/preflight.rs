//! The preflight phase: everything before `.shift-armed`. Each section prints its verdicts; a
//! refusal ends the phase where the shell's does.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::punch::count_boxes;
use nightshift_domain::state_kind::{refuse_message, StateKind};
use nightshift_infra::fence::{self, Fence};
use nightshift_infra::process::{recorded, Alive};
use nightshift_infra::site::Site;
use nightshift_infra::verdicts::Verdicts;
use nightshift_infra::work_mode::{propose, WorkMode};
use nightshift_infra::work_target::{work_mode, work_target, TargetError};
use nightshift_infra::{
    control, lease, prefs, receipts, run_page, setup, shift_records, state_dir,
};

use super::Opts;

/// What the sections read and what the earlier ones resolved.
pub struct Main<'a> {
    pub site: Site,
    pub o: &'a Opts,
    pub mode: Option<WorkMode>,
    pub target: Option<PathBuf>,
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

/// Run the phase. Returns the exit status.
pub fn run(site: Site, o: &Opts, v: &mut Verdicts) -> u8 {
    let mut m = Main {
        site,
        o,
        mode: None,
        target: None,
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
    eprintln!("start-preflight: the rest of the preflight phase runs in the shell runtime");
    2
}
