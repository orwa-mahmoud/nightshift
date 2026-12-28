//! One owner per shift, for every hook. The conversation record (`.shift-session`) keeps
//! continuity; the lease fences the process that owns that conversation after a revival. The
//! guard and the gate both run the same protocol: unbound before the first claim, rebind after
//! it, authorize once the conversation is known.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io;

use crate::host::hosts;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::control;
use crate::shift::fence::lease_pid_live;
use crate::shift::handover;
use crate::shift::lease::{self, Allows, Claimant};
use crate::shift::shift_log;
use crate::shift::shift_records::{owners_chat, session_host, session_line};
use crate::system::process::{self, Alive};

/// Which hook asks: the guard refuses with a message, the gate lets the turn end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Hardhat,
    Gate,
}

/// What the protocol decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Continue as the shift's owner.
    Owner,
    /// Not the shift's: pass through untouched.
    Pass,
    /// Fail closed with this message (the guard's refusal, the gate's hold).
    Refuse(String),
}

/// Everything the protocol knows about the caller.
#[derive(Debug, Clone, Default)]
pub struct Caller {
    pub host: String,
    pub session: String,
    pub transcript: String,
    pub pid: String,
    pub start: String,
    pub nonce: String,
    pub generation: String,
    pub revival: bool,
}

impl Caller {
    fn claimant<'a>(&'a self, session: &'a str) -> Claimant<'a> {
        Claimant {
            session,
            host: &self.host,
            pid: &self.pid,
            start: &self.start,
            nonce: &self.nonce,
            generation: &self.generation,
        }
    }
}

const RECOVERING: &str = "BLOCKED: this shift is being recovered before its new conversation is bound. Reopen the recorded conversation and retry after recovery.";

fn line_ok(s: &str) -> bool {
    !s.contains(['\n', '\r'])
}

fn session_text(c: &Caller, session: &str, transcript: &str) -> Option<String> {
    let ok = !session.is_empty()
        && [session, transcript, &c.pid, &c.start]
            .iter()
            .all(|s| line_ok(s))
        && c.pid.bytes().all(|b| b.is_ascii_digit())
        && hosts::known(&c.host);
    ok.then(|| {
        format!(
            "{session}\n{transcript}\n{}\n{}\n{}\n",
            c.pid, c.start, c.host
        )
    })
}

/// Record the first conversation of the shift. The complete file appears at once, and a second
/// first-writer loses: a record already there is never replaced here.
///
/// # Errors
/// The record is not valid, or another conversation claimed it first.
pub fn session_claim(site: &Site, c: &Caller, host: &str) -> io::Result<()> {
    let record = site
        .path("session")
        .ok_or_else(|| io::Error::other("this layout keeps no session record"))?;
    let caller = Caller {
        host: host.to_owned(),
        ..c.clone()
    };
    let text = session_text(&caller, &c.session, &c.transcript)
        .ok_or_else(|| io::Error::other("the conversation record is not valid"))?;
    if let Some(dir) = record.parent() {
        fs::create_dir_all(dir)?;
    }
    if record.is_link() {
        fs::remove_file(&record)?;
    }
    let tmp = record.with_extension(format!("tmp.{}", crate::system::env::process_id()));
    crate::system::write::replace_private(&tmp, &text)?;
    let linked = fs::hard_link(&tmp, &record);
    fs::remove_file(&tmp)?;
    linked
}

/// Replace the conversation record after a revival or an interactive reclaim. A session of the same
/// host that takes over from the owner's chat keeps on record which chat that is.
///
/// # Errors
/// The record is not valid or could not be written.
pub fn session_replace(site: &Site, c: &Caller, session: &str, transcript: &str) -> io::Result<()> {
    let record = site
        .path("session")
        .ok_or_else(|| io::Error::other("this layout keeps no session record"))?;
    let mut text = session_text(c, session, transcript)
        .ok_or_else(|| io::Error::other("the conversation record is not valid"))?;
    let first = owners_chat(site);
    if !first.is_empty() && first != session && c.host == session_host(site) {
        text.push_str(&first);
        text.push('\n');
    }
    crate::system::write::replace_private(&record, &text)
}

