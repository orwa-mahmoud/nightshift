//! The one terminal sequence every host gate and the watchman end a shift through: the ended
//! marker, the shift disarmed, its agents stopped, its usage closed and its lease released, then
//! the records a morning reads drawn. Every record stays in the shift's own folder until the shift
//! is filed. Later steps log a failure and carry on; the release stands
//! once the ended marker is a real file and the armed marker is gone.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{Command, Run as _, Stdio};
use std::path::Path;

use nightshift_domain::agent_line;
use nightshift_domain::punch;

use crate::checkout::git;
use crate::crew::resources;
use crate::crew::subagent_work;
use crate::filing::archive;
use crate::host::ownership::session_present;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipts_index;
use crate::record::decision_pages;
use crate::rules::prefs::pref;
use crate::shift::control;
use crate::shift::gate_usage;
use crate::shift::lease;
use crate::shift::leaving;
use crate::shift::shift_log;
use crate::shift::shift_records::{receipts_enabled, session_line};
use crate::system::clock::{epoch_now, today};

/// The fields of the ending record that name the worker which ended the shift.
const LEAVING_PID: &str = "workerPid";
const LEAVING_START: &str = "workerStart";

/// A rules-file knob: the session override when one is set, else the file's top-level value.
#[must_use]
pub fn rule(site: &Site, key: &str, env: &str) -> String {
    if let Ok(v) = crate::system::env::var(env) {
        if !v.is_empty() {
            return v;
        }
    }
    crate::rules::rules_loader::in_force(site)
        .and_then(|r| r.get_scalar(key))
        .unwrap_or_default()
}

/// Release the lease, retrying once when its lock is busy, with the calls and the turn of the
/// conversation that held it.
fn release_lease(site: &Site) {
    if let Err(e) = crate::host::open_calls::forget(site).and(crate::host::turn::began(site)) {
        shift_log::note(
            site,
            &format!("the calls of the conversation stay on record: {e}"),
        );
    }
    if lease::release(site).is_err() {
        crate::system::clock::sleep(std::time::Duration::from_millis(200));
        if lease::release(site).is_err() {
            shift_log::note(
                site,
                "process lease release deferred: lease mutex remained busy",
            );
        }
    }
}

/// The lines of the ending record that name the worker which holds the shift as it ends, by its
/// process: it goes on for a moment after the lease that names it is gone. Empty for a
/// conversation, whose process lives on between its turns.
fn leaving(site: &Site) -> String {
    lease::load(site)
        .filter(|l| !l.nonce.is_empty() && !l.pid.is_empty())
        .map_or_default(|l| format!("{LEAVING_PID}={}\n{LEAVING_START}={}\n", l.pid, l.start))
}

/// The worker that ended the site's shift, by its process, while that still runs.
#[must_use]
pub fn still_leaving(site: &Site) -> Option<String> {
    let ended = site.path("ended").filter(|e| is_plain_file(e))?;
    let pid = crate::record::records::field(&ended, LEAVING_PID).filter(|pid| !pid.is_empty())?;
    let start = crate::record::records::field(&ended, LEAVING_START).unwrap_or_default();
    (crate::system::process::recorded(&pid, &start) == crate::system::process::Alive::Yes)
        .then_some(pid)
}

/// Record the ending, which claims nothing in the archive. A shift that is done gets the
/// pending-filing marker when the owner asked for filing at clock-out; one that only paused is
/// never due for filing.
fn record_ending(site: &Site, id: &str, paused: bool, leaving: &str) {
    let text = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
        .unwrap_or_default();
    let name = punch::shift_name(&text);
    let host = if session_present(site) {
        crate::shift::shift_records::session_host(site)
    } else {
        String::new()
    };
    if let Some(ended) = site.path("ended") {
        // Read once the shift has ended, whatever became of the policy that froze it.
        let keeps = if crate::checkout::worktree_cleanup::enabled(site) == Ok(false) {
            format!("{}=false\n", crate::checkout::worktree_cleanup::SETTING)
        } else {
            String::new()
        };
        let record = format!(
            "shiftId={id}\narchiveRoot={}\narchiveLayout={}\nshiftName={name}\nhost={host}\n{keeps}{leaving}endedAt={}\n",
            pref(site, "archive", "root"),
            archive::layout(site),
            epoch_now()
        );
        if let Err(e) = crate::system::write::marker(&ended, &record) {
            shift_log::note(site, &format!("the ending record was not written: {e}"));
        }
    }
    mark_pending(site, id, paused);
}

