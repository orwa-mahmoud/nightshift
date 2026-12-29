//! The clock-out gate: the stop hook for every host. The punch list is the only truth. On every
//! stop attempt, in order: a stop-work order releases (open boxes stay open); done, with no
//! ticked item still missing blocking evidence, nor its closing records before quitting time,
//! releases; quitting time writes `STOP` and releases; otherwise the stop is held and the contract
//! re-injected. A stalled shift is held by default and warned about; only the owner's `stallMax`
//! ends it. Every ending runs the one terminal sequence.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;

use crate::checkout::worktree_choice;
use crate::checkout::worktree_cleanup;
use crate::crew::worker_block;
use crate::host::allowance;
use crate::host::hook_io;
use crate::host::hosts;
use crate::host::open_calls::Over;
use crate::host::ownership::{self, Caller, Mode, Verdict};
use crate::host::pulse;
use crate::host::turn;
use crate::host::usage;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::evidence;
use crate::shift::closing;
use crate::shift::gate_usage;
use crate::shift::list_history;
use crate::shift::progress;
use crate::shift::shift_end::{self, rule};
use crate::shift::shift_log;
use crate::shift::status;
use crate::shift::waiting::{self, Agents};
use crate::system::clock;
use crate::system::lock::{PidLock, SHORT_WAIT};
use nightshift_domain::gate::DEFAULT_REMINDER_LIMIT;
use nightshift_domain::punch;
use nightshift_domain::state_kind::{refuse_message, StateKind};

use super::Hook;

/// What the gate answers: hold the stop with a reason, or let it through.
enum Answer {
    Hold(String),
    Release,
}

struct Gate<'a> {
    hook: &'a Hook,
    site: Site,
    workspace: std::path::PathBuf,
    open: usize,
    ticked: usize,
    /// The owner's knobs, read once at the start of every stop: `stallMax`, `stallWarnEvery`,
    /// `longUnitWarnMinutes` and the expanded `clockOutMessage`.
    stall_max: String,
    stall_warn: String,
    long_unit: String,
    message: String,
}