/// The process that owns this hook's conversation: the recorded one while it is still the same
/// process (never for a revival, which is a second process), else the nearest host ancestor.
#[must_use]
pub fn host_process(site: &Site, host: &str, revival: bool) -> (String, String) {
    if !revival {
        let pid: String = session_line(site, 3)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let start = session_line(site, 4);
        if pid.parse::<u64>().is_ok_and(|p| p > 1) && process::pid_alive(&pid) == Alive::Yes {
            let is_told = !start.is_empty() && !process::start_time(&pid).is_empty();
            if is_told && process::recorded(&pid, &start) == Alive::Yes {
                return (pid, start);
            }
        }
    }
    let pid = process::ancestor(host, crate::system::env::process_id()).unwrap_or_default();
    let start = if pid.is_empty() {
        String::new()
    } else {
        process::start_time(&pid)
    };
    (pid, start)
}

fn nonce_matches(site: &Site, c: &Caller) -> bool {
    !c.nonce.is_empty()
        && !c.generation.is_empty()
        && lease::load(site).is_some_and(|l| {
            l.host == c.host && l.generation.to_string() == c.generation && l.nonce == c.nonce
        })
}

/// Before the first claim: whether a hook with no conversation recorded may act. A revival on its
/// way that has not bound yet holds only what could be that revival.
#[must_use]
pub fn unbound(site: &Site, c: &Caller, mode: Mode, probe: bool) -> Verdict {
    if !session_line(site, 1).is_empty() {
        return Verdict::Owner;
    }
    let lease = lease::load(site);
    if let Some(l) = lease.as_ref().filter(|l| !l.nonce.is_empty()) {
        return recovering(site, c, mode, l);
    }
    let scope = lease.map_or_default(|l| l.session);
    if c.session.is_empty() || probe || c.revival || (!scope.is_empty() && scope == c.session) {
        return Verdict::Owner;
    }
    Verdict::Pass
}

/// Whether the call is made by the shift's own side: the conversation or worker that has it, one that
/// could be its revival, a Start that would take it (`probe`), or one that names no conversation. Every other
/// conversation in the project is none of the shift's business. Nothing is claimed or written.
#[must_use]
pub fn is_shifts_own(site: &Site, c: &Caller, probe: bool) -> bool {
    let record = session_line(site, 1);
    if record.is_empty() {
        return unbound(site, c, Mode::Hardhat, probe) != Verdict::Pass;
    }
    probe || c.revival || !another_conversation(site, c, &record)
}

/// Whether the process `pid` is the one recorded for the shift's conversation, still running.
#[must_use]
pub fn is_shifts_process(site: &Site, pid: &str) -> bool {
    !pid.is_empty()
        && session_pid(site) == pid
        && process::recorded(pid, &session_line(site, 4)) == Alive::Yes
}

/// Before the first claim, while a recovery holds the lease `l`: only the revival it was issued
/// to owns the shift, and the guard refuses the recorded conversation meanwhile.
fn recovering(site: &Site, c: &Caller, mode: Mode, l: &lease::Lease) -> Verdict {
    if !c.revival {
        if mode == Mode::Hardhat && (c.session.is_empty() || c.session == l.session) {
            return Verdict::Refuse(RECOVERING.into());
        }
        return Verdict::Pass;
    }
    if nonce_matches(site, c) {
        Verdict::Owner
    } else {
        refuse_or_pass(mode, RECOVERING)
    }
}

/// Whether a recorded pid is not another live worker: none recorded, the caller itself, or
/// provably dead.
fn pid_clear(recorded: &str, start: &str, caller: &str) -> bool {
    recorded.is_empty()
        || (!caller.is_empty() && recorded == caller)
        || process::recorded(recorded, start) == Alive::No
}

/// Rebuild a lease the shift can no longer use, once the pids in the lease, the conversation
/// record and the watchman prove no other worker is alive.
fn lease_recover(site: &Site, c: &Caller, session: &str) -> bool {
    if session.is_empty() || !hosts::known(&c.host) {
        return false;
    }
    if !lease_clear(site, c) || !session_clear(site, c) || !watchman_clear(site, c) {
        return false;
    }
    if control::lease_reset_stale(site).is_err()
        || lease::claim_initial(site, &c.claimant(session)).is_err()
    {
        return false;
    }
    if let Err(e) = shift_log::append(site, "lease rebuilt; no other worker was alive") {
        eprintln!("nightshift: the shift log was not written: {e}");
    }
    true
}

