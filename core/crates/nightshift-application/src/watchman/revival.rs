//! Bringing a shift back after its session stops: pausing for a limit, the ladder of fresh and
//! resumed sessions, moving to the next coordinator, and telling the owner when nothing revives it.

use crate::crew::coordinator;
use crate::host::accounts;
use crate::host::prompt::Prompt;
use crate::host::usage;
use crate::shift::idle;
use crate::shift::lease;
use crate::shift::shift_records;
use crate::shift::watch;
use crate::system::process;
use nightshift_domain::outage;

use super::host::{Spawned, WatchHost};
use super::pace::Pace;
use super::standing_down::disarmed_or_blocked;
use super::watched::{detail, Watch};
use super::{hold_reason, Wake};

pub(super) fn pause(w: &Watch, why: &str) {
    if let Err(e) = usage::pause(&w.site, why, None) {
        eprintln!("nightshift: the pause was not recorded: {e}");
    }
}

/// What a session that goes on is told: the owner's revival prompt, then what still holds a shift
/// whose items are all done, which such a session would otherwise look at and stop again.
fn resume_prompt(w: &Watch) -> Prompt {
    let base = &w.prompt_resume_base;
    match crate::shift::closing::left_to_write(&w.site) {
        Some(left) => Prompt {
            text: format!("{}\n\n{}", base.text, left.trim_end()),
            ..base.clone()
        },
        None => base.clone(),
    }
}

/// What a fresh session is started with: the owner's revival prompt, then the short handoff made
/// from the shift's records as they stand now.
pub(super) fn fresh_prompt(w: &Watch) -> Prompt {
    let base = &w.prompt_fresh_base;
    Prompt {
        text: format!("{}\n\n{}", base.text, crate::shift::handoff::brief(&w.site)),
        ..base.clone()
    }
}

/// Start the coordinator on its next destination as a background worker, then hand the watch to
/// that host's watchman. `Some` ends this watch.
pub(super) fn switch_coordinator(
    w: &Watch,
    dest: &coordinator::Dest,
    why: &'static str,
    reset: Option<i64>,
) -> Option<u8> {
    let left = shift_records::session_host(&w.site);
    let scope = crate::shift::recovery::effective_scope(&w.site, &dest.host);
    let env_name = crate::host::hosts::field(&dest.host, "PROJECT_ENV")
        .and_then(|e| e.split_whitespace().next().map(str::to_owned))
        .unwrap_or_else(|| "NIGHTSHIFT_PROJECT_DIR".into());
    let out = w
        .path("worker-output")
        .unwrap_or_else(|| w.site.state().root().join("worker-output.log"));
    // The new session starts from the shift's records alone: nothing of the old conversation,
    // on whatever host or connection it was held, goes with it.
    let prompt = fresh_prompt(w);
    let account = accounts::carried(&dest.host);
    let failed = |w: &Watch, why: &str| {
        accounts::go_back(&dest.host, account.clone());
        lease::report("restored", lease::restore_interactive(&w.site));
        w.tell(&format!(
            "watchman: could not start the Coordinator on {}: {why}",
            dest.host
        ));
    };
    // A destination on another provider connection runs with that connection's own settings, and the
    // watchman that takes over reads what it says there.
    accounts::take_on(&dest.host, &dest.connection);
    let connection_env = if dest.connection.is_empty() {
        Vec::new()
    } else {
        match crate::app::agents::environment_for(&dest.host, Some(&dest.connection)) {
            Ok(env) => env,
            Err(why) => {
                failed(
                    w,
                    &format!("its connection {} cannot be used: {why}", dest.connection),
                );
                return None;
            }
        }
    };
    let spec = crate::crew::worker::Spec {
        ns: &w.program,
        host: &dest.host,
        work: &w.work_target,
        project_env: &env_name,
        output: &out,
        scope: &scope,
        prompt: &prompt,
        model: &dest.model,
        effort: &dest.effort,
        extra: &[],
        env: &connection_env,
        connection: &dest.connection,
    };
    let pid = match crate::crew::worker::start_background(&w.site, &spec) {
        Ok(pid) => pid,
        Err(why) => {
            failed(w, &why.words(&dest.host, &dest.host).0);
            return None;
        }
    };
    let session = w
        .path("worker-result")
        .and_then(|f| crate::system::fs::read_to_string(f).ok())
        .and_then(|t| {
            t.lines()
                .filter_map(|l| l.strip_prefix("session="))
                .next_back()
                .map(str::to_owned)
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "switched".into());
    let start = lease::load(&w.site).map_or_default(|l| l.start);
    let caller = crate::host::ownership::Caller {
        host: dest.host.clone(),
        pid: pid.to_string(),
        start,
        ..Default::default()
    };
    if crate::host::ownership::session_replace_for(&w.site, &caller, &session).is_err() {
        // The started worker is stopped: no coordinator runs without its record.
        if !process::signal(pid, process::Signal::Term) {
            eprintln!("nightshift: the coordinator worker {pid} was not stopped");
        }
        failed(w, "its conversation could not be recorded");
        return None;
    }
    coordinator::announce(&w.site, &left, dest, why, reset);
    release_to(w, &dest.host);
    Some(0)
}

/// Start the new host's watchman once this one has exited, and release this watch.
pub(super) fn release_to(w: &Watch, host: &str) {
    let mut argv = vec![
        w.program.display().to_string(),
        "start-watchman".to_owned(),
        "--project".to_owned(),
        w.project.display().to_string(),
        "--host".to_owned(),
        host.to_owned(),
    ];
    if let Some(shift) = w.site.selected_shift().filter(|s| !s.is_empty()) {
        argv.extend(["--shift".to_owned(), shift]);
    }
    if let Err(e) = crate::system::process::detach_after(
        crate::system::env::process_id(),
        &w.project,
        &argv,
        &["NIGHTSHIFT_WATCH_AGENT"],
    ) {
        w.log(&format!(
            "watchman: the {host} watchman was not started: {e}"
        ));
    }
    if let Err(e) = crate::system::fs::remove_file(&w.pidfile) {
        eprintln!("nightshift: {} was not released: {e}", w.pidfile.display());
    }
}

/// What ended the climb of the retry ladder.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    /// Every attempt failed, or the climb goes on.
    #[default]
    Spent,
    Revived,
    /// The shift no longer needs a revival, or somebody works it.
    Aborted,
    /// A usage limit holds the remaining attempts.
    LimitHeld,
    /// The host refused the launch because its CLI is signed out: no launch can take until it is not.
    SignedOut,
}

