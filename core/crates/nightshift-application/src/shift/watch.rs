//! The watchman's own records and checks, shared by every host: its pid file, which plugin copy
//! it should run from, the notice that a worker ran without hooks, and the proofs that a revival
//! moved the shift and that a clock-out ended it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::progress::Snapshot;

use crate::host::accounts;
use crate::host::host_adapter::{hooks_state_in, HooksState};
use crate::installed::installs;
use crate::installed::plugin;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::decisions;
use crate::shift::closing;
use crate::shift::fence::lease_pid_live;
use crate::shift::lease;
use crate::shift::progress;
use crate::shift::shift_log;
use crate::shift::shift_records::{record_reason, session_host, session_line};

/// What a parked notice says when a worker ran without the plugin's hooks.
pub const HOOKS_SILENT_MARK: &str = "ran without Nightshift hooks";
/// The words a notice about a core that could not be brought always carries.
const CORE_MARK: &str = "could not be installed, so the watchman tries again";
/// How long a worker may be active with no hook before the owner is told, in seconds.
const HOOKS_SILENT_AFTER: i64 = 600;

/// A folder's canonical path, or the path itself when it cannot be resolved.
fn canon_dir(p: &Path) -> PathBuf {
    crate::system::fs::resolved_or_same(p)
}

/// Claim the watchman's pid file for this process: its pid, start time, the program that runs
/// it, that copy's version, and the host whose sandbox it runs in. A live watchman already holding
/// it refuses the claim.
///
/// # Errors
/// Another watchman holds the file (its pid in the message), or the file could not be written.
pub fn claim(pidfile: &Path, program: &Path, root: &Path, host: &str) -> Result<(), String> {
    if pidfile.is_link() {
        fs::remove_file(pidfile).map_err(|e| e.to_string())?;
    } else if pidfile.holds_file() {
        if let Some(old) = crate::shift::watchman_start::holder(pidfile) {
            if old != crate::system::env::process_id().to_string() {
                return Err(format!("watchman: already watching (pid {old})"));
            }
        }
    }
    let me = crate::system::env::process_id().to_string();
    let start = crate::system::process::start_time(&me);
    let version = plugin::version(root, Some(host));
    let text = if start.is_empty() {
        format!("{me}\nscript:{}\nversion:{version}\n", program.display())
    } else {
        format!(
            "{me}\nstart:{start}\nscript:{}\nversion:{version}\n",
            program.display()
        )
    };
    let penned = crate::host::hosts::sandbox()
        .map_or_default(|sandbox| format!("{}{sandbox}\n", crate::shift::watchman_start::PENNED));
    fs::write(pidfile, text + &penned)
        .map_err(|e| format!("watchman: cannot write {}: {e}", pidfile.display()))
}

/// Whether this process still holds the pid file.
#[must_use]
pub fn holds(pidfile: &Path) -> bool {
    is_plain_file(pidfile)
        && fs::read_to_string(pidfile)
            .ok()
            .and_then(|t| t.lines().next().map(str::to_owned))
            == Some(crate::system::env::process_id().to_string())
}

/// The newest hook-copies row of `host`: the plugin copy that last answered its hooks, and that
/// copy's version.
fn hook_copy_newest(site: &Site, host: &str) -> Option<(PathBuf, String)> {
    let text = site
        .path("hook-copies")
        .filter(|f| is_plain_file(f))
        .and_then(|f| fs::read_to_string(f).ok())?;
    let mut best: Option<(i64, PathBuf, String)> = None;
    for line in text.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        if c.get(1) != Some(&host) {
            continue;
        }
        let at = c.first().and_then(|e| e.parse::<i64>().ok()).unwrap_or(0);
        if best.as_ref().is_none_or(|(b, _, _)| at >= *b) {
            best = Some((
                at,
                PathBuf::from(c.get(3).copied().unwrap_or("")),
                c.get(4).copied().unwrap_or("").to_owned(),
            ));
        }
    }
    best.filter(|(_, r, _)| !r.as_os_str().is_empty())
        .map(|(_, r, v)| (r, v))
}

