//! The preflight phase: everything before `.shift-armed`. Each section prints its verdicts; a
//! refusal ends the phase where the shell's does.

mod conversation;
mod ownership;
mod policy;
mod resume;
mod rules;
mod target;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{Run as _, Stdio};
use std::path::PathBuf;

use crate::checkout::work_target as targets;
use crate::checkout::work_target::{work_mode, work_target, TargetError};
use crate::filing::archive_journal;
use crate::host::usage;
use crate::planning::plan_warnings;
use crate::project::setup;
use crate::project::site::Site;
use crate::project::state_dir;
use crate::project::work_mode::{propose, WorkMode};
use crate::receipt::receipts;
use crate::record::migrate;
use crate::record::records;
use crate::rules::policy_write::{restore_continued, Restored};
use crate::rules::prefs;
use crate::rules::rules_check::{self, Check};
use crate::rules::verdicts::Verdicts;
use crate::shift::control;
use crate::shift::fence::{self, Fence, Occupant};
use crate::shift::gate_usage;
use crate::shift::lease;
use crate::shift::shift_history;
use crate::shift::shift_page;
use crate::shift::shift_records;
use crate::system::process::{recorded, Alive};
use nightshift_domain::plan_edit::Lack;
use nightshift_domain::policy::ShiftPolicy;
use nightshift_domain::punch::count_boxes;
use nightshift_domain::repositories::Repository;
use nightshift_domain::shift_history::PauseWhy;
use nightshift_domain::state_kind::{refuse_message, StateKind};

use super::Opts;

pub(crate) use resume::{passed_deadline, picks_up};

/// What is said of open-ended work that nothing gives an end: the refusal, and its repair.
const NO_END: [&str; 2] = [
    "deadline an open-ended item has no clock, and a walkthrough with no clock never ends",
    "compose the shift through Hunt, which asks for hours; never invent a number",
];

/// The shift of `site` when its readings hold a mark: one that was worked.
pub(crate) fn worked_shift(site: &Site) -> Option<String> {
    site.selected_shift()
        .filter(|_| usage::mark_count(site) > 0)
}

/// Refuses open-ended work that nothing gives an end, and says how its owner gives it one: through
/// Hunt, or for `goes_on`, a shift that was worked, with a new length.
pub(crate) fn no_end(v: &mut Verdicts, goes_on: Option<&str>) {
    let [refusal, repair] = NO_END;
    v.refuse(refusal);
    v.repair(repair);
    if let Some(shift) = goes_on {
        v.repair(&format!(
            "a shift that goes on takes a new length from its owner: ns start-shift --shift {shift} --hours N"
        ));
    }
}

/// What the sections read and what the earlier ones resolved.
pub struct Main<'a> {
    pub site: Site,
    pub o: &'a Opts,
    pub mode: Option<WorkMode>,
    pub target: Option<PathBuf>,
    /// The folder the host opened.
    pub host_root: PathBuf,
    /// A finished shift whose files stay for Archive.
    pub keep_finished: bool,
    /// Whether the rules read.
    pub rules_ok: bool,
    /// Whether tonight's snapshot was set aside.
    pub shelved: std::cell::Cell<bool>,
}

fn exists_or_link(p: &std::path::Path) -> bool {
    p.is_named()
}

/// What a punch list has left to work.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    Open,
    /// Only items stopped at their budget.
    Stopped,
    Nothing,
}

/// Counts the boxes of `items`, and says what they leave to work.
fn say_boxes(v: &mut Verdicts, items: &str) -> Left {
    let (open, ticked, stopped) = (
        count_boxes(items, ' '),
        count_boxes(items, 'x'),
        count_boxes(items, '-'),
    );
    if stopped > 0 {
        v.ok(&format!(
            "punch-list open={open} ticked={ticked} stopped={stopped}"
        ));
    } else {
        v.ok(&format!("punch-list open={open} ticked={ticked}"));
    }
    if open > 0 {
        Left::Open
    } else if stopped > 0 {
        Left::Stopped
    } else {
        Left::Nothing
    }
}

