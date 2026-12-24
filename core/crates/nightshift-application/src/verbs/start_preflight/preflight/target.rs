//! Where a shift would run: the workspace's state, the plan room, the shift and its work target.

use super::{
    exists_or_link, fs, migrate, prefs, propose, receipts, refuse_message, setup, shift_page,
    state_dir, work_mode, work_target, Command, Main, StateKind, Stdio, TargetError, Verdicts,
    WorkMode,
};

use std::path::Path;

use nightshift_domain::layout::STATE_FOLDER;
use nightshift_domain::plan_records::plan;
use nightshift_domain::punch::ItemState;
use nightshift_domain::repositories::{names, scope};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::LINK_FILE;
use nightshift_infra::{paths, plans, punch_file, repositories, shifts};

/// Nightshift's own files in the checkout at `target`, each as Git names it from there: the default
/// records folder, the link, and the project's records folder when the checkout holds another one.
fn own_files(site: &Site, target: &Path) -> Vec<String> {
    let here = paths::resolved(target).unwrap_or_else(|_| target.to_path_buf());
    let records = site
        .state()
        .root()
        .strip_prefix(&here)
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        .ok()
        .filter(|rel| !rel.is_empty() && rel != STATE_FOLDER);
    [STATE_FOLDER, LINK_FILE]
        .into_iter()
        .map(str::to_owned)
        .chain(records)
        .collect()
}

