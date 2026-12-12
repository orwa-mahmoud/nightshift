//! What each host does differently at hook time, behind one trait. The shared hooks ask the
//! adapter and never name a host; a new host is one more adapter and its descriptor.

use std::fs;
use std::path::Path;

use crate::fence::lease_pid_live;
use crate::lease;
use crate::shift_records::session_line;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// Hook-time behaviour that differs between hosts. Every method has the behaviour most hosts
/// share; an adapter overrides only what its host does differently.
pub trait HostAdapter {
    /// The host's descriptor name.
    fn name(&self) -> &'static str;

    /// Whether this copy stands down for a conversation another host owns (`transcript` is the
    /// conversation's transcript path).
    fn stands_down(&self, _site: &Site, _transcript: &str) -> bool {
        false
    }

    /// Whether a stop with this status is the owner's own stop button: released without
    /// reinjecting or clocking out.
    fn stop_released(&self, _stop_status: &str) -> bool {
        false
    }

    /// Whether `session` is a conversation the shift has moved away from.
    fn stale_origin(&self, _site: &Site, _session: &str) -> bool {
        false
    }

    /// What a conversation the shift moved away from is told; `None` when it cannot be said.
    fn stale_origin_message(&self, _site: &Site, _workspace: &Path) -> Option<String> {
        None
    }

    /// Whether a prompt typed into a conversation the shift moved away from still goes through.
    fn prompt_allowed_at_stale_origin(&self, _prompt: &str) -> bool {
        true
    }

    /// Whose session end is the owner's hand on the door, for a host that decides it itself:
    /// `Some(true)` this session's, `Some(false)` not; `None` leaves it to the shared rule.
    fn session_end_owner(&self, _site: &Site, _session: &str) -> Option<bool> {
        None
    }
}

/// Claude Code.
pub struct Claude;
/// Codex.
pub struct Codex;
/// Cursor.
pub struct Cursor;
/// Antigravity.
pub struct Antigravity;

impl HostAdapter for Claude {
    fn name(&self) -> &'static str {
        "claude"
    }

    /// Cursor IDE also runs the Claude marketplace hooks: inside a Cursor conversation (a
    /// transcript under `.cursor`, or a session recorded as Cursor's) the Cursor copy owns the
    /// shift.
    fn stands_down(&self, site: &Site, transcript: &str) -> bool {
        transcript.contains("/.cursor/") || crate::shift_records::session_host(site) == "cursor"
    }
}

impl HostAdapter for Codex {
    fn name(&self) -> &'static str {
        "codex"
    }
}

impl HostAdapter for Antigravity {
    fn name(&self) -> &'static str {
        "antigravity"
    }

    /// Cancelling the turn in the agent panel sends `USER_CANCELED`.
    fn stop_released(&self, stop_status: &str) -> bool {
        stop_status == "USER_CANCELED"
    }
}

impl HostAdapter for Cursor {
    fn name(&self) -> &'static str {
        "cursor"
    }

    /// The live Stop button sends `aborted`; `error` is not the owner.
    fn stop_released(&self, stop_status: &str) -> bool {
        stop_status == "aborted"
    }

    /// The origin IDE tab once a CLI worker that a revival ran holds the shift.
    fn stale_origin(&self, site: &Site, session: &str) -> bool {
        let record = session_line(site, 1);
        let worker = cursor_worker_id(site);
        !record.is_empty()
            && !worker.is_empty()
            && !session.is_empty()
            && session == record
            && session != worker
            && cursor_worker_ran(site)
    }

    fn stale_origin_message(&self, site: &Site, workspace: &Path) -> Option<String> {
        let worker = cursor_worker_id(site);
        let workspace = workspace.display().to_string();
        if worker.is_empty() || workspace.is_empty() {
            return None;
        }
        Some(format!(
            "BLOCKED: this shift session died and continued in a recovered CLI session. To see it, run this in a terminal: agent --resume=\"{worker}\" --workspace \"{workspace}\". To stop it from this chat, ask Nightshift to stop."
        ))
    }

    /// The owner asking this tab to end the shift, not ordinary work on the dead thread.
    fn prompt_allowed_at_stale_origin(&self, prompt: &str) -> bool {
        regex::RegexBuilder::new(
            r"ask[[:space:]]+nightshift[[:space:]]+to[[:space:]]+stop|[[:space:]/]nightshift[[:space:]]+stop|/nightshift:stop|stop[[:space:]]+the[[:space:]]+shift",
        )
        .case_insensitive(true)
        .build()
        .is_ok_and(|re| re.is_match(prompt))
    }

    /// The CLI worker's once one has run, otherwise the recorded conversation's, and only for a
    /// session the record names as Cursor's.
    fn session_end_owner(&self, site: &Site, session: &str) -> Option<bool> {
        let Some(file) = site.path("session").filter(|p| is_plain_file(p)) else {
            return Some(true);
        };
        let record = line_of(&file, 1);
        let worker = cursor_worker_id(site);
        if !worker.is_empty() && cursor_worker_ran(site) {
            if session.is_empty() || session != worker {
                return Some(false);
            }
        } else if !record.is_empty() && !session.is_empty() && session != record {
            return Some(false);
        }
        let host = line_of(&file, 5);
        Some(host.is_empty() || host == "cursor")
    }
}

fn line_of(file: &Path, n: usize) -> String {
    fs::read_to_string(file)
        .ok()
        .and_then(|t| t.lines().nth(n - 1).map(str::to_owned))
        .unwrap_or_default()
}

/// The CLI conversation a Cursor revival minted, from the worker record's first line.
#[must_use]
pub fn cursor_worker_id(site: &Site) -> String {
    site.path("worker")
        .filter(|p| is_plain_file(p))
        .map(|p| line_of(&p, 1))
        .unwrap_or_default()
}

/// Whether the punch list moved under a Cursor worker: the shift ended, or a box is ticked.
fn cursor_shift_moved(site: &Site) -> bool {
    if site.path("ended").is_some_and(|e| is_plain_file(&e)) {
        return true;
    }
    site.path("punch-list")
        .and_then(|p| crate::punch_file::count(&p, 'x'))
        .is_some_and(|n| n > 0)
}

/// Whether a recorded Cursor worker holds the shift: a revival ran it (the lease carries a
/// recovery nonce and its process), and that process is alive or the shift moved under it.
#[must_use]
pub fn cursor_worker_ran(site: &Site) -> bool {
    if cursor_worker_id(site).is_empty() {
        return false;
    }
    let Some(lease) = lease::load(site) else {
        return false;
    };
    if lease.host != "cursor" || lease.nonce.is_empty() || lease.pid.is_empty() {
        return false;
    }
    lease_pid_live(&lease) || cursor_shift_moved(site)
}

/// The adapter for `host`, when it is one this plugin ships.
#[must_use]
pub fn for_host(host: &str) -> Option<&'static dyn HostAdapter> {
    match host {
        "claude" => Some(&Claude),
        "codex" => Some(&Codex),
        "cursor" => Some(&Cursor),
        "antigravity" => Some(&Antigravity),
        _ => None,
    }
}