/// The retry ladder: how far it was climbed, and how it ended.
#[derive(Default)]
pub(super) struct Ladder {
    attempt: usize,
    total: usize,
    end: End,
}

/// Climb the retry ladder: one attempt per spacing and one last, held when the site no longer
/// needs a revival. `Err` ends the watch.
pub(super) fn climb(w: &mut Watch, h: &mut dyn WatchHost, verdict: &str) -> Result<Ladder, u8> {
    let mut spacing: Vec<String> = w
        .retry_spacing
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    spacing.push(String::new());
    let mut l = Ladder {
        total: spacing.len(),
        ..Ladder::default()
    };
    for gap in &spacing {
        l.attempt += 1;
        if !rung(w, h, verdict, &mut l)? {
            break;
        }
        h.rebaseline(w);
        let Ok(seconds) = gap.parse::<u64>() else {
            break;
        };
        crate::system::clock::sleep(std::time::Duration::from_secs(seconds));
    }
    Ok(l)
}

/// One attempt of the ladder. Answers whether the climb goes on: not once the session is
/// revived, the attempts are held, or a usage limit or a refused recovery ends them. `Err` ends
/// the watch.
pub(super) fn rung(
    w: &mut Watch,
    h: &mut dyn WatchHost,
    verdict: &str,
    l: &mut Ladder,
) -> Result<bool, u8> {
    match disarmed_or_blocked(w, h) {
        Some(Wake::Exit(code)) => return Err(code),
        Some(Wake::Next) => {
            l.end = End::Aborted;
            return Ok(false);
        }
        None => {}
    }
    if l.attempt > 1 {
        if let Some(why) = hold_reason(w, h) {
            w.log(&format!(
                "watchman: {why} during retries — holding the remaining attempts"
            ));
            l.end = End::Aborted;
            return Ok(false);
        }
    }
    let label = h.rung_label(w, l.attempt, l.total);
    detail(&format!(
        "watchman: resume attempt {} of {} ({label})",
        l.attempt, l.total
    ));
    w.begin_try();
    match h.spawn(w, l.attempt, l.total) {
        Spawned::Revived => {
            l.end = End::Revived;
            coordinator::clear(&w.site);
            return Ok(false);
        }
        Spawned::Aborted => {
            w.log("watchman: session activity while the revival was prepared — holding the remaining attempts");
            l.end = End::Aborted;
            return Ok(false);
        }
        Spawned::Failed => {}
    }
    after_failed_rung(w, h, verdict, l)
}