/// What the watchman does about which plugin copy runs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// Its own copy is usable: carry on.
    Stay,
    /// Re-run from another copy's root, with the log line saying why.
    Reexec { root: PathBuf, message: String },
    /// No usable copy yet: check once more next wake.
    Pending {
        reason: &'static str,
        message: String,
    },
    /// Still no usable copy: stand down.
    StandDown {
        reason: &'static str,
        message: String,
    },
}

/// Which copy should run the watchman: the copy the hooks run from, then its own, then the one the
/// host records as installed.
#[must_use]
pub fn install_plan(site: &Site, host: &str, own_root: &Path) -> Install {
    let own = canon_dir(own_root);
    let own_version = plugin::version(&own, Some(host));
    let hooks = hook_copy_newest(site, host);
    if let Some((root, version)) = &hooks {
        if installs::usable(root, host) {
            let root = canon_dir(root);
            if root != own {
                return Install::Reexec {
                    message: format!("watchman: install {own_version} at {} is not the hooks' copy {version} at {}; re-running from the hooks' copy", own.display(), root.display()),
                    root,
                };
            }
        }
    }
    if installs::usable(&own, host) {
        return Install::Stay;
    }
    let account = accounts::of_shift(site, host);
    if let Some(reg) = installs::current_in(host, account.as_deref()).map(|r| canon_dir(&r)) {
        if reg != own && installs::usable(&reg, host) {
            return Install::Reexec {
                message: format!(
                    "watchman: install {own_version} at {} is gone; re-running {} at {}",
                    own.display(),
                    plugin::version(&reg, Some(host)),
                    reg.display()
                ),
                root: reg,
            };
        }
    }
    let (reason, message) = match &hooks {
        Some((root, _)) if !installs::usable(root, host) => (
            "hooks-unusable",
            format!(
                "watchman: the hooks' copy of the plugin at {} cannot be used",
                root.display()
            ),
        ),
        _ => (
            "no-install",
            "watchman: no current install of the plugin".to_owned(),
        ),
    };
    let previous = crate::shift::fence::reason_code(site);
    let detail = site
        .path("watch-reason")
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| t.lines().nth(1).map(str::to_owned))
        .unwrap_or_default();
    if previous == "install-pending" && detail == reason {
        Install::StandDown { reason, message }
    } else {
        Install::Pending { reason, message }
    }
}

/// Park a notice for the owner with its time.
pub fn park(site: &Site, message: &str) {
    let bullet = format!(
        "- [notice] {} — {message}",
        crate::system::clock::local_now(crate::system::clock::Precision::Second)
    );
    if let Err(e) = decisions::parking_add(site, &bullet) {
        eprintln!("nightshift: the notice was not parked: {e:?}");
    }
}

/// Park a notice stamped to the minute, the way the watchman's sign-in and coordinator notices
/// are stamped.
pub fn park_minute(site: &Site, message: &str) {
    let stamp = crate::system::clock::plain_minute();
    if let Err(e) = decisions::parking_add(site, &format!("- [notice] {stamp} — {message}")) {
        eprintln!("nightshift: the notice was not parked: {e:?}");
    }
}

/// Record a watchman reason, naming a failure on stderr.
pub fn note(site: &Site, code: &str, detail: &str) {
    if let Err(e) = record_reason(site, code, detail) {
        eprintln!("nightshift: the watchman reason {code} was not recorded: {e}");
    }
}

/// The epoch of the newest hook-copies row for `host`; 0 for none.
fn hook_last(site: &Site, host: &str) -> i64 {
    site.path("hook-copies")
        .filter(|f| is_plain_file(f))
        .and_then(|f| fs::read_to_string(f).ok())
        .map_or(0, |t| {
            t.lines()
                .filter_map(|l| {
                    let c: Vec<&str> = l.split('\t').collect();
                    (c.get(1) == Some(&host))
                        .then(|| c[0].parse::<i64>().ok())
                        .flatten()
                })
                .next_back()
                .unwrap_or(0)
        })
}

/// How long the transcript has kept growing, tracked across wakes.
#[derive(Debug, Default, Clone)]
pub struct Growth {
    path: String,
    bytes: Option<u64>,
    since: i64,
}