/// Leave the pending-filing marker of a shift that is done when the owner asked for filing at
/// clock-out, and take away the one of a shift that only paused.
fn mark_pending(site: &Site, id: &str, paused: bool) {
    let Some(pending) = site.path("pending-filing") else {
        return;
    };
    if paused {
        // Left by an ending before the shift was given more work.
        if let Err(e) = crate::system::write::drop_path(&pending) {
            shift_log::note(
                site,
                &format!("the pending-filing marker was not removed: {e}"),
            );
        }
        return;
    }
    if site.state().root().holds_folder() && pref(site, "archive", "automatic") == "true" {
        if let Err(e) =
            crate::system::write::marker(&pending, &format!("date={}\nshiftId={id}\n", today()))
        {
            shift_log::note(
                site,
                &format!("the pending-filing marker was not written: {e}"),
            );
        }
    }
}

/// Run another `ns` verb as its own process, as the shell ran each runtime script: its output is
/// kept off this hook's reply, and its first line names a failure.
fn run_verb(site: &Site, args: &[&str]) -> Result<(), String> {
    let exe = crate::system::env::current_exe().map_err(|e| e.to_string())?;
    let mut verb = Command::new(exe);
    verb.args(args)
        .current_dir(site.workspace())
        .stdin(Stdio::null());
    // The verb reads which shift it is for from here: whoever ends the shift may hold no shift itself.
    if let Some(run) = site.selected_shift() {
        verb.env("NIGHTSHIFT_SHIFT", run);
    }
    let out = verb.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Err(text.lines().next().unwrap_or("failed").to_owned())
}

fn project_arg(site: &Site) -> String {
    site.workspace().display().to_string()
}

/// Draw the owner's view of the night to the receipts folder, once per shift.
fn morning_receipt(site: &Site, id: &str) {
    let Some(dir) = site.path("receipts") else {
        return;
    };
    if dir.is_link() || (dir.is_there() && !dir.holds_folder()) {
        shift_log::note(
            site,
            "morning receipt render failed: receipts path is not a directory",
        );
        return;
    }
    if fs::create_dir_all(&dir).is_err() {
        shift_log::note(
            site,
            &format!(
                "morning receipt render failed: cannot create {}",
                dir.display()
            ),
        );
        return;
    }
    let suffix = if id.is_empty() {
        String::new()
    } else {
        format!("-{id}")
    };
    let out = dir.join(format!("morning-{}{suffix}.md", today()));
    if out.is_named() {
        page_exists(site, out);
        return;
    }
    let project = project_arg(site);
    let out_text = out.display().to_string();
    match run_verb(
        site,
        &["morning-receipt", "--project", &project, "--out", &out_text],
    ) {
        Ok(()) => {
            if receipts_enabled(site) {
                // What reads the last figures back draws the same page meanwhile.
                let _held = site.hold(crate::system::lock::SHORT_WAIT);
                if let Err(e) = receipts_index::write_index(site, false) {
                    shift_log::note(site, &format!("the receipts index was not redrawn: {e}"));
                }
            }
        }
        Err(e) => shift_log::note(site, &format!("morning receipt render failed: {e}")),
    }
}

/// The page at `out` was drawn before: draw it again for a shift that went on since, else keep it.
fn page_exists(site: &Site, out: std::path::PathBuf) {
    // The same shift ending again that day: its page is drawn from how it stands now.
    let history = crate::shift::shift_history::read(site);
    if out.holds_file() && history.pauses.iter().any(|p| p.to.is_some()) {
        crate::receipt::morning::redraw_pages(site, &[out]);
        return;
    }
    shift_log::note(
        site,
        &format!(
            "morning receipt kept: {} already exists for this shift",
            out.display()
        ),
    );
}

/// Commit the state folder to its receipts repository, when Setup made one and the owner turned
/// the commit on.
fn receipts_commit(site: &Site, summary: &str) {
    if !site.path("receipts-repo").is_some_and(|r| r.holds_folder()) {
        return;
    }
    let auto = rule(
        site,
        "receiptsAutoCommit",
        "NIGHTSHIFT_RECEIPTS_AUTO_COMMIT",
    );
    if !matches!(auto.as_str(), "true" | "TRUE" | "1" | "yes" | "YES") {
        return;
    }
    if let Err(why) = commit_all(site.state().root(), summary) {
        let first = why.lines().next().unwrap_or_default();
        shift_log::note(site, &format!("receipts commit failed: {first}"));
    }
}

/// Commit all that changed in the repository `dir`, when anything did.
fn commit_all(dir: &Path, summary: &str) -> Result<(), String> {
    let done = |code| code == 0;
    git::exchange(dir, &["add", "-A"], b"", done)?;
    let staged = ["diff", "--cached", "--quiet"];
    let (unchanged, _) = git::exchange(dir, &staged, b"", |code| matches!(code, 0 | 1))?;
    if unchanged == 0 {
        return Ok(());
    }
    let commit = [
        "-c",
        "user.name=nightshift",
        "-c",
        "user.email=nightshift@localhost",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "-m",
        summary,
    ];
    git::exchange(dir, &commit, b"", done).map(|_| ())
}