/// After a failed attempt: a launch the host reports as failed for good, or launches that keep
/// failing at once, move the coordinator without waiting out a limit that is not there; a turn
/// that ended at a usage limit holds the rest. Answers whether the climb goes on.
pub(super) fn after_failed_rung(
    w: &mut Watch,
    h: &mut dyn WatchHost,
    verdict: &str,
    l: &mut Ladder,
) -> Result<bool, u8> {
    let output = w
        .path("worker-output")
        .unwrap_or_else(|| w.site.state().root().join("worker-output.log"));
    let from = w.last_try.borrow().output_from;
    if let Some(coordinator::Decision::Switch { dest, why, reset }) =
        coordinator::launch_failed(&w.site, &output, from)
    {
        if let Some(code) = switch_coordinator(w, &dest, why, reset) {
            return Err(code);
        }
    }
    if w.cause() == outage::SIGNED_OUT {
        l.end = End::SignedOut;
        return Ok(false);
    }
    if matches!(verdict, "idle" | "limited") {
        let host = shift_records::session_host(&w.site);
        if crate::host::host_adapter::for_host(&host)
            .is_some_and(|a| a.limit_turn_ended(&w.limit_record(h), false))
        {
            l.end = End::LimitHeld;
            return Ok(false);
        }
    }
    if let Some(coordinator::Decision::Switch { dest, why, reset }) =
        coordinator::refuse(&w.site, &w.limit_record(h), &output, from)
    {
        if let Some(code) = switch_coordinator(w, &dest, why, reset) {
            return Err(code);
        }
    }
    Ok(!w.recovery_refused)
}

/// Record that the session is gone, from its last sign of work on: a watchman finds that out only
/// at its next look, and nobody worked in between. A session that left no sign is gone from now on,
/// and a round that tries again adds nothing.
fn interrupted(w: &Watch, pace: &mut Pace, writer: &str, verdict: &str) {
    let last = crate::host::turn::last_work(&w.site).max(pace.seen_running);
    let since = last.map_or_else(
        || Ok(crate::system::clock::epoch_now()),
        |last| crate::shift::shift_history::session_gone(&w.site, last),
    );
    let since = since.unwrap_or_else(|e| {
        eprintln!("nightshift: the pause was not recorded: {e}");
        crate::system::clock::epoch_now()
    });
    if pace.gone_since.replace(since) == Some(since) {
        return;
    }
    crate::shift::events::record_at(
        &w.site,
        writer,
        crate::shift::events::note(
            nightshift_domain::events::Kind::Interrupted,
            "",
            "",
            &format!("the watchman found the session {verdict}"),
        ),
        since,
    );
}

pub(super) fn revive(w: &mut Watch, h: &mut dyn WatchHost, pace: &mut Pace, verdict: &str) -> Wake {
    if idle::revival_blocked(&w.site) {
        w.note("idle-stuck", "");
        "stuck".clone_into(&mut pace.standby_prev);
        pace.down_notified = false;
        return Wake::Next;
    }
    if pace.signed_out && still_signed_out(w) {
        return Wake::Next;
    }
    pace.standby_prev.clear();
    let continuing = super::deaths::continuing(w);
    // Either prompt says how the shift stands at this moment.
    w.prompt_resume = resume_prompt(w);
    w.prompt_fresh = fresh_prompt(w);
    let sid = w.session();
    let writer = crate::shift::events::writer(&format!("watchman-{}", w.host));
    if !matches!(verdict, "limited" | "idle") {
        interrupted(w, pace, &writer, verdict);
    }
    crate::shift::events::record(
        &w.site,
        &writer,
        crate::shift::events::note(
            nightshift_domain::events::Kind::Attempt,
            "",
            "",
            &format!("revival after {verdict}"),
        ),
    );
    detail(&format!(
        "watchman: the session {} — reviving it",
        how_it_stopped(verdict)
    ));
    w.recovery_refused = false;
    pace.round_from = crate::system::clock::epoch_now();
    let l = match climb(w, h, verdict) {
        Ok(l) => l,
        Err(code) => return Wake::Exit(code),
    };
    if l.end != End::Revived && l.attempt > 0 {
        h.restore_lease(w);
    }
    if l.end == End::Aborted {
        idle::note_busy(&w.site);
    }
    if l.end == End::SignedOut {
        signed_out(w, h, pace, l.attempt);
    } else if l.end == End::Revived {
        crate::shift::events::record(
            &w.site,
            &writer,
            crate::shift::events::note(
                nightshift_domain::events::Kind::Revived,
                "",
                "",
                "the revival took",
            ),
        );
        revived(w, h, pace, verdict, sid.is_empty(), &l);
    } else if w.recovery_refused {
        pace.failed(w, &w.cause(), l.attempt, None);
    } else if l.end != End::Aborted {
        failed_revival(w, h, pace, verdict, l.attempt, l.end == End::LimitHeld);
    }
    if l.attempt > 0 && !matches!(l.end, End::Aborted | End::LimitHeld | End::SignedOut) {
        super::deaths::after_revival(w, verdict, l.end == End::Revived, continuing);
    }
    Wake::Next
}