impl Growth {
    /// Observe the transcript's size now; the seconds it has grown since it began growing.
    fn observe(&mut self, path: &str, bytes: u64, now: i64) -> i64 {
        if path != self.path {
            path.clone_into(&mut self.path);
            self.bytes = None;
            self.since = 0;
        }
        let Some(last) = self.bytes else {
            self.bytes = Some(bytes);
            self.since = 0;
            return 0;
        };
        self.bytes = Some(bytes);
        if bytes <= last {
            self.since = 0;
            return 0;
        }
        if self.since > 0 && now >= self.since {
            return now - self.since;
        }
        self.since = now;
        0
    }
}

/// Tell the owner once when the worker has been active for ten minutes and no hook of `host` ran
/// for that stretch; clear the notice once a hook runs again.
pub fn hooks_observe(site: &Site, host: &str, transcript: &str, growth: &mut Growth) {
    let now = crate::system::clock::epoch_now();
    let length = (!transcript.is_empty())
        .then(|| fs::symlink_metadata(transcript).ok())
        .flatten()
        .filter(crate::system::fs::Metadata::is_file)
        .map(|m| m.len());
    let Some(bytes) = length else {
        *growth = Growth::default();
        hooks_notice(site, host, 0, 0, now);
        return;
    };
    let span = growth.observe(transcript, bytes, now);
    hooks_notice(site, host, growth.since, span, now);
}

fn hooks_notice(site: &Site, host: &str, since: i64, span: i64, now: i64) {
    let last = hook_last(site, host);
    if last >= now - HOOKS_SILENT_AFTER {
        clear(site, HOOKS_SILENT_MARK);
        return;
    }
    let silent =
        span >= HOOKS_SILENT_AFTER && (last < since - 60 || last < now - HOOKS_SILENT_AFTER);
    if !silent {
        return;
    }
    if stands(site, HOOKS_SILENT_MARK) {
        return;
    }
    let trust = hooks_trust(host);
    shift_log::note(site, &format!("watchman: the worker has been active for 10 minutes and no Nightshift hook ran — {trust}"));
    park(site, &format!("The worker {HOOKS_SILENT_MARK}, so the gate, the guards and live receipts were off for that stretch. {trust}"));
}

/// How a person has `host` run Nightshift's hooks.
fn hooks_trust(host: &str) -> String {
    crate::host::hosts::field(host, "HOOKS_TRUST")
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| {
            "Trust Nightshift hooks on this host and start the conversation again.".into()
        })
}

/// What the owner is told when `host` holds the hooks of its copy since an update, so a session
/// started now runs without them; `None` when it does not, or the notice stands already.
#[must_use]
pub fn hooks_held(site: &Site, host: &str) -> Option<String> {
    let account = accounts::of_shift(site, host);
    let root = installs::current_in(host, account.as_deref())?;
    if hooks_state_in(host, account.as_deref(), &root) != HooksState::Held
        || stands(site, HOOKS_SILENT_MARK)
    {
        return None;
    }
    Some(format!("The plugin changed since its hooks were last allowed, so a session started since then {HOOKS_SILENT_MARK}: the gate, the guards and live receipts are off in it. {}", hooks_trust(host)))
}

/// What the owner is told when the core of the copy at `root` could not be brought, for `why`;
/// `None` when that notice stands already.
#[must_use]
pub fn core_missing(site: &Site, root: &Path, why: &str) -> Option<String> {
    if stands(site, CORE_MARK) {
        return None;
    }
    Some(format!(
        "The plugin was updated to {} while the shift runs, and the core it needs {CORE_MARK} at every look. Why: {why}. To install it yourself: `{}`",
        plugin::version(root, None),
        crate::installed::core_release::install_command(root)
    ))
}

/// The core that was missing is there, so the notice about it says nothing any more.
pub fn core_there(site: &Site) {
    clear(site, CORE_MARK);
}

/// Whether the notice `text` with the words `mark` still says how things are: one is taken back by
/// the status it is given once they changed.
fn notice_stands(text: &str, mark: &str) -> bool {
    nightshift_domain::record::body(text).contains(mark)
        && matches!(
            nightshift_domain::record::get(text, "status").as_str(),
            "" | "open"
        )
}