/// Names what stands among `items` and is read as no item or no budget.
fn say_unread(v: &mut Verdicts, items: &str) {
    for line in nightshift_domain::punch::unread_items(items) {
        v.warn(&format!(
            "punch-list \"{line}\" is not read as an item, so the shift leaves it out - open its line with `- [ ]`"
        ));
    }
    for (item, said) in nightshift_domain::budget::unread(items) {
        v.warn(&format!(
            "budget {item} sets no limit: \"{said}\" does not read as a budget - write it as `Budget: soft 30m / 1M tokens, hard 1h 30m`"
        ));
    }
}

/// The items a warning names, as it reads in a sentence.
fn named(items: &[usize]) -> String {
    let numbers: Vec<String> = items.iter().map(ToString::to_string).collect();
    let noun = if items.len() == 1 { "item" } else { "items" };
    format!("{noun} {}", numbers.join(", "))
}

/// Says what the plan lacks, as its page does. None of it keeps the shift from starting.
fn say_lacks(v: &Verdicts, site: &Site, list: &str) {
    for lack in plan_warnings::said(site, list) {
        v.warn(&match lack {
            Lack::Gates => {
                "plan no command checks the work as a whole: the plan has no gates".to_owned()
            }
            Lack::Evidence(items) => {
                format!("plan nothing says what shows the work of {}", named(&items))
            }
            Lack::Missing { place, waits_for } => {
                format!("plan item {place} waits for item {waits_for}, which is not in the plan")
            }
            Lack::Later { place, waits_for } => {
                format!("plan item {place} waits for item {waits_for}, which comes after it")
            }
        });
    }
}