/// Fire the owner's notify command once per shift with a one-line summary.
fn whistle(site: &Site, summary: &str) {
    let notify = rule(site, "notifyCommand", "NIGHTSHIFT_NOTIFY_CMD");
    if notify.is_empty() {
        return;
    }
    let Some(notified) = site.path("notified") else {
        return;
    };
    if notified.is_link() && fs::remove_file(&notified).is_err() {
        return;
    }
    if fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&notified)
        .is_err()
    {
        return;
    }
    if let Some(wrong) = crate::shift::notify::ring(&notify, summary) {
        shift_log::note(site, &format!("whistle: {wrong}"));
    }
}

/// Stop the shift's watchman now that nothing is left to watch, unless the watchman is the one
/// ending the shift.
fn end_watchman(site: &Site) {
    let Some(file) = site.path("watchman") else {
        return;
    };
    let Some([pid, _, _, _]) = control::pidfile(&file) else {
        return;
    };
    if pid == crate::system::env::process_id().to_string() {
        return;
    }
    if control::stop_watchman(site).is_err() {
        shift_log::note(
            site,
            "clock-out left the watchman to its next wake: its process could not be verified",
        );
    }
}

/// Clock out an agent: its contract, deadline and policy belong to the parent, which ends
/// them; the agent closes its own records and logs in its parent's shift log.
fn agent_end(site: &Site, parent: &str, summary: &str) -> bool {
    let agent = site.selected_shift().unwrap_or_default();
    let (Some(ended), Some(armed)) = (site.path("ended"), site.path("armed")) else {
        return false;
    };
    if crate::system::write::marker(&ended, "").is_err() {
        shift_log::note(
            site,
            &format!("clock-out refused: cannot write {}", site.name("ended")),
        );
        return false;
    }
    crate::crew::review_steps::over(
        site,
        !crate::crew::reading::finished(&site.for_shift(parent), &agent),
    );
    crate::host::host_adapter::worker_usage_record(site);
    if subagent_work::close(site)
        .and_then(|()| gate_usage::handback(site))
        .is_err()
    {
        shift_log::note(
            site,
            &agent_line::line(&agent, "could not close its item's session"),
        );
    }
    if armed.is_there() {
        if let Err(e) = fs::remove_file(&armed) {
            shift_log::note(site, &format!("the armed marker was not removed: {e}"));
        }
    }
    release_lease(site);
    shift_log::note(
        &site.for_shift(parent),
        &agent_line::line(&agent, &format!("clocked out: {summary}")),
    );
    is_plain_file(&ended) && !armed.is_there()
}

/// Whether the folder of `other` is a copy of the shift of `site`, made while that was at work: it
/// names the same conversation, and its shift log is how this one's begins.
fn is_copy(site: &Site, other: &Site) -> bool {
    let conversation = session_line(site, 1);
    let log = shift_log::text(other);
    !conversation.is_empty()
        && session_line(other, 1) == conversation
        && log.lines().nth(1).is_some()
        && shift_log::text(site).starts_with(&log)
}

/// Disarm the copies a person made of the folder of the shift `run`, which has ended: its
/// conversation would be taken for theirs next, and held on the items they still show open.
fn disarm_copies(site: &Site, run: &str) {
    for name in site.planned_shifts().iter().filter(|name| *name != run) {
        let other = site.for_shift(name);
        let Some(armed) = other.path("armed").filter(|a| is_plain_file(a)) else {
            continue;
        };
        if !is_copy(site, &other) {
            continue;
        }
        shift_log::note(
            site,
            &match fs::remove_file(&armed) {
                Ok(()) => format!("{name} is a copy of this shift, so it is not at work any more"),
                Err(e) => format!("{name}, a copy of this shift, is still armed: {e}"),
            },
        );
    }
}

/// How a shift that a stop-work order ends is summed up: the order's reason, and the items done.
#[must_use]
pub fn stopped_summary(site: &Site) -> String {
    let reason = site
        .path("stop")
        .and_then(|s| fs::read_to_string(s).ok())
        .and_then(|t| t.lines().next().map(|l| l.trim().to_owned()))
        .filter(|r| !r.is_empty())
        .map_or_default(|r| format!(" ({r})"));
    let count = |mark: char| {
        site.path("punch-list")
            .filter(|p| p.holds_file())
            .and_then(|p| crate::shift::punch_file::count(&p, mark))
            .unwrap_or(0)
    };
    let (open, done) = (count(' '), count('x'));
    format!("shift ended{reason}: {done}/{} done", open + done)
}

/// End a shift under a stop-work order that no conversation is in a turn to clock out of.
#[must_use]
pub fn end_stopped(site: &Site) -> bool {
    end(site, &stopped_summary(site))
}