/// Whether the agent's CLI still says it is signed out, which costs no launch to ask. One that
/// cannot say, or says it is signed in, is tried again, less often each time it is refused.
fn still_signed_out(w: &Watch) -> bool {
    if crate::host::hosts::sign_in_of(w.host) != "no" {
        return false;
    }
    w.note("signed-out", "");
    true
}

/// The agent's CLI is signed out, so no launch can take: say it once, in the shift log, to the
/// owner's notify command and as a notice, then only ask the CLI until it is signed in again.
fn signed_out(w: &Watch, h: &dyn WatchHost, pace: &mut Pace, tries: usize) {
    // Whether an idle episode was open decides nothing: the session was never reached.
    let _ = idle::after_revival(&w.site, false);
    w.note("signed-out", "");
    let account = accounts::told_of_shift(&w.site, w.host);
    let title = accounts::title(w.host, account.as_deref());
    let how = accounts::sign_in_command(w.host, account.as_deref()).map_or_else(
        || "sign it in".to_owned(),
        |command| format!("run `{command}`"),
    );
    let line = format!("{title} is signed out, so the shift waits: {how}, or press Sign in on the app's Agents page, and it goes on by itself");
    pace.failed(
        w,
        outage::SIGNED_OUT,
        tries,
        Some(&format!("watchman: {line}")),
    );
    if pace.signed_out {
        return;
    }
    pace.signed_out = true;
    watch::park_minute(&w.site, &line);
    if !w.notify.is_empty() && !pace.down_notified {
        pace.down_notified = true;
        notify_down(w, h);
    }
}

/// A revival took: forget the idle episode, and record how the session had stopped.
pub(super) fn revived(
    w: &Watch,
    h: &dyn WatchHost,
    pace: &mut Pace,
    verdict: &str,
    unrecorded: bool,
    l: &Ladder,
) {
    // Whether an idle episode was open decides nothing once the revival took.
    let _ = idle::after_revival(&w.site, true);
    if let Some(o) = &mut pace.outage {
        o.tries += l.attempt;
    }
    pace.moved(w, outage::BROUGHT_BACK);
    let code = if (w.agent_is_default && l.attempt >= l.total && l.total > 1) || unrecorded {
        "fresh-fallback"
    } else if verdict == "idle" {
        "idle-after-limit"
    } else {
        "revived"
    };
    w.note(code, "");
    h.log_revived(w, how_it_stopped(verdict));
}

/// How the session had stopped, by the verdict on it.
fn how_it_stopped(verdict: &str) -> &'static str {
    match verdict {
        "wedge" => "stopped at an errored turn",
        "limited" | "idle" => "stopped at a usage limit",
        _ => "died",
    }
}

pub(super) fn failed_revival(
    w: &Watch,
    h: &dyn WatchHost,
    pace: &mut Pace,
    verdict: &str,
    attempt: usize,
    limit_held: bool,
) {
    if !idle::after_revival(&w.site, false) {
        if limit_held || verdict == "idle" {
            w.note("idle-after-limit", "revival failed; knocking again");
        } else {
            w.note("exhausted-retry", "");
        }
    }
    let cause = if limit_held {
        outage::USAGE_LIMIT.to_owned()
    } else {
        w.cause()
    };
    if !limit_held && cause == outage::USAGE_LIMIT {
        pause(w, "usage limit");
    }
    pace.failed(w, &cause, attempt, Some(&outage::started_line(&cause)));
    if !limit_held && !w.notify.is_empty() && !pace.down_notified {
        pace.down_notified = true;
        notify_down(w, h);
    }
}

/// Runs the owner's notify command once the session is down and revival failed, with how to
/// resume it when the host has a way.
pub(super) fn notify_down(w: &Watch, h: &dyn WatchHost) {
    let resume = h.resume_command(w);
    let summary = if resume.is_empty() {
        "nightshift: the shift session is down and revival failed — it needs you".to_owned()
    } else {
        format!("nightshift: the shift session is down and revival failed — it needs you: {resume}")
    };
    if let Some(wrong) = crate::shift::notify::ring(&w.notify, &summary) {
        w.log(&format!("watchman: {wrong}"));
    }
}