impl Main<'_> {
    fn count(&self, key: &str, count: fn(&str) -> usize) -> usize {
        self.site
            .path(key)
            .filter(|p| p.holds_file())
            .and_then(|p| fs::read_to_string(p).ok())
            .map_or(0, |t| count(&t))
    }

    /// That the punch list can be read. One that cannot is not an empty one, so nothing starts on it
    /// and nobody is asked for new items.
    fn list_reads(&self, v: &mut Verdicts) -> Result<(), u8> {
        let list = self.site.path("punch-list").unwrap_or_default();
        let Some(damage) = crate::shift::punch_file::unread(&list) else {
            return Ok(());
        };
        v.refuse(&format!(
            "punch-list {} cannot be read: {}",
            self.site.name("punch-list"),
            damage.why
        ));
        v.repair(damage.repair);
        Err(1)
    }

    /// The work in hand and staged, and whether a revival could happen at all.
    fn work(&self, v: &mut Verdicts) {
        let text = self.punch_text().filter(|_| {
            self.site
                .path("punch-list")
                .is_some_and(|p| state_dir::is_plain_file(&p))
        });
        let text = text.as_deref();
        let items = text.unwrap_or_default();
        let left = say_boxes(v, items);
        say_unread(v, items);
        say_lacks(v, &self.site, items);
        self.staged(v, left);
        self.revival(v);
        if self
            .site
            .path("pending-filing")
            .is_some_and(|p| state_dir::is_plain_file(&p))
        {
            v.warn(&format!("pending-filing the last shift asked for filing at clock-out and ended before it could - the next explicit Archive picks it up from {}", self.site.name("pending-filing")));
        }
        self.deadline(v, text);
    }

    /// What waits to be started, and what to do when nothing is in hand.
    fn staged(&self, v: &mut Verdicts, left: Left) {
        let orders = self.count("work-orders", nightshift_domain::punch::open_boxes_anywhere);
        let drafts = crate::planning::drafts::waiting(&self.site).drafts;
        let plans = crate::planning::plans::waiting(&self.site).len();
        v.ok(&format!(
            "staged orders={orders} drafts={drafts} plans={plans}"
        ));
        if left == Left::Stopped {
            v.warn("punch-list every item left is stopped at its budget - to go on with one, raise its Budget line and change its box back to `- [ ]`");
        } else if left == Left::Nothing && orders + drafts + plans > 0 {
            v.warn("punch-list empty - offer the staged orders, drafts and plans, and cut the owner's choice");
        } else if left == Left::Nothing {
            v.warn("punch-list empty and nothing is staged - Setup, Hunt, or a hand-written item is the next step");
        }
    }

    /// What a revival may do, or why one would refuse.
    fn revival(&self, v: &mut Verdicts) {
        let scope = crate::shift::recovery::effective_scope(&self.site, &self.o.host);
        let rules = self.site.name("rules");
        if scope == "unavailable:unrecorded" {
            match crate::host::hosts::field(&self.o.host, "UNRECORDED_SCOPE").filter(|s| !s.is_empty()) {
                Some(note) => v.warn(&format!("recovery {note} Set recovery.launchScope to host-default in {rules} to allow them.")),
                None => v.warn(&format!("recovery {} - an unattended revival will refuse rather than launch at permissions it cannot show are no broader. Configure permissions directly in the host and set recovery.launchScope to host-default in {rules} to authorize one.", crate::shift::recovery::refusal(&scope).unwrap_or_default())),
            }
        } else if scope.starts_with("unavailable:") {
            v.warn(&format!("recovery {} - an unattended revival will refuse rather than launch at permissions it cannot show are no broader. Configure permissions directly in the host and set recovery.launchScope to host-default in {rules} to authorize one.", crate::shift::recovery::refusal(&scope).unwrap_or_default()));
        } else if !scope.is_empty() {
            v.ok(&format!("recovery revival scope {scope}"));
        }
    }

    fn deadline(&self, v: &mut Verdicts, text: Option<&str>) {
        let open_ended = text.is_some_and(nightshift_domain::punch::is_open_ended);
        let deadline = self.site.path("deadline").unwrap_or_default();
        let from_file = state_dir::is_plain_file(&deadline)
            .then(|| fs::read_to_string(&deadline).ok())
            .flatten()
            .map(|t| t.chars().filter(|c| !c.is_whitespace()).collect::<String>())
            .filter(|t| nightshift_domain::words::is_digits(t));
        let from_policy = (!self.shelved.get())
            .then(
                || match crate::rules::policy_view::shift_policy(&self.site) {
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
            no_end(v, worked_shift(&self.site).as_deref());
        } else {
            v.ok("deadline none (finite list - the last tick is the natural end)");
        }
    }

    /// What a headless worker or revival of this host may do, its question tool, its phone.
    fn host_notes(&self, v: &mut Verdicts) {
        let host = &self.o.host;
        let target = self
            .target
            .clone()
            .unwrap_or_else(|| self.site.workspace().to_path_buf());
        if !crate::host::host_checks::check_permissions(&self.site, host, &target, v) {
            v.ok("permissions host unknown - no permission-mode note");
        }
        if let Some(note) =
            crate::host::hosts::field(host, "UNFENCED_QUESTIONS").filter(|n| !n.is_empty())
        {
            v.warn(&format!("questions {note}"));
        }
        if !self.rules_ok || !crate::rules::ask_owner::enabled(&self.site) {
            return;
        }
        match crate::host::hosts::field(host, "OWNER_PING").filter(|p| !p.is_empty()) {
            Some(ping) => {
                v.ok(&format!(
                    "ask-owner on: wait {} minutes for a reply; ping with {ping}",
                    crate::rules::ask_owner::wait(&self.site)
                ));
                let gaps = crate::host::host_checks::owner_ping_gaps(host, &self.host_root);
                if !gaps.is_empty() {
                    let gaps: Vec<String> = gaps.into_iter().map(|g| g.text).collect();
                    v.warn(&format!("ask-owner-phone {} - Customize offers the fix", gaps.join("; ")));
                }
            }
            None => v.warn("ask-owner on, but this host has no phone channel that carries a reply back; owner decisions are parked as usual"),
        }
    }

    /// What the shift may do and who says so, for the person who starts it.
    fn may_do(&self, v: &mut Verdicts) {
        use crate::rules::settings_view::{permissions, Choosing, Place};
        let Some(shift) = self.site.selected_shift().filter(|_| self.rules_ok) else {
            return;
        };
        match permissions(&self.site, &Place::Shift(shift), Choosing::default()) {
            Ok(found) => v.ok(&format!("may-do {}", found.line())),
            Err(why) => v.warn(&format!(
                "may-do what the shift may do cannot be said: {why}"
            )),
        }
    }

    /// The gates of the punch list: the lines that are one command alone, in list order, then the rest.
    fn gate_lines(&self, repositories: &[Repository]) -> Vec<(Option<String>, String)> {
        let text = self.punch_text().unwrap_or_default();
        let mut out: Vec<(Option<String>, String)> = nightshift_domain::punch::gates_block(&text)
            .lines()
            .filter_map(|l| {
                let rest = l.trim_start().strip_prefix("- `")?;
                let inner = rest.trim_end().strip_suffix('`')?;
                Some((None, inner.to_owned()))
            })
            .filter(|(_, c)| !c.is_empty() && !c.contains('`'))
            .collect();
        let names: Vec<&str> = repositories.iter().map(|r| r.name.as_str()).collect();
        for gate in nightshift_domain::gates::of(&text, &names) {
            let gate = (gate.repository, gate.command);
            if !out.contains(&gate) {
                out.push(gate);
            }
        }
        out
    }

    /// Refuses a workspace's gate that seems to be one repository's and names none of them.
    fn gates_named(&self, v: &mut Verdicts) {
        if self.mode != Some(WorkMode::Workspace) {
            return;
        }
        let text = self.punch_text().unwrap_or_default();
        for why in super::super::integrate::gates_wrong(&self.site, &text) {
            v.refuse(&format!("gates {why}"));
            v.repair(super::super::integrate::GATES_REPAIR);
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
        let repositories = match self.mode {
            Some(WorkMode::Workspace) => {
                crate::checkout::repositories::selected(&self.site).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        // A repository's own gate runs in the owner's checkout of it: no worktree is there yet.
        let folder = |name: Option<&str>| {
            name.and_then(|n| repositories.iter().find(|r| r.name == n))
                .map_or_else(|| target.clone(), |r| self.site.workspace().join(&r.path))
        };
        let commands = self.gate_lines(&repositories);
        for (name, cmd) in &commands {
            let status = crate::system::process::owner_command(cmd, &[])
                .current_dir(folder(name.as_deref()))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let code = status.map(|s| s.code().unwrap_or(1));
            let mut data = serde_json::Map::new();
            data.insert("command".into(), cmd.clone().into());
            data.insert(
                "exit".into(),
                code.as_ref().map_or(127, |c| i64::from(*c)).into(),
            );
            crate::shift::events::record(
                &self.site,
                &crate::shift::events::writer("cli"),
                crate::shift::events::Note {
                    kind: nightshift_domain::events::Kind::Check,
                    worker: "",
                    item: "",
                    reason: "gate baseline before the shift",
                    data,
                },
            );
            match code {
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

/// Run the phase. Returns the exit status.
pub fn run(site: Site, host_root: PathBuf, o: &Opts, v: &mut Verdicts) -> u8 {
    let mut m = Main {
        site,
        o,
        mode: None,
        target: None,
        host_root,
        keep_finished: false,
        rules_ok: false,
        shelved: std::cell::Cell::new(false),
    };
    if let Err(code) = m.state(v) {
        return code;
    }
    if let Err(code) = m.select_shift(v) {
        return code;
    }
    if let Err(code) = m.list_reads(v) {
        return code;
    }
    m.work_mode(v);
    let _start = match super::held(&m.site, o, v) {
        Ok(held) => held,
        Err(code) => return code,
    };
    if let Err(code) = m.repositories(v) {
        return code;
    }
    m.work_target(v);
    m.tree(v);
    let lease_valid = match m.ownership(v) {
        Ok(valid) => valid,
        Err(code) => return code,
    };
    if let Err(code) = m.handoff(v, lease_valid) {
        return code;
    }
    if let Err(code) = super::worktrees::lost(&m.site, v) {
        return code;
    }
    if let Err(code) = m.reset(v) {
        return code;
    }
    m.rules(v);
    m.pulled(o.dry_run, v);
    m.provisioning(v);
    m.policy(v);
    m.work(v);
    super::characters::check(&m.site, v);
    m.host_notes(v);
    m.may_do(v);
    m.gates_named(v);
    m.gate_baseline(v);
    m.conversation_size(v);
    if v.refused {
        return 1;
    }
    if !o.dry_run && !m.keep_finished && crate::record::decision_pages::build(&m.site).is_err() {
        v.warn("decisions the decisions pages were not rebuilt");
    }
    0
}