/// The state file `key`, when anything is at its path.
fn present(site: &Site, key: &str) -> Option<std::path::PathBuf> {
    site.path(key).filter(|p| p.is_named())
}

/// Whether the file at `p` opens for reading.
fn readable(p: &std::path::Path) -> bool {
    fs::File::open(p).is_ok()
}

/// Whether the lease names no other live process: absent, a link, or readable with a pid that
/// is the caller's or gone.
fn lease_clear(site: &Site, c: &Caller) -> bool {
    let Some(file) = present(site, "lease").filter(|f| !f.is_link()) else {
        return true;
    };
    readable(&file) && lease::load(site).is_none_or(|l| pid_clear(&l.pid, &l.start, &c.pid))
}

/// Whether the conversation record names no other live process.
fn session_clear(site: &Site, c: &Caller) -> bool {
    let Some(file) = present(site, "session") else {
        return true;
    };
    if file.is_link() || !readable(&file) {
        return false;
    }
    let start = session_line(site, 4).replace('\r', "");
    pid_clear(&session_pid(site), &start, &c.pid)
}

/// Whether the watchman pidfile names no other live process.
fn watchman_clear(site: &Site, c: &Caller) -> bool {
    let Some(file) = present(site, "watchman") else {
        return true;
    };
    if file.is_link() || !file.holds_file() || !readable(&file) {
        return false;
    }
    let Some([pid, start, _, _]) = control::pidfile(&file) else {
        return false;
    };
    pid_clear(&pid, start.trim_end_matches('\r'), &c.pid)
}

/// The pid the conversation record names, blanks removed.
pub(crate) fn session_pid(site: &Site) -> String {
    session_line(site, 3)
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect()
}

/// The caller's transcript, else the one the conversation record names.
fn caller_transcript(site: &Site, c: &Caller) -> String {
    if c.transcript.is_empty() {
        session_line(site, 2)
    } else {
        c.transcript.clone()
    }
}

/// `Ok` for [`Verdict::Owner`], the verdict itself otherwise.
fn owned(v: Verdict) -> Result<(), Verdict> {
    match v {
        Verdict::Owner => Ok(()),
        other => Err(other),
    }
}

/// The lease, rebuilt through recovery when it has become unreadable; the verdict that answers
/// the caller with `message` when it cannot be.
fn readable_lease(
    site: &Site,
    c: &Caller,
    mode: Mode,
    (message, session): (&str, &str),
) -> Result<lease::Lease, Verdict> {
    if lease::load(site).is_none() {
        owned(recover_or_refuse(site, c, mode, message, session))?;
        if lease::load(site).is_none() {
            return Err(refuse_or_pass(mode, message));
        }
    }
    Ok(lease::load(site).unwrap_or_default())
}

fn recover_or_refuse(site: &Site, c: &Caller, mode: Mode, message: &str, session: &str) -> Verdict {
    if lease_recover(site, c, session) {
        Verdict::Owner
    } else if mode == Mode::Hardhat {
        Verdict::Refuse(message.into())
    } else {
        Verdict::Pass
    }
}

fn refuse_or_pass(mode: Mode, message: &str) -> Verdict {
    if mode == Mode::Hardhat {
        Verdict::Refuse(message.into())
    } else {
        Verdict::Pass
    }
}

/// After the first claim, for a revival: check it still owns the shift and bind its conversation
/// and process to the record and the lease. `Ok` carries the conversation the record names now.
///
/// # Errors
/// The verdict to answer with when the revival no longer owns the shift.
pub fn rebind(site: &Site, c: &Caller, mode: Mode) -> Result<String, Verdict> {
    let mut record = session_line(site, 1);
    if !c.revival {
        return Ok(record);
    }
    if !nonce_matches(site, c) {
        return Err(refuse_or_pass(mode, "BLOCKED: this recovered worker no longer owns the shift. Reopen the recorded conversation instead of continuing an older process."));
    }
    if c.session.is_empty() {
        return Ok(record);
    }
    if lease::load(site).is_some_and(|l| l.session.is_empty())
        && lease::rebind_session(site, &c.claimant(&c.session)).is_err()
    {
        owned(recover_or_refuse(site, c, mode, "BLOCKED: the shift process lease could not bind the recovered conversation. Issue STOP from another session, then run Start again.", &c.session))?;
    }
    if (record != c.session || (!c.pid.is_empty() && session_pid(site) != c.pid))
        && session_replace(site, c, &c.session, &caller_transcript(site, c)).is_err()
    {
        owned(recover_or_refuse(site, c, mode, "BLOCKED: the recovered conversation could not update .shift-session. Issue STOP from another session, then run Start again.", &c.session))?;
    }
    if !c.pid.is_empty() {
        attach_revival(site, c, mode)?;
    }
    record.clone_from(&c.session);
    Ok(record)
}