impl Gate<'_> {
    fn log(&self, line: &str) {
        shift_log::note(&self.site, line);
    }

    fn total(&self) -> usize {
        self.open + self.ticked
    }

    fn path(&self, key: &str) -> Option<std::path::PathBuf> {
        self.site.path(key)
    }

    fn rule(&self, key: &str, env: &str) -> String {
        rule(&self.site, key, env)
    }

    /// End the shift, then hold once more for what an ended shift still owes: dispositions for
    /// open snags, then filing when the owner asked for it. Asking is recorded, so the next stop
    /// releases either way.
    fn end_and_stop(&self, summary: &str) -> Answer {
        let _ = shift_end::end(&self.site, summary);
        if let Some(run) = self.site.selected_shift() {
            crate::verbs::clean::after(
                &self.workspace,
                &run,
                crate::verbs::clean::After::Completion,
            );
        }
        let hold = self.ending_hold();
        if hold.is_empty() {
            return Answer::Release;
        }
        self.log(
            "holding once so this shift's snags and filing are settled before the session ends",
        );
        Answer::Hold(hold)
    }

    fn ending_hold(&self) -> String {
        let mut out = String::new();
        // Nothing of a paused shift is filed, so nothing is due from its session.
        if crate::shift::shift_history::paused(&self.site) {
            return out;
        }
        if let Some(message) = self.snags_due() {
            out = message;
        }
        if self.filing_due() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&self.filing_message());
        }
        out
    }

    fn snags_due(&self) -> Option<String> {
        let ended = self.path("ended").filter(|e| is_plain_file(e))?;
        if fs::read_to_string(&ended)
            .ok()?
            .lines()
            .any(|l| l == "snagsAsked=1")
        {
            return None;
        }
        let log = self.path("snag-log")?;
        let logged = crate::record::snags::logged("", &log).unwrap_or_else(|e| {
            eprintln!("nightshift: {} cannot be read: {e}", log.display());
            Vec::new()
        });
        let lines: Vec<String> = logged
            .into_iter()
            .filter(|one| one.finding.disposition.is_none())
            .map(|one| format!("{} {}", one.finding.finding.id, one.finding.finding.title))
            .collect();
        if lines.is_empty() {
            return None;
        }
        append(&ended, "snagsAsked=1\n").ok()?;
        let count = lines.len();
        let named: Vec<String> = lines
            .iter()
            .take(5)
            .map(|text| {
                if text.chars().count() > 80 {
                    format!("{}...", text.chars().take(77).collect::<String>())
                } else {
                    text.clone()
                }
            })
            .collect();
        let count = if count == 1 {
            "1 snag is open, so Archive keeps it".to_owned()
        } else {
            format!("{count} snags are open, so Archive keeps them")
        };
        Some(format!(
            "BEFORE YOU STOP - {count} live for the owner ({}). Close each one that is settled with ns snag close <id> --as fixed --note <commit>, or as ignored, answered, rejected-because or accepted-tradeoff with why, and leave open only what the owner must decide. Stopping again releases the session either way.",
            named.join("; ")
        ))
    }

    fn filing_due(&self) -> bool {
        let (Some(pending), Some(ended), Some(armed)) = (
            self.path("pending-filing"),
            self.path("ended"),
            self.path("armed"),
        ) else {
            return false;
        };
        if !is_plain_file(&ended) || armed.holds_file() || !is_plain_file(&pending) {
            return false;
        }
        if fs::read_to_string(&pending)
            .unwrap_or_default()
            .lines()
            .any(|l| l == "asked=1")
        {
            return false;
        }
        append(&pending, "asked=1\n").is_ok()
    }

    fn filing_message(&self) -> String {
        let marker = self.site.name("pending-filing");
        format!("DO NOT STOP YET — this shift has ended and archive.automatic is on, so file it before the session terminates. Run Archive now: decide from the punch list and the records which belong to work that is finished with, file those, and delete {marker} when it is done. Stopping again releases the session whether or not filing succeeded, and an unfiled marker is picked up by the next explicit Archive.")
    }

    fn honor_stop(&self) -> Answer {
        self.end_and_stop(&shift_end::stopped_summary(&self.site))
    }

    /// The earlier of the deadline file and the shift policy's `deadlineEpoch`; a mismatch
    /// between them is logged, naming both.
    fn deadline_passed(&self) -> bool {
        let file_target = crate::shift::fence::deadline_file(&self.site);
        let policy_target = crate::checkout::work_target::policy_deadline(&self.site);
        // The gate reads the earlier of the two: a deadline on either one is the whistle.
        let target = match (file_target, policy_target) {
            (None, p) => p,
            (Some(f), None) => Some(f),
            (Some(f), Some(p)) if f == p => Some(f),
            (Some(f), Some(p)) => {
                self.log(&format!("deadline mismatch — deadline file {f} does not match shift-policy deadlineEpoch {p}; honoring the earlier value"));
                Some(p.min(f))
            }
        };
        target.is_some_and(|t| clock::epoch_now() >= t)
    }

    /// The lease nonce of this headless worker, when its launch is the one that is blocked.
    fn blocked_launch(&self) -> Option<String> {
        let nonce = crate::system::env::var("NIGHTSHIFT_LEASE_NONCE").ok()?;
        (!nonce.is_empty() && worker_block::launch(&self.site).as_ref() == Some(&nonce))
            .then_some(nonce)
    }

    /// Whether this is a headless worker and nothing moved since it was launched.
    fn worker_blocked(&self, stops: &progress::Stops) -> bool {
        let nonce = crate::system::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default();
        progress::since_launch(&self.site, &nonce, &stops.now).is_some_and(|p| p.proven_still())
    }

    fn hold_worker_revival(&self) {
        let nonce = crate::system::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default();
        if let Err(e) = worker_block::set(&self.site, &nonce) {
            eprintln!("nightshift: the worker's block was not written: {e}");
        }
    }

    fn blocked_worker_message(&self) -> String {
        format!("Nothing has moved this shift since this headless session started: no tick, no commit, no checkpoint, and nothing new in a receipt or the snag log; a line in the shift log alone does not count. Something blocks you that only the owner can clear (a refused folder, a permission prompt nobody can answer, a missing tool). Write it as one entry in {}: what you tried, what was refused, and what would unblock it. Then end your turn: unless the work moves again, this session will be let go, and the watchman will not start another worker on this shift until the owner takes a turn in its conversation or runs Start again.", self.site.name("parking-lot"))
    }

    fn long_unit_warn_due(&self, minutes: &str, stops: &progress::Stops) -> bool {
        let Ok(mins) = minutes.parse::<i64>() else {
            return false;
        };
        if mins == 0 || !stops.stuck {
            return false;
        }
        let Some(armed) = self.path("armed").filter(|a| is_plain_file(a)) else {
            return false;
        };
        let Some(start) = fs::written_at(&armed) else {
            return false;
        };
        let moved = stops.moved_at.map_or(start, |at| at.max(start));
        clock::epoch_now() - moved >= mins * 60
    }

    fn open_item(&self) -> String {
        let text = self
            .path("punch-list")
            .and_then(|p| crate::shift::punch_file::read(&p).ok())
            .unwrap_or_default();
        punch::first_open(&text)
    }

    fn list_fingerprint(&self) -> String {
        self.path("punch-list")
            .and_then(|p| crate::shift::punch_file::read(&p).ok())
            .map_or_default(|t| punch::digest(&punch::list_view(&t)))
    }

    fn stall_state(&self, warn: &str) -> &'static str {
        let n = self
            .path("stall")
            .filter(|p| is_plain_file(p))
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|t| t.lines().nth(1).map(|l| l.trim().to_owned()))
            .and_then(|n| n.parse::<u64>().ok());
        match (n, warn.parse::<u64>().ok().filter(|w| *w > 0)) {
            (Some(n), Some(w)) if n >= w => "warned",
            _ => "quiet",
        }
    }

    /// The reason this block carries: the whole contract, unless the owner chose `changed-only`
    /// and the gate positively knows nothing moved since the last block.
    fn reminder_text(&self, full: &str, fingerprint: &str) -> String {
        let text = self.reminder_body(full, fingerprint);
        let missing: Vec<String> = status::missing_model_text_labels(&self.site)
            .iter()
            .map(|l| {
                let nn = nightshift_domain::naming::number(l);
                if nn.is_empty() {
                    l.clone()
                } else {
                    nn
                }
            })
            .collect();
        if missing.is_empty() {
            text
        } else {
            format!("{text} Receipts missing model text: {}", missing.join(", "))
        }
    }

    fn remember(&self, fingerprint: &str, count: u64) {
        if !self.site.state().root().holds_folder() {
            return;
        }
        if let Some(file) = self.path("clock-out-reminder") {
            if let Err(e) = replace_marker(&file, &format!("{fingerprint}\n{count}\n")) {
                eprintln!("nightshift: {} was not written: {e}", file.display());
            }
        }
    }

    fn reminder_body(&self, full: &str, fingerprint: &str) -> String {
        let mode = self.rule("clockOutReminderMode", "NIGHTSHIFT_CLOCKOUT_REMINDER_MODE");
        if mode != "changed-only" {
            self.remember(fingerprint, 0);
            return full.to_owned();
        }
        if let Some(reset) = self.path("context-reset") {
            if reset.is_named() {
                if let Err(e) = fs::remove_file(&reset) {
                    eprintln!("nightshift: {} was not removed: {e}", reset.display());
                }
                self.remember(fingerprint, 0);
                return full.to_owned();
            }
        }
        let previous = self
            .path("clock-out-reminder")
            .filter(|f| is_plain_file(f))
            .and_then(|f| fs::read_to_string(f).ok())
            .filter(|t| !t.is_empty());
        let Some(previous) = previous else {
            self.remember(fingerprint, 0);
            return full.to_owned();
        };
        let mut lines = previous.lines();
        let last = lines.next().unwrap_or("");
        let count = lines
            .next()
            .map(|c| {
                c.chars()
                    .filter(|ch| !ch.is_whitespace())
                    .collect::<String>()
            })
            .and_then(|c| c.parse::<u64>().ok());
        let (Some(count), false) = (count, last.is_empty() || last != fingerprint) else {
            self.remember(fingerprint, 0);
            return full.to_owned();
        };
        let limit = self
            .rule(
                "clockOutReminderLimit",
                "NIGHTSHIFT_CLOCKOUT_REMINDER_LIMIT",
            )
            .parse::<u64>()
            .ok()
            .filter(|l| *l > 0)
            .unwrap_or(DEFAULT_REMINDER_LIMIT);
        let short = self.rule("clockOutReminder", "NIGHTSHIFT_CLOCKOUT_REMINDER");
        if count >= limit || short.is_empty() {
            self.remember(fingerprint, 0);
            return full.to_owned();
        }
        self.remember(fingerprint, count + 1);
        short
            .replace("{item}", &self.open_item())
            .replace("{open}", &self.open.to_string())
            .replace("{ticked}", &self.ticked.to_string())
            .replace("{total}", &self.total().to_string())
    }

    /// Ends a shift that made no progress over `attempts` stop attempts, the order written for
    /// the watchman; `left` names what it leaves undone.
    fn end_stalled(&self, attempts: u64, left: &str) -> Answer {
        self.log(&format!(
            "stalled — auto-ended, {attempts} attempts no progress, {}/{} done, {left}",
            self.ticked,
            self.total()
        ));
        self.write_stop("stalled");
        self.end_and_stop(&format!(
            "stalled: {}/{} done, {attempts} attempts no progress",
            self.ticked,
            self.total()
        ))
    }

    /// Writes the stop-work order with `reason` as its text.
    fn write_stop(&self, reason: &str) {
        if let Some(stop) = self.path("stop") {
            if let Err(e) = fs::write(&stop, format!("{reason}\n")) {
                eprintln!("nightshift: {} was not written: {e}", stop.display());
            }
        }
    }

    /// The stall guard: consecutive stop attempts with no progress, as [`progress::Stops`] counts
    /// them. An attempt whose progress could not be read in full is never held against the shift:
    /// what failed, and what to do about it, goes to the shift log once. Held by default and warned about every `stallWarnEvery` stuck attempts;
    /// ended only on the owner's `stallMax`, the shift log naming what it leaves undone, `left`.
    /// `Some` answers the stop; `None` carries on, with `blocked` set for a headless worker that
    /// moved nothing since its launch.
    fn stall_guard(
        &self,
        stops: &progress::Stops,
        max: &str,
        warn: &str,
        left: &str,
        blocked: &mut bool,
    ) -> Option<Answer> {
        let (Ok(max), Some(warn)) = (
            max.parse::<u64>(),
            warn.parse::<u64>().ok().filter(|w| *w > 0),
        ) else {
            self.log(&format!("stall guard down — stallMax/stallWarnEvery unreadable ({} absent or incomplete); run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex or Cursor)", self.site.name("rules")));
            return None;
        };
        for what in &stops.untold {
            self.log(&format!("progress could not be read in full: {what}; until it can, no stop attempt counts as stuck"));
        }
        for what in &stops.notes {
            self.log(what);
        }
        let mut attempts = stops.attempts;
        if max > 0 {
            if stops.stuck && attempts >= max {
                return Some(self.end_stalled(attempts, left));
            }
        } else if stops.stuck && attempts >= warn {
            self.log(&format!("stall warning — session active, no progress since the last {attempts} stop attempts, {}/{} done; keeping shift open", self.ticked, self.total()));
            attempts = 0;
            *blocked = self.worker_blocked(stops);
        }
        if let Err(e) = stops.keep(&self.site, attempts) {
            eprintln!(
                "nightshift: {} was not written: {e}",
                self.site.name("stall")
            );
        }
        None
    }
}