/// End the shift with `summary`. `false` when the ended marker could not be written, or the shift
/// is still armed afterwards.
#[must_use]
pub fn end(site: &Site, summary: &str) -> bool {
    if !site.state().root().holds_folder() {
        return false;
    }
    let run = site.selected_shift().unwrap_or_default();
    if let Some(parent) = site.parent_shift() {
        return agent_end(site, &parent, summary);
    }
    let at = epoch_now();
    // Whatever ends the shift ends its agents.
    let agents = control::stop_agents(site, &run, "stopped with its shift", control::Stop::Gently);
    if let Err(e) = agents {
        shift_log::note(site, &format!("its agents were not all stopped: {e}"));
    }
    let (Some(ended), Some(armed)) = (site.path("ended"), site.path("armed")) else {
        return false;
    };
    let leaving = leaving(site);
    if crate::system::write::marker(&ended, &leaving).is_err() {
        shift_log::note(
            site,
            &format!("clock-out refused: cannot write {}", site.name("ended")),
        );
        return false;
    }
    let paused = crate::shift::shift_history::unfinished(site) == Some(true);
    if paused {
        crate::shift::shift_history::pause_at_end(site, at);
    }
    close_usage(site, at);
    if armed.is_there() {
        if let Err(e) = fs::remove_file(&armed) {
            shift_log::note(site, &format!("the armed marker was not removed: {e}"));
        }
    }
    disarm_copies(site, &run);
    release_lease(site);
    // What an agent still uses goes once it has left.
    if leaving::agents_stay(site) {
        leaving::see_off(site);
    } else if let Err(why) = resources::release_all(site, &run) {
        // One that fails stays on record, and Archive tries it again.
        eprintln!("nightshift: {why}");
    }
    let id = crate::checkout::work_target::policy_shift_id(site).unwrap_or_default();
    // The morning page reads endedAt from this record, so it is written before the page.
    let named = if id.is_empty() { "unknown" } else { &id };
    record_ending(site, named, paused, &leaving);
    draw_records(site, &id);
    crate::record::shared_records::settle(site);
    receipts_commit(site, summary);
    if site.path("pending-filing").is_some_and(|p| p.holds_file()) {
        shift_log::note(
            site,
            "archive.automatic is on - filing is due for this shift",
        );
    }
    end_watchman(site);
    crate::receipt::computer_use::start_last(site);
    crate::checkout::worktree_cleanup::start(site, true);
    crate::leftovers::start(site);
    whistle(site, summary);
    is_plain_file(&ended) && !armed.is_there()
}

/// The shift's usage closed: the worker's own record, the items worked without hooks read back
/// from the transcript, and the open item's session.
fn close_usage(site: &Site, at: i64) {
    crate::host::host_adapter::worker_usage_record(site);
    // A stop-work order already started the reading; clock-out does not wait on it again.
    if site.path("stop").is_some_and(|stop| stop.is_there()) {
        gate_usage::start_settle(site, at);
        return;
    }
    if gate_usage::rebuild_unhooked(site).is_err() {
        shift_log::note(
            site,
            "usage: items worked without hooks could not be read back from the session transcript",
        );
    }
    if let Err(e) = gate_usage::flush(site, Some(at)) {
        shift_log::note(
            site,
            &format!("usage: the open item's session was not closed: {e}"),
        );
    }
}

/// The pages the ended shift `id` leaves: the decisions pages, and the morning receipt unless the
/// owner turned it off.
fn draw_records(site: &Site, id: &str) {
    if let Err(e) = decision_pages::build(site) {
        shift_log::note(site, &format!("the decisions pages were not rebuilt: {e}"));
    }
    if pref(site, "handoff", "enabled") == "false" {
        shift_log::note(
            site,
            "morning receipt disabled by the owner (handoff.enabled) - every record stands",
        );
    } else {
        morning_receipt(site, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_receipts_commit_that_could_not_stage_says_so() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let dir = scratch.path();
        let ok = |code| code == 0;
        git::exchange(dir, &["init", "-q"], b"", ok).expect("a repository");
        fs::write(dir.join("receipt.md"), "# Done\n").expect("a record");
        let lock = dir.join(".git/index.lock");
        fs::write(&lock, "").expect("another Git holds the index");
        let refused = commit_all(dir, "the shift ended").expect_err("nothing was staged");
        assert!(refused.contains("index.lock"), "{refused}");

        fs::remove_file(&lock).expect("the other Git is through");
        assert_eq!(commit_all(dir, "the shift ended"), Ok(()));
        assert_eq!(commit_all(dir, "nothing new"), Ok(()));
        let (_, log) = git::exchange(dir, &["log", "--format=%s"], b"", ok).expect("the log");
        assert_eq!(String::from_utf8_lossy(&log).trim(), "the shift ended");
    }
}