/// Whether the owner has been told what the words `mark` say, and it is so since.
fn stands(site: &Site, mark: &str) -> bool {
    let Some(dir) = site.path("parked") else {
        // A layout with no decision files keeps the notice as a bullet of its parking lot.
        return site
            .path("parking-lot")
            .and_then(|lot| fs::read_to_string(lot).ok())
            .is_some_and(|t| {
                nightshift_domain::inbox::read(&t)
                    .open(crate::shift::shift_page::REVIEW_DISPOSITIONS)
                    .iter()
                    .any(|(_, first)| first.contains(mark))
            });
    };
    crate::record::named_files::files(&dir)
        .iter()
        .any(|f| fs::read_to_string(f).is_ok_and(|text| notice_stands(&text, mark)))
}

/// Mark the notice with the words `mark` ignored, now that it is no longer so.
fn clear(site: &Site, mark: &str) {
    let Some(dir) = site
        .path("parked")
        .filter(|d| d.holds_folder() && !d.is_link())
    else {
        return;
    };
    let Some(lock) = site.path("lock") else {
        return;
    };
    let Some(_held) = crate::system::lock::PidLock::acquire(&lock, 20) else {
        return;
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for f in entries.filter_map(Result::ok).map(|e| e.path()) {
        if f.extension().is_none_or(|e| e != "md") || !is_plain_file(&f) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&f) else {
            continue;
        };
        if !notice_stands(&text, mark) {
            continue;
        }
        if let Some(next) = nightshift_domain::record::set(&text, "status", "ignored") {
            if let Err(e) = crate::system::write::replace(&f, &next) {
                eprintln!("nightshift: {} was not updated: {e}", f.display());
            }
        }
    }
}

/// Whether a revival moved the shift since the look `before` it: it ended, nothing is left to do or
/// to write in it, an item was worked off, its own branch has a new commit, or the session is alive (a fresh pulse, or the lease's own
/// process) and its turn did not end at the usage limit. What its agents did meanwhile proves
/// nothing about the session.
#[must_use]
pub fn revival_proved(
    site: &Site,
    interval_min: u64,
    before: &Snapshot,
    limit_ended: bool,
) -> bool {
    if site.path("ended").is_some_and(|e| is_plain_file(&e)) {
        return true;
    }
    if closing::shift_done(site) || moved_itself(site, before) {
        return true;
    }
    if limit_ended {
        return false;
    }
    pulse_fresh(site, interval_min) || lease::load(site).is_some_and(|l| lease_pid_live(&l))
}

/// Whether the shift itself, not only its agents, moved since the look `before`.
#[must_use]
pub fn moved_itself(site: &Site, before: &Snapshot) -> bool {
    let shift = site.selected_shift().unwrap_or_default();
    progress::read(site).since(before).moved_by(&shift)
}

/// Whether the pulse was written within two wake intervals.
#[must_use]
pub fn pulse_fresh(site: &Site, interval_min: u64) -> bool {
    let window = i64::try_from(interval_min.saturating_mul(120)).unwrap_or(i64::MAX);
    crate::shift::shift_records::pulse_epoch(site)
        .is_some_and(|e| crate::system::clock::seconds_since(e) < window)
}

/// Whether the pulse is stale: older than two wake intervals, or never written that long after
/// the shift was armed (or after `clock` when the armed marker cannot tell).
#[must_use]
pub fn pulse_stale(site: &Site, interval_min: u64, clock: Option<i64>) -> bool {
    let window = i64::try_from(interval_min.saturating_mul(120)).unwrap_or(i64::MAX);
    if let Some(e) = crate::shift::shift_records::pulse_epoch(site) {
        return crate::system::clock::seconds_since(e) >= window;
    }
    let armed = site
        .path("armed")
        .filter(|a| is_plain_file(a))
        .and_then(fs::written_at);
    armed
        .or(clock)
        .map_or(0, crate::system::clock::seconds_since)
        >= window
}

/// The conversation the record names, and the host that owns the shift.
#[must_use]
pub fn recorded(site: &Site) -> (String, String) {
    (session_line(site, 1), session_host(site))
}