impl Main<'_> {
    /// The layout of the project's records. One that has to be migrated is refused before anything
    /// else is read: what this version would say of its earlier files is no help to its owner.
    pub(super) fn state(&self, v: &mut Verdicts) -> Result<(), u8> {
        match migrate::due(&self.site) {
            Ok(None) => {}
            Ok(Some(why)) | Err(why) => {
                v.refuse(&format!("layout {why}"));
                return Err(1);
            }
        }
        let kind = state_dir::kind(self.site.workspace());
        match kind {
            StateKind::Current => {
                v.ok(&format!(
                    "state-version {} (current)",
                    state_dir::version_text(&self.site).unwrap_or_default()
                ));
                self.migration(v);
            }
            other => {
                v.refuse(&format!("state-version {}", refuse_message(other)));
                v.repair(
                    "Setup or Doctor repairs the marker with migrate-state; Start never writes it",
                );
            }
        }
        Ok(())
    }

    /// The changes a migration would still make within the current layout. The shift starts all the
    /// same: it reads its records where they are.
    fn migration(&self, v: &mut Verdicts) {
        match migrate::pending(&self.site) {
            Ok(None) => {}
            Ok(Some(what)) => v.warn(&format!("migration {what}")),
            Err(why) => v.warn(&format!(
                "migration what a migration would change cannot be read: {why}"
            )),
        }
    }

    pub(super) fn plan_room(&self, v: &mut Verdicts) {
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

    /// One shift with open work is the one; several are listed and refused. A shift another clone
    /// started is named and left to it.
    pub(super) fn select_shift(&mut self, v: &mut Verdicts) -> Result<(), u8> {
        if v.refused
            || crate::verbs::named_shift().is_some_and(|r| !r.is_empty())
            || !self.site.keeps_shifts()
        {
            return Ok(());
        }
        let layout = self.site.layout();
        let mut facts = Vec::new();
        let mut elsewhere = Vec::new();
        let mut open_run = String::new();
        for run in nightshift_domain::layout::shifts(self.site.state()) {
            if layout.agent_field(&run, "parent").is_some() {
                continue;
            }
            let site = self.site.for_shift(&run);
            let open = site
                .path("punch-list")
                .filter(|p| state_dir::is_plain_file(p))
                .map_or(Some(0), |p| punch_file::count(&p, ' '));
            // A list that cannot be read is not one without work.
            let left = match open {
                Some(0) => continue,
                Some(open) => format!("{open} open"),
                None => "its punch list cannot be read".to_owned(),
            };
            if shifts::from_another_clone(&self.site, &run) {
                elsewhere.push(run);
                continue;
            }
            facts.push(format!(
                "shift {run}: {}, {left}",
                shift_page::shift_state(&site)
            ));
            open_run = run;
        }
        if facts.is_empty() && !elsewhere.is_empty() {
            self.refuse_elsewhere(&elsewhere, v);
            return Err(1);
        }
        for shift in &elsewhere {
            let why = shifts::started_elsewhere(shift);
            v.ok(&format!("other-clone {why}"));
        }
        match facts.len() {
            0 => Ok(()),
            1 => {
                v.ok(&facts[0]);
                self.site = self.site.for_shift(&open_run);
                Ok(())
            }
            _ => {
                for f in &facts {
                    v.ok(f);
                }
                v.refuse(
                    "shift-selection more than one shift has open work; choose one before arming",
                );
                Err(1)
            }
        }
    }

    /// Refuses to start while the only shifts with open work are those other clones started, and
    /// names the plans that wait.
    fn refuse_elsewhere(&self, elsewhere: &[String], v: &mut Verdicts) {
        for shift in elsewhere {
            v.refuse(&format!("shift {}", shifts::started_elsewhere(shift)));
        }
        let waiting: Vec<String> = plans::waiting(&self.site)
            .into_iter()
            .map(|w| w.key)
            .collect();
        if !waiting.is_empty() {
            v.repair(&format!(
                "start a plan that waits with ns start-shift --plan \"<name>\": {}",
                waiting.join(", ")
            ));
        }
        v.repair(shifts::INSTEAD);
    }

    pub(super) fn work_mode(&mut self, v: &mut Verdicts) {
        let Some(mode) = work_mode(&self.site) else {
            v.refuse("work-mode malformed - the site is unusable until Setup rewrites it");
            v.repair("run Setup to record repository, artifact or workspace as one word");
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

    /// The repositories a workspace works on, and the ones its open items narrow their work to.
    pub(super) fn repositories(&self, v: &mut Verdicts) -> Result<(), u8> {
        if self.mode != Some(WorkMode::Workspace) {
            return Ok(());
        }
        match repositories::selected(&self.site) {
            Ok(chosen) => {
                v.ok(&format!("repositories {}", names(&chosen)));
                let text = self.punch_text().unwrap_or_default();
                let open = plan("", &text, None)
                    .items
                    .into_iter()
                    .filter(|item| item.state == ItemState::Open);
                for item in open {
                    if let Err(why) = scope(&item.body, &chosen) {
                        v.refuse(&format!("repositories item {}: {why}", item.number));
                    }
                }
            }
            Err(wrong) => {
                for why in wrong {
                    v.refuse(&format!("repositories {why}"));
                }
                v.repair("put the repository back where it was, or run Setup to choose the repositories again");
            }
        }
        if v.refused {
            return Err(1);
        }
        Ok(())
    }

    pub(super) fn work_target(&mut self, v: &mut Verdicts) {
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
                v.repair("run Setup to record one of them as the work target, or workspace mode with the ones to work on; several child repositories make the choice ambiguous and Nightshift never guesses");
            }
            Err(TargetError::Unresolved) => {
                if let Some((at, why)) = repositories::refused(&ws) {
                    v.refuse(&format!(
                        "work-target Git does not work in the repository {}: {why}",
                        at.display()
                    ));
                    v.repair("settle what Git named, then run Start again");
                } else if self
                    .site
                    .path("work-target")
                    .is_some_and(|p| exists_or_link(&p))
                {
                    // A shift that was moved with its project names worktrees of the old place.
                    if super::super::worktrees::ours(&self.site, v).is_err() {
                        return;
                    }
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
    pub(super) fn tree(&self, v: &mut Verdicts) {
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
                "--untracked-files=normal",
                "--",
                ".",
            ])
            .args(
                own_files(&self.site, target)
                    .into_iter()
                    .map(|own| format!(":(exclude,literal){own}")),
            )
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