/// The revival's process attached to the lease it was issued.
///
/// # Errors
/// The verdict to answer with when the lease cannot be read or refreshed.
fn attach_revival(site: &Site, c: &Caller, mode: Mode) -> Result<(), Verdict> {
    const UNREADABLE: &str = "BLOCKED: the recovered process lease became unreadable. Issue STOP from another session, then run Start again.";
    let current = readable_lease(site, c, mode, (UNREADABLE, &c.session))?;
    let generation: u64 = c.generation.parse().unwrap_or(0);
    if current.pid != c.pid
        && lease::attach_process(site, &c.host, &c.nonce, generation, &c.pid, &c.start).is_err()
    {
        return Err(refuse_or_pass(mode, "BLOCKED: the recovered process could not refresh its shift lease. Reopen the recorded conversation."));
    }
    Ok(())
}

/// Once the conversation is known: whether the caller owns the shift under the lease, creating,
/// adopting or taking back the lease where the evidence allows.
#[must_use]
pub fn authorize(site: &Site, c: &Caller, mode: Mode, record: Option<&str>) -> Verdict {
    let record = record.map_or_else(|| session_line(site, 1), str::to_owned);
    if !record.is_empty() && !c.revival && another_conversation(site, c, &record) {
        return Verdict::Pass;
    }
    if record.is_empty() {
        return Verdict::Owner;
    }
    let check_session = if c.session.is_empty() {
        record.clone()
    } else {
        c.session.clone()
    };
    if let Some(v) = ensure_lease(site, c, mode, &record) {
        return v;
    }
    let mut allowed = lease::allows(site, &c.claimant(&check_session));
    // A recovery attempt that died holds nothing: the conversation the record names takes the
    // lease back rather than waiting for a worker that will never report.
    if allowed == Allows::No
        && !c.session.is_empty()
        && c.session == record
        && c.nonce.is_empty()
        && lease::reclaim_recorded(site, &c.claimant(&record)).is_ok()
    {
        allowed = Allows::Yes;
    }
    match allowed {
        Allows::No => return not_allowed(site, c, mode),
        Allows::Missing => {
            let v = recover_or_refuse(site, c, mode, "BLOCKED: this shift continued in a recovered process. Reopen the recorded conversation before using tools here.", &record);
            if v != Verdict::Owner {
                return v;
            }
        }
        Allows::Yes => {}
    }
    refresh_session(site, c, mode, &record).unwrap_or(Verdict::Owner)
}

/// Whether the caller is a conversation other than the one recorded, the lease's or the host's
/// CLI worker.
fn another_conversation(site: &Site, c: &Caller, record: &str) -> bool {
    if c.session.is_empty() || c.session == record {
        return false;
    }
    let lease_scope = lease::load(site).map_or_default(|l| l.session);
    let worker = if hosts::field(&c.host, "CLI_WORKER").as_deref() == Some("1") {
        crate::host::host_adapter::cursor_worker_id(site)
    } else {
        String::new()
    };
    // The chat the shift left stays one of the shift's own while another session works it.
    let left = c.session == owners_chat(site) && handover::in_background(site).is_some();
    c.session != lease_scope && c.session != worker && !left
}

/// The answer to a caller the lease does not allow: the gate passes, the guard refuses and says
/// whether another process is recovering the shift.
fn not_allowed(site: &Site, c: &Caller, mode: Mode) -> Verdict {
    if mode == Mode::Gate {
        return Verdict::Pass;
    }
    let held_elsewhere = lease::load(site).is_some_and(|l| {
        !l.nonce.is_empty() && !l.pid.is_empty() && l.pid != c.pid && lease_pid_live(&l)
    });
    Verdict::Refuse(if held_elsewhere {
        "BLOCKED: this shift is being recovered in another process. Wait or issue STOP from a separate session; reopening the recorded conversation stays blocked while that worker holds the lease.".into()
    } else {
        "BLOCKED: this shift continued in a recovered process. Reopen the recorded conversation before using tools here.".into()
    })
}

