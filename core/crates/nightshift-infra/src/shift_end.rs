//! The one terminal sequence every host gate and the watchman end a shift through: the ended
//! marker, the shift disarmed, its agents stopped, its usage closed and its lease released, then
//! the records a morning reads drawn. Later steps log a failure and carry on; the release stands
//! once the ended marker is a real file and the armed marker is gone.

use std::fs;
use std::process::{Command, Stdio};

use nightshift_domain::agent_line;
use nightshift_domain::punch;

use crate::clock::{epoch_now, today};
use crate::prefs::pref;
use crate::shift_records::{receipts_enabled, session_present};
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{
    archive, control, decision_pages, gate_usage, lease, receipts_index, resources, shift_log,
    subagent_work,
};

/// The fields of the ending record that name the worker which ended the shift.
const LEAVING_PID: &str = "workerPid";
const LEAVING_START: &str = "workerStart";

/// A rules-file knob: the session override when one is set, else the file's top-level value.
#[must_use]
pub fn rule(site: &Site, key: &str, env: &str) -> String {
    if let Ok(v) = std::env::var(env) {
        if !v.is_empty() {
            return v;
        }
    }
    if !site.path("rules").is_some_and(|r| r.is_file()) {
        return String::new();
    }
    crate::rules_loader::load(
        site,
        crate::rules_loader::Strictness::Lenient,
        &crate::decisions::ParkNotice,
    )
    .ok()
    .and_then(|r| r.get_scalar(key))
    .unwrap_or_default()
}