fn append(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    fs::OpenOptions::new()
        .append(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// Write a marker the gate keeps, removing a link planted where it goes.
fn replace_marker(path: &Path, text: &str) -> std::io::Result<()> {
    if path.is_link() {
        fs::remove_file(path)?;
    }
    fs::write(path, text)
}

fn answer(hook: &Hook, a: &Answer) {
    match a {
        Answer::Hold(reason) => Hook::say(&hook_io::block(hook.host, reason)),
        Answer::Release => Hook::say(&hook_io::release(hook.host)),
    }
}

pub fn run(hook: &Hook) -> u8 {
    let a = decide(hook);
    // A turn that waits for a call of its own goes on by itself.
    if !hook.input.waits_on_itself {
        turn_stopped(hook, matches!(a, Answer::Release));
    }
    answer(hook, &a);
    0
}

/// The conversation that has the shift stopped its turn: no call of it is under way, and the turn
/// is over when it was `released`.
fn turn_stopped(hook: &Hook, released: bool) {
    let session = hook.input.session_id.as_str();
    let Some(site) = hook.workspace().and_then(|w| hook.site(&w)) else {
        return;
    };
    if !site.is_live() || !pulse::holds(&site, session) {
        return;
    }
    super::cut_calls(hook, &site, Over::Turn);
    if released {
        super::end_turn(&site, session);
    }
}

/// The answer for a conversation that does not own the shift, or for an agent, which is let
/// go at its first stop; `None` for the owner, whose stop the gate decides.
fn not_owned(gate: &Gate<'_>, caller: &Caller) -> Option<Answer> {
    let hook = gate.hook;
    match ownership::unbound(&gate.site, caller, Mode::Gate, false) {
        Verdict::Pass => return Some(Answer::Release),
        Verdict::Refuse(m) => return Some(Answer::Hold(m)),
        Verdict::Owner => {}
    }
    if !ownership::session_present(&gate.site) && !caller.session.is_empty() {
        let session_host = hook.adapter.session_host(&hook.input.transcript);
        // A second first-writer losing the claim is not an error: the record already stands.
        let _ = ownership::session_claim(&gate.site, caller, session_host);
    }
    // A conversation the shift has moved away from stops freely.
    if hook.adapter.stale_origin(&gate.site, &caller.session) {
        return Some(Answer::Release);
    }
    match ownership::ownership(&gate.site, caller, Mode::Gate) {
        Verdict::Pass => return Some(Answer::Release),
        Verdict::Refuse(m) => return Some(Answer::Hold(m)),
        Verdict::Owner => {}
    }
    // The turn waits for a command of its own and goes on by itself: nothing has stopped yet.
    if hook.input.waits_on_itself {
        return Some(Answer::Release);
    }
    // An agent is let go at its first stop; its coordinator ticks the item.
    let run = gate.site.selected_shift()?;
    if gate.site.layout().agent_field(&run, "parent").is_some() {
        let _ = shift_end::end(&gate.site, "agent stopped");
        return Some(Answer::Release);
    }
    None
}

/// The open and ticked boxes of the punch list, none of either when there is no list; `None`
/// when the list cannot be read.
fn punch_counts(punch_file: Option<&Path>) -> Option<(usize, usize)> {
    let Some(p) = punch_file.filter(|p| p.holds_file()) else {
        return Some((0, 0));
    };
    Some((
        crate::shift::punch_file::count(p, ' ')?,
        crate::shift::punch_file::count(p, 'x')?,
    ))
}

/// End each shift of the project under a stop-work order that nobody is left to clock out of. The
/// turn that ends now may be of any conversation, except the one that has the shift: that one
/// clocks out itself.
fn end_left_behind(base: &Site, session: &str) {
    for shift in base.each_shift() {
        let stopped = shift.is_live() && shift.path("stop").is_some_and(|s| s.holds_file());
        if stopped && !pulse::holds(&shift, session) && turn::unattended(&shift) {
            let _held = shift
                .path("lock")
                .and_then(|l| PidLock::acquire(&l, SHORT_WAIT));
            if !crate::verbs::stop_shift::end_unattended(&shift) {
                shift_log::note(&shift, "the stopped shift could not be clocked out");
            }
        }
    }
}

/// The answer for records that this version cannot read; `None` when it can. Only the shift's own
/// conversation is held for them.
fn unusable(kind: StateKind, own: bool) -> Option<Answer> {
    if !matches!(kind, StateKind::Malformed | StateKind::Future) {
        return None;
    }
    Some(if own {
        Answer::Hold(format!("DO NOT STOP — {}", refuse_message(kind)))
    } else {
        Answer::Release
    })
}

fn decide(hook: &Hook) -> Answer {
    let workspace = match hook.guarded() {
        Ok(Some(workspace)) => workspace,
        Ok(None) => return Answer::Release,
        Err(e) => return Answer::Hold(format!("DO NOT STOP — {e}")),
    };
    let Some(base) = hook.site(&workspace) else {
        return Answer::Release;
    };
    // Only the shift's own conversation is ever held.
    let own = super::on_shift(hook, &base, false);
    let kind = crate::project::state_dir::kind(&workspace);
    if let Some(answer) = unusable(kind, own) {
        return answer;
    }
    end_left_behind(&base, &hook.input.session_id);
    let stands_down = hook.adapter.stands_down(&base, &hook.input.transcript);
    if !stands_down {
        super::note_copy(hook, &base);
    }
    let site = base;
    let punch_file = site.path("punch-list");
    let counts = punch_counts(punch_file.as_deref());
    let unreadable = counts.is_none();
    let (open, ticked) = counts.unwrap_or((0, 0));
    let knob = |key: &str, env: &str| rule(&site, key, env);
    let (stall_max, stall_warn, long_unit, raw_message) = (
        knob("stallMax", "NIGHTSHIFT_STALL_MAX"),
        knob("stallWarnEvery", "NIGHTSHIFT_STALL_WARN"),
        knob("longUnitWarnMinutes", "NIGHTSHIFT_LONG_UNIT_WARN"),
        knob("clockOutMessage", "NIGHTSHIFT_GATE_MESSAGE"),
    );
    let mut gate = Gate {
        hook,
        site,
        workspace,
        open,
        ticked,
        stall_max,
        stall_warn,
        long_unit,
        message: String::new(),
    };
    gate.message = gate.site.expand(&raw_message);
    let caller = super::caller(hook, &gate.site);
    // An ended shift the owner asked to have filed is held once so the model can file it.
    if (super::revival() || pulse::holds(&gate.site, &caller.session)) && gate.filing_due() {
        gate.log("archive.automatic is on - holding once so this shift can be filed before the session ends");
        return Answer::Hold(gate.filing_message());
    }
    // A shift exists because the owner started one, never because a list exists.
    if !gate.path("armed").is_some_and(|a| a.holds_file()) {
        return Answer::Release;
    }
    // An owner's interrupt releases without reinjecting or clocking out.
    if hook.adapter.stop_released(&hook.input.stop_status) {
        return Answer::Release;
    }
    let lock_path = gate.path("lock");
    let stop_present = || gate.path("stop").is_some_and(|s| s.holds_file());
    // STOP is an owner capability: the shift's own conversation always clocks out on it.
    if stop_present() {
        if !own {
            return Answer::Release;
        }
        let _held = lock_path
            .as_ref()
            .filter(|_| gate.site.state().root().holds_folder())
            .and_then(|l| PidLock::acquire(l, SHORT_WAIT));
        return gate.honor_stop();
    }
    // Another host's own copy owns a conversation this copy only overhears.
    if stands_down {
        return Answer::Release;
    }
    if let Some(answer) = not_owned(&gate, &caller) {
        return answer;
    }
    owned(
        &gate,
        lock_path.as_deref(),
        unreadable,
        punch_file.as_deref(),
    )
}

/// The gate for the conversation that owns the shift, under the site lock: catch the usage marks
/// up, then the release order, the limit and stall checks, and the reminder.
fn owned(
    gate: &Gate<'_>,
    lock_path: Option<&Path>,
    unreadable: bool,
    punch_file: Option<&Path>,
) -> Answer {
    let hook = gate.hook;
    let stop_present = || gate.path("stop").is_some_and(|s| s.holds_file());
    // One writer per site from here: an unlockable site is decided unlocked.
    let _held = lock_path
        .as_ref()
        .filter(|_| gate.site.state().root().holds_folder())
        .and_then(|l| PidLock::acquire(l, SHORT_WAIT));
    if !unreadable {
        catch_up_usage(gate);
        worktree_cleanup::start(&gate.site, false);
    }
    // 1. Stop-work order.
    if stop_present() {
        return gate.honor_stop();
    }
    // 2. Done: no punch list, or every box ticked. An unreadable list is not zero open.
    if !unreadable && (!punch_file.is_some_and(Path::holds_file) || gate.open == 0) {
        return clock_out_done(gate);
    }
    // 3. Quitting time. An extension the owner made and something interrupted is finished first.
    crate::shift::deadline::settle(&gate.site);
    if gate.deadline_passed() {
        gate.log(&format!(
            "quitting time — shift ended, {}/{} done, items left open",
            gate.ticked,
            gate.total()
        ));
        gate.write_stop("deadline");
        return gate.end_and_stop(&format!(
            "quitting time: {}/{} done, items left open",
            gate.ticked,
            gate.total()
        ));
    }
    let transcript = Path::new(&hook.input.transcript);
    note_allowance(gate, transcript);
    let answer = release_for_agents(gate)
        .or_else(|| release_blocked_worker(gate, transcript))
        .or_else(|| release_at_limit(gate, transcript))
        .or_else(|| release_for_subagents(gate, transcript))
        .unwrap_or_else(|| keep_working(gate));
    if unreadable {
        naming_damage(gate, answer, punch_file)
    } else {
        answer
    }
}

/// A hold over a list that cannot be read opens with what is wrong with the list.
fn naming_damage(gate: &Gate<'_>, answer: Answer, list: Option<&Path>) -> Answer {
    match (answer, list.and_then(crate::shift::punch_file::unread)) {
        (Answer::Hold(message), Some(damage)) => Answer::Hold(format!(
            "The punch list ({}) cannot be read: {}. First {}. {message}",
            gate.site.name("punch-list"),
            damage.why,
            damage.repair
        )),
        (answer, _) => answer,
    }
}

/// Catches the usage marks up, from the transcript when the host keeps its usage there.
fn catch_up_usage(gate: &Gate<'_>) {
    let hook = gate.hook;
    let from_transcript = hosts::field(hook.host, "USAGE_SOURCE").as_deref() == Some("transcript");
    let transcript = Path::new(&hook.input.transcript);
    let list: Vec<&Path> = if from_transcript && !hook.input.transcript.is_empty() {
        vec![transcript]
    } else {
        Vec::new()
    };
    if let Err(e) = gate_usage::sync(&gate.site, &list) {
        eprintln!("nightshift: the usage marks were not caught up: {e}");
    }
}

/// The done clock-out: notes the list, parks unreadable evidence, and ends the shift unless named
/// evidence is missing, or a ticked item's closing records are missing before quitting time.
fn clock_out_done(gate: &Gate<'_>) -> Answer {
    // Whether the list moved only decides the shift-log line the note writes itself.
    if let Err(why) = list_history::note(&gate.site) {
        gate.log(&format!("the punch list was not noted: {why}"));
    }
    match evidence::park_unreadable(&gate.site) {
        Ok(note) if !note.is_empty() => gate.log(&note),
        Ok(_) => {}
        Err(e) => gate.log(&e),
    }
    if let Some(hold) = evidence::hold(&gate.site) {
        gate.log(
            "evidence missing — the done clock-out stays blocked until the named files are present",
        );
        return Answer::Hold(hold);
    }
    if let Some(answer) = closing_hold(gate) {
        return answer;
    }
    if !gate.deadline_passed() {
        let messages = pulse::last_messages(&gate.site);
        if !messages.is_empty() {
            gate.log(
                "the owner wrote as the shift was ending — the done clock-out is held once for it",
            );
            return Answer::Hold(messages);
        }
        if let Some(hold) = worktree_choice::before_the_end(&gate.site) {
            gate.log(
                "a merged worktree waits for a decision — the done clock-out is held once for it",
            );
            return Answer::Hold(hold);
        }
    }
    gate.end_and_stop(&format!("shift done: {}/{}", gate.ticked, gate.total()))
}

/// The hold for a done shift whose ticked items' closing records are not all there, `None` when
/// none is missing. It goes through the stall guard, so the owner's `stallMax` still ends a shift
/// that stays stuck here. Past quitting time it is `None` too: the shift ends, and the shift log
/// names what is missing, as the morning page's interruptions show.
fn closing_hold(gate: &Gate<'_>) -> Option<Answer> {
    let hold = closing::hold(&gate.site)?;
    if gate.deadline_passed() {
        if let Some(line) = closing::quitting_time_line(&gate.site) {
            gate.log(&line);
        }
        return None;
    }
    // Only the guard's count and the owner's `stallMax` apply here: its blocked-worker
    // instruction is for a shift with open items.
    let stops = progress::Stops::at(&gate.site);
    let mut blocked = false;
    let left = "closing records missing";
    if let Some(answer) = gate.stall_guard(
        &stops,
        &gate.stall_max,
        &gate.stall_warn,
        left,
        &mut blocked,
    ) {
        return Some(answer);
    }
    gate.log("closing records missing — the done clock-out stays held until each ticked item's receipt and diagram are written");
    Some(Answer::Hold(hold))
}

/// A headless worker told to park what blocks it is let go at its next stop, unless the shift
/// moved since: then the block is gone, and what moved since the launch still counts.
/// One whose turn ended at a usage limit is no block either, and the watchman retries it after the
/// reset.
fn release_blocked_worker(gate: &Gate<'_>, transcript: &Path) -> Option<Answer> {
    let nonce = gate.blocked_launch()?;
    let hook = gate.hook;
    if hook.adapter.limit_turn_ended(transcript, false) {
        // Gone already is as good.
        let _ = worker_block::lift(&gate.site, &nonce);
        return None;
    }
    if let Some(what) = worker_block::moved(&gate.site, &nonce) {
        let _ = worker_block::lift(&gate.site, &nonce);
        gate.log(&format!(
            "blocked worker went on — new work in {what}; it stays on the shift"
        ));
        return None;
    }
    gate.log("blocked worker released — it moved nothing since its launch; no revival until the owner's next turn in its conversation, or Start");
    crate::shift::events::record(
        &gate.site,
        &crate::shift::events::writer(&format!("session-{}", hook.input.session_id)),
        crate::shift::events::note(
            nightshift_domain::events::Kind::Blocked,
            hook.host,
            "",
            "a headless worker moved nothing and parked what blocks it",
        ),
    );
    Some(Answer::Release)
}

/// Records what the host said of its subscription as the turn ended, a refusal above all: no tool
/// call follows one.
fn note_allowance(gate: &Gate<'_>, transcript: &Path) {
    let hook = gate.hook;
    let session = hook.input.session_id.as_str();
    if !pulse::usage_wanted(&gate.site, session) {
        return;
    }
    if let Err(e) = allowance::observe(&gate.site, hook.adapter, session, transcript, false) {
        eprintln!("nightshift: the allowance was not recorded: {e}");
    }
}

/// A usage limit ends the turn whatever the gate answers: release with the shift still armed,
/// and the watchman resumes the conversation once the limit lets it.
fn release_at_limit(gate: &Gate<'_>, transcript: &Path) -> Option<Answer> {
    let hook = gate.hook;
    if hook.input.transcript.is_empty() || !hook.adapter.limit_turn_ended(transcript, false) {
        return None;
    }
    if let Err(e) = usage::pause(&gate.site, "usage limit", None) {
        eprintln!("nightshift: the usage-limit pause was not recorded: {e}");
    }
    gate.log(&format!("usage limit — stop released with {} open; the shift stays armed and the watchman resumes it after the reset", gate.open));
    Some(Answer::Release)
}

/// A coordinator waiting on its own subagents has not stopped: the host wakes it when they
/// report, and the watchman counts their work as the session's. One that stopped writing for the
/// idle window no longer counts, so a hung subagent falls back to the usual hold, and so does one
/// whose every subagent works an item while another item could start.
fn release_for_subagents(gate: &Gate<'_>, transcript: &Path) -> Option<Answer> {
    let hook = gate.hook;
    if hook.input.transcript.is_empty() {
        return None;
    }
    let window = u64::try_from(crate::shift::idle::window(&gate.site)).unwrap_or(0) * 60;
    let since = crate::system::clock::now()
        .checked_sub(std::time::Duration::from_secs(window))
        .unwrap_or(std::time::UNIX_EPOCH);
    let live = hook.adapter.live_subagents(transcript, since);
    if live == 0 {
        return None;
    }
    // One at work on no item of its own helps with the item in hand. When each has an item, the
    // coordinator's hands are free for another that can start.
    let handed_out = waiting::subagents_at_work(&gate.site);
    if live <= handed_out && waiting::only_for(&gate.site, Agents::All).is_none() {
        return None;
    }
    gate.log(&format!("waiting on {live} subagent(s) still at work — stop released with {} open; the host wakes the session when they report", gate.open));
    Some(Answer::Release)
}

/// A coordinator whose every open item is with an agent still at work, or comes after one that is,
/// has nothing to do but wait, and waiting is no block. An item that could start now holds the
/// stop, and so does an agent that died or went idle: its coordinator has to look at it.
fn release_for_agents(gate: &Gate<'_>) -> Option<Answer> {
    if !resumed_after_waiting(gate) {
        return wait_in_turn(gate);
    }
    let wait = waiting::only_for(&gate.site, Agents::All)?;
    gate.log(&format!(
        "waiting on {} agent(s) still at work, {} item(s) after theirs — stop released with {} open; the shift stays armed",
        wait.agents, wait.behind, gate.open
    ));
    Some(Answer::Release)
}

/// A session that only waits for agents with processes of their own, on a shift nothing watches: its
/// end would leave the shift with nobody. A conversation goes once its own `ns wait-agents` runs
/// behind it, whose end its host reports; a headless session waits in its turn.
fn wait_in_turn(gate: &Gate<'_>) -> Option<Answer> {
    let wait = waiting::only_for(&gate.site, Agents::Processes)?;
    let headless = headless();
    if !headless && waits_behind(gate) {
        gate.log(&format!(
            "waiting on {} agent(s) still at work, {} item(s) after theirs — stop released with {} open; ns wait-agents wakes the session",
            wait.agents, wait.behind, gate.open
        ));
        return Some(Answer::Release);
    }
    gate.log(&format!(
        "waiting on {} agent(s) still at work with no watchman to bring this session back — held with {} open",
        wait.agents, gate.open
    ));
    let how = if headless {
        "Wait for them in this turn: run ns wait-agents in the foreground, act on the line it ends with, and run it again while agents are at work.".to_owned()
    } else {
        format!("Run ns wait-agents --project \"{}\" as a background command of your host, then end the turn: the host wakes you with the line it ends with. Where your host does not report the end of a background command, run it in the foreground instead, and again while agents are at work.", gate.site.workspace().display())
    };
    Some(Answer::Hold(gate.site.expand(&format!(
        "DO NOT STOP — every open item waits for {} agent(s) still at work, and no watchman watches this shift, so nothing would bring this session back once they end. {how}",
        wait.agents
    ))))
}

/// Whether the conversation this hook belongs to has `ns wait-agents` running for its project: both
/// processes stand under the same host process.
fn waits_behind(gate: &Gate<'_>) -> bool {
    use crate::project::workspace::workspace_root;
    use crate::system::process::{ancestor, commands, cwd};

    let (host, workspace) = (gate.hook.host, gate.site.workspace());
    let Some(conversation) = ancestor(host, crate::system::env::process_id()) else {
        return false;
    };
    let here = |pid: u32, command: &str| {
        command.contains(&workspace.display().to_string())
            || cwd(&pid.to_string()).is_some_and(|dir| {
                let dir = Path::new(&dir);
                dir.starts_with(workspace) || workspace_root(dir).is_ok_and(|its| its == workspace)
            })
    };
    commands().unwrap_or_default().iter().any(|(pid, command)| {
        command.contains(crate::verbs::WAIT_AGENTS)
            && ancestor(host, *pid).as_deref() == Some(&conversation)
            && here(*pid, command)
    })
}

/// Whether this session runs without a person, as a worker Start or the watchman launched.
fn headless() -> bool {
    crate::system::env::var_os("NIGHTSHIFT_LEASE_NONCE").is_some_and(|n| !n.is_empty())
}

/// Whether something brings this session back once its agents report: a live watchman, which
/// starts the next headless session when one has ended, and resumes an interactive one that stays
/// idle. No host wakes either for an agent with a process of its own. One waiting on its own subagents is woken by its host, and [`release_for_subagents`] lets
/// it go.
fn resumed_after_waiting(gate: &Gate<'_>) -> bool {
    crate::shift::watchman_start::watching(&gate.site).at_work()
}

/// Nothing released the stop: the stall and long-unit checks, then the hold that re-injects the
/// contract, or the blocked worker's instruction.
fn keep_working(gate: &Gate<'_>) -> Answer {
    let stop_present = || gate.path("stop").is_some_and(|s| s.holds_file());
    let (stall_warn, long_unit) = (&gate.stall_warn, &gate.long_unit);
    let stops = progress::Stops::at(&gate.site);
    let mut blocked = false;
    if let Some(a) = gate.stall_guard(
        &stops,
        &gate.stall_max,
        stall_warn,
        "items left open",
        &mut blocked,
    ) {
        return a;
    }
    if gate.long_unit_warn_due(long_unit, &stops) {
        gate.log(&format!("long unit warning — live unit has run {long_unit}m without progress; keeping shift open"));
    }
    if blocked {
        gate.hold_worker_revival();
        gate.log("blocked worker — nothing moved since its launch; told to park what blocks it, released at its next stop");
        return Answer::Hold(gate.blocked_worker_message());
    }
    // 4. Hold, and re-inject the contract. A list the owner changed changes the fingerprint, so
    // the note's own answer is not needed here.
    if let Err(why) = list_history::note(&gate.site) {
        gate.log(&format!("the punch list was not noted: {why}"));
    }
    let fingerprint = format!(
        "open={} ticked={} item={} stopped={} deadline={} stall={} list={}",
        gate.open,
        gate.ticked,
        gate.open_item(),
        if stop_present() { "yes" } else { "no" },
        if gate.deadline_passed() {
            "passed"
        } else {
            "pending"
        },
        gate.stall_state(stall_warn),
        gate.list_fingerprint()
    );
    let mut message = gate.message.clone();
    if message.is_empty() {
        message = gate.site.expand(&format!(
            "DO NOT STOP — the punch list ({}) still has open items. Work them one at a time per its contract, run each item's gate, and tick only after completion; park owner decisions in {} and keep working. (nightshift: the full contract reinjection lives in {} clockOutMessage — unreadable here; run Setup again: /nightshift:setup on Claude Code, or ask Nightshift to set up on Codex.)",
            crate::shift::punch_file::items_name(&gate.site),
            gate.site.name("parking-lot"),
            gate.site.name("rules")
        ));
    }
    Answer::Hold(gate.reminder_text(&message, &fingerprint))
}