/// Create the lease for the recorded conversation when there is none, or take over one another
/// host's hooks wrote for it. `Some` answers the caller when that fails.
fn ensure_lease(site: &Site, c: &Caller, mode: Mode, record: &str) -> Option<Verdict> {
    let lease_file = site.path("lease");
    if lease_file.as_ref().is_none_or(|f| !f.is_named()) {
        if lease::claim_initial(site, &c.claimant(record)).is_err() {
            return owned(recover_or_refuse(site, c, mode, "BLOCKED: the shift process lease could not be created. Issue STOP from another session, then run Start again.", record)).err();
        }
        return None;
    }
    let adopt = hosts::field(&c.host, "ADOPTS_LEASE_FROM").filter(|a| !a.is_empty())?;
    let l = lease::load(site)?;
    // Another host's hooks also ran in this conversation and leased under its own name while
    // the record names this host: reclaim so this host's guard owns it.
    if l.host != adopt || l.session != record || !l.nonce.is_empty() || !c.nonce.is_empty() {
        return None;
    }
    if lease::adopt(site, &c.claimant(record)).is_ok() {
        return None;
    }
    let title = hosts::field(&c.host, "TITLE").unwrap_or_default();
    let message = format!("BLOCKED: the shift process lease could not be reclaimed for {title}. Issue STOP from another session, then run Start again.");
    owned(recover_or_refuse(site, c, mode, &message, record)).err()
}

/// Point the conversation record at the process that now holds the lease, after an interactive
/// reclaim. `Some` answers the caller when that fails.
fn refresh_session(site: &Site, c: &Caller, mode: Mode, record: &str) -> Option<Verdict> {
    const UNREADABLE: &str = "BLOCKED: the shift process lease became unreadable. Issue STOP from another session, then run Start again.";
    if c.session.is_empty() || c.pid.is_empty() || !c.nonce.is_empty() {
        return None;
    }
    let held = match readable_lease(site, c, mode, (UNREADABLE, record)) {
        Ok(l) => l,
        Err(v) => return Some(v),
    };
    if held.pid != c.pid || session_pid(site) == c.pid {
        return None;
    }
    if session_replace(site, c, &c.session, &caller_transcript(site, c)).is_ok() {
        return None;
    }
    owned(recover_or_refuse(site, c, mode, "BLOCKED: the reclaimed interactive process could not refresh .shift-session. Issue STOP from another session, then run Start again.", record)).err()
}

/// The gate's protocol: rebind, then authorize, with no Start probe between them.
#[must_use]
pub fn ownership(site: &Site, c: &Caller, mode: Mode) -> Verdict {
    match rebind(site, c, mode) {
        Ok(record) => authorize(site, c, mode, Some(&record)),
        Err(v) => v,
    }
}

/// Whether the session record is a real file, not a planted link.
#[must_use]
pub fn session_present(site: &Site) -> bool {
    site.path("session").is_some_and(|p| is_plain_file(&p))
}

/// Point the conversation record at `session`, its process and host, after the coordinator moved
/// to another host.
///
/// # Errors
/// The record is not valid or could not be written.
pub fn session_replace_for(site: &Site, c: &Caller, session: &str) -> io::Result<()> {
    session_replace(site, c, session, "")
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_session_recorded_with_the_clock_of_whoever_asked_is_still_the_same_process() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let state = scratch.path().join(nightshift_domain::layout::STATE_FOLDER);
        fs::create_dir_all(state.join("shifts/night/runtime")).expect("the shift's folder");
        fs::write(state.join("state-version"), "5\n").expect("the layout");
        let site = Site::open(scratch.path(), Some("night".to_owned())).expect("the site opens");
        let pid = std::process::id().to_string();
        let asked = std::process::Command::new("ps")
            .args(["-o", "lstart=", "-p", &pid])
            .output()
            .expect("ps runs");
        let start = String::from_utf8_lossy(&asked.stdout).trim().to_owned();
        let record = site.path("session").expect("the layout keeps a session");
        fs::write(record, format!("sid-1\n\n{pid}\n{start}\n")).expect("the record");
        assert_eq!(host_process(&site, "claude", false), (pid, start));
    }
}