/// Release the lease, retrying once when its lock is busy, with the calls and the turn of the
/// conversation that held it.
fn release_lease(site: &Site) {
    if let Err(e) = crate::open_calls::forget(site).and(crate::turn::began(site)) {
        shift_log::note(
            site,
            &format!("the calls of the conversation stay on record: {e}"),
        );
    }
    if lease::release(site).is_err() {
        std::thread::sleep(std::time::Duration::from_millis(200));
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
    let pid = crate::records::field(&ended, LEAVING_PID).filter(|pid| !pid.is_empty())?;
    let start = crate::records::field(&ended, LEAVING_START).unwrap_or_default();
    (crate::process::recorded(&pid, &start) == crate::process::Alive::Yes).then_some(pid)
}

/// Record the ending. A shift that is done gets what its filing needs: its archive folder, claimed
/// now under its name, and when the owner asked for filing at clock-out, the pending-filing
/// marker. One that only paused claims nothing in the archive and is never due for filing.
fn record_ending(site: &Site, id: &str, paused: bool, leaving: &str) {
    let text = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let name = punch::shift_name(&text);
    let folder = if paused {
        String::new()
    } else {
        archive::archive_dir(site, &today(), id, &name)
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()))
            .unwrap_or_default()
    };
    let host = if session_present(site) {
        crate::shift_records::session_host(site)
    } else {
        String::new()
    };
    if let Some(ended) = site.path("ended") {
        // Read at Archive, when the policy that froze it may be filed already.
        let keeps = if crate::worktree_cleanup::enabled(site) == Ok(false) {
            format!("{}=false\n", crate::worktree_cleanup::SETTING)
        } else {
            String::new()
        };
        let record = format!(
            "shiftId={id}\narchiveRoot={}\narchiveLayout={}\nshiftName={name}\narchiveFolder={folder}\nhost={host}\n{keeps}{leaving}endedAt={}\n",
            pref(site, "archive", "root"),
            archive::layout(site),
            epoch_now()
        );
        if let Err(e) = crate::write::marker(&ended, &record) {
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
        if let Err(e) = crate::write::drop_path(&pending) {
            shift_log::note(
                site,
                &format!("the pending-filing marker was not removed: {e}"),
            );
        }
        return;
    }
    if site.state().root().is_dir() && pref(site, "archive", "automatic") == "true" {
        if let Err(e) = crate::write::marker(&pending, &format!("date={}\nshiftId={id}\n", today()))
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
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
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
    if dir.is_symlink() || (dir.exists() && !dir.is_dir()) {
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
    if fs::symlink_metadata(&out).is_ok() {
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
    let history = crate::shift_history::read(site);
    if out.is_file() && history.pauses.iter().any(|p| p.to.is_some()) {
        crate::morning::redraw_pages(site, &[out]);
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
    if !site.path("receipts-repo").is_some_and(|r| r.is_dir()) {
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
    let ns = site.state().root();
    let add = Command::new("git")
        .arg("-C")
        .arg(ns)
        .args(["add", "-A"])
        .output();
    if let Err(e) = add {
        shift_log::note(site, &format!("receipts commit failed: {e}"));
        return;
    }
    match Command::new("git")
        .arg("-C")
        .arg(ns)
        .args([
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
        ])
        .output()
    {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            if !text.contains("nothing to commit") && !text.contains("nothing added") {
                shift_log::note(
                    site,
                    &format!(
                        "receipts commit failed: {}",
                        text.lines().next().unwrap_or("")
                    ),
                );
            }
        }
        Err(e) => shift_log::note(site, &format!("receipts commit failed: {e}")),
    }
}

/// Fire the owner's notify command once per shift with a one-line summary. Its output stays
/// discarded, since it may carry a token; its status is the record.
fn whistle(site: &Site, summary: &str) {
    let notify = rule(site, "notifyCommand", "NIGHTSHIFT_NOTIFY_CMD");
    if notify.is_empty() {
        return;
    }
    let Some(notified) = site.path("notified") else {
        return;
    };
    if notified.is_symlink() && fs::remove_file(&notified).is_err() {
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
    let status = crate::process::owner_command(&notify, &[summary])
        .env("NIGHTSHIFT_SUMMARY", summary)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => shift_log::note(
            site,
            &format!("whistle: notifyCommand exited {}", s.code().unwrap_or(-1)),
        ),
        Err(e) => shift_log::note(site, &format!("whistle: notifyCommand did not run: {e}")),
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
    if pid == std::process::id().to_string() {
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
    if crate::write::marker(&ended, "").is_err() {
        shift_log::note(
            site,
            &format!("clock-out refused: cannot write {}", site.name("ended")),
        );
        return false;
    }
    crate::review_steps::over(
        site,
        !crate::reading::finished(&site.for_shift(parent), &agent),
    );
    crate::host_adapter::worker_usage_record(site);
    if subagent_work::close(site)
        .and_then(|()| gate_usage::handback(site))
        .is_err()
    {
        shift_log::note(
            site,
            &agent_line::line(&agent, "could not close its item's session"),
        );
    }
    if armed.exists() {
        if let Err(e) = fs::remove_file(&armed) {
            shift_log::note(site, &format!("the armed marker was not removed: {e}"));
        }
    }
    release_lease(site);
    shift_log::note(
        &site.for_shift(parent),
        &agent_line::line(&agent, &format!("clocked out: {summary}")),
    );
    is_plain_file(&ended) && !armed.exists()
}

/// End the shift with `summary`. `false` when the ended marker could not be written, or the shift
/// is still armed afterwards.
#[must_use]
pub fn end(site: &Site, summary: &str) -> bool {
    if !site.state().root().is_dir() {
        return false;
    }
    let run = site.selected_shift().unwrap_or_default();
    if let Some(parent) = site.parent_shift() {
        return agent_end(site, &parent, summary);
    }
    let at = epoch_now();
    // Whatever ends the shift ends its agents.
    if let Err(e) = control::stop_agents(site, &run, "stopped with its shift") {
        shift_log::note(site, &format!("its agents were not all stopped: {e}"));
    }
    let (Some(ended), Some(armed)) = (site.path("ended"), site.path("armed")) else {
        return false;
    };
    let leaving = leaving(site);
    if crate::write::marker(&ended, &leaving).is_err() {
        shift_log::note(
            site,
            &format!("clock-out refused: cannot write {}", site.name("ended")),
        );
        return false;
    }
    let paused = crate::shift_history::unfinished(site) == Some(true);
    if paused {
        crate::shift_history::pause_at_end(site, at);
    }
    close_usage(site, at);
    if armed.exists() {
        if let Err(e) = fs::remove_file(&armed) {
            shift_log::note(site, &format!("the armed marker was not removed: {e}"));
        }
    }
    release_lease(site);
    // One that fails stays on record, and Archive tries it again.
    if let Err(why) = resources::release_all(site, &run) {
        eprintln!("nightshift: {why}");
    }
    let id = crate::work_target::policy_shift_id(site).unwrap_or_default();
    // The morning page reads endedAt from this record, so it is written before the page.
    let named = if id.is_empty() { "unknown" } else { &id };
    record_ending(site, named, paused, &leaving);
    draw_records(site, &id);
    if !paused {
        file_records(site, &id);
    }
    crate::shared_records::settle(site);
    receipts_commit(site, summary);
    if site.path("pending-filing").is_some_and(|p| p.is_file()) {
        shift_log::note(
            site,
            "archive.automatic is on - filing is due for this shift",
        );
    }
    end_watchman(site);
    crate::computer_use::start_last(site);
    crate::worktree_cleanup::start(site, true);
    whistle(site, summary);
    is_plain_file(&ended) && !armed.exists()
}

/// The shift's usage closed: the worker's own record, the items worked without hooks read back
/// from the transcript, and the open item's session.
fn close_usage(site: &Site, at: i64) {
    crate::host_adapter::worker_usage_record(site);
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

/// The policy and the findings of the shift `id`, which is done, join its archive folder. A paused
/// shift goes on with both where they are.
fn file_records(site: &Site, id: &str) {
    let project = project_arg(site);
    if site.path("shift-policy").is_some_and(|p| is_plain_file(&p)) {
        if let Err(e) = run_verb(site, &["shift-policy", "--project", &project, "archive"]) {
            shift_log::note(site, &format!("shift policy archive failed: {e}"));
        }
    }
    let shift = if id.is_empty() { "unknown" } else { id };
    if let Err(e) = run_verb(
        site,
        &[
            "evidence-archive",
            "--project",
            &project,
            "--shift-id",
            shift,
        ],
    ) {
        shift_log::note(site, &format!("findings archive failed: {e}"));
    }
}
