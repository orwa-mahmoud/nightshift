//! Moving the shift's coordinator along `workers.coordinator.fallback` when its host is held by a
//! usage limit: hold while the reset falls inside the owner's wait, move once it does not (or once
//! no reset is reported and the wait has passed, or the host refused revival twice).

use std::fs;
use std::path::Path;

use crate::shift_records::session_host;
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{hosts, limits, shift_end::rule, shift_log, watch};

/// Minutes the coordinator waits on a limit before moving, when nothing sets it.
const WAIT_DEFAULT: i64 = 20;
/// Hours a limit's reset may be away before revival is held for the owner, when nothing sets it.
const MAX_WAIT_HOURS_DEFAULT: i64 = 5;

/// One fallback destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dest {
    pub host: String,
    pub model: String,
    pub effort: String,
}

/// What the watchman does about the coordinator this wake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Stay,
    /// Stand by with this log line.
    Hold(String),
    /// Move to `dest`, `why` one of `later`, `unreported`, `refused`, with the reset when known.
    Switch {
        dest: Dest,
        why: &'static str,
        reset: Option<i64>,
    },
}

fn rules(site: &Site) -> Option<crate::rules_loader::Rules> {
    site.path("rules").filter(|r| r.is_file())?;
    crate::rules_loader::load(
        site,
        crate::rules_loader::Strictness::Lenient,
        &crate::decisions::ParkNotice,
    )
    .ok()
}

fn fallback(site: &Site) -> Vec<Dest> {
    let Some(raw) = rules(site).and_then(|r| r.get_in("workers", "coordinator.fallback")) else {
        return Vec::new();
    };
    let Ok(serde_json::Value::Array(rows)) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let text = |v: &serde_json::Value, k: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    rows.iter()
        .map(|r| Dest {
            host: text(r, "host"),
            model: text(r, "model"),
            effort: text(r, "effort"),
        })
        .filter(|d| !d.host.is_empty() && hosts::known(&d.host))
        .collect()
}

/// The next destination after the host that owns the shift: the first one when that host is not
/// on the list, none after the last.
#[must_use]
pub fn next(site: &Site) -> Option<Dest> {
    let list = fallback(site);
    let current = session_host(site);
    match list.iter().position(|d| d.host == current) {
        None => list.first().cloned(),
        Some(i) => list.get(i + 1).cloned(),
    }
}

/// Minutes the coordinator waits on a limit before moving.
#[must_use]
pub fn wait_minutes(site: &Site) -> i64 {
    rules(site)
        .and_then(|r| r.get_in("workers", "coordinator.waitMinutes"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(WAIT_DEFAULT)
}

/// Hours a reset may be away before revival is held for the owner; 0 turns the hold off.
#[must_use]
pub fn max_wait_hours(site: &Site) -> i64 {
    rule(
        site,
        "watchLimitMaxWaitHours",
        "NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS",
    )
    .parse()
    .unwrap_or(MAX_WAIT_HOURS_DEFAULT)
}

/// Whether a limit's reset is further away than the owner waits.
#[must_use]
pub fn reset_too_far(site: &Site, reset: i64) -> bool {
    let hours = max_wait_hours(site);
    reset > 0 && hours > 0 && reset - crate::clock::epoch_now() > hours * 3600
}

#[derive(Default)]
struct Stall {
    unreported: i64,
    refused: i64,
}

fn stall_read(site: &Site) -> Stall {
    let mut s = Stall::default();
    let Some(text) = site
        .path("coordinator-stall")
        .filter(|f| is_plain_file(f))
        .and_then(|f| fs::read_to_string(f).ok())
    else {
        return s;
    };
    for line in text.lines().map(|l| l.trim_end_matches('\r')) {
        if let Some(v) = line
            .strip_prefix("unreported=")
            .and_then(|v| v.parse().ok())
        {
            s.unreported = v;
        } else if let Some(v) = line.strip_prefix("refused=").and_then(|v| v.parse().ok()) {
            s.refused = v;
        }
    }
    s
}

fn stall_write(site: &Site, s: &Stall) {
    let Some(file) = site.path("coordinator-stall") else {
        return;
    };
    if let Some(dir) = file.parent() {
        if let Err(e) = fs::create_dir_all(dir) {
            eprintln!("nightshift: {} was not created: {e}", dir.display());
            return;
        }
    }
    if let Err(e) = crate::write::replace(
        &file,
        &format!("unreported={}\nrefused={}\n", s.unreported, s.refused),
    ) {
        eprintln!("nightshift: {} was not written: {e}", file.display());
    }
}

/// Forget the coordinator's stall: the session answered.
pub fn clear(site: &Site) {
    if let Some(file) = site.path("coordinator-stall").filter(|f| f.exists()) {
        if let Err(e) = fs::remove_file(&file) {
            eprintln!("nightshift: {} was not removed: {e}", file.display());
        }
    }
}

/// The latest reset a record names: `resetsAt`/`resets_at` seconds, else a Codex-style "try
/// again at" line read against when the record last changed.
fn reported_reset(record: &Path) -> i64 {
    let Some(text) = limits::tail(record, 1_048_576) else {
        return 0;
    };
    let re =
        regex::Regex::new(r#""resets_?[aA]t"[[:space:]]*:[[:space:]]*([0-9]+)"#).expect("compiles");
    let best = re
        .captures_iter(&text)
        .filter_map(|c| {
            let n = &c[1];
            let n = if n.len() > 11 { &n[..n.len() - 3] } else { n };
            n.parse::<i64>().ok()
        })
        .max()
        .unwrap_or(0);
    if best > 0 {
        return best;
    }
    let Some(line) = text
        .lines()
        .rfind(|l| l.to_lowercase().contains("try again at"))
    else {
        return 0;
    };
    let failed = fs::metadata(record)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0);
    limits::codex_message_reset(line, failed).unwrap_or(0)
}

/// When the limit on `host` resets, from its record; 0 when unknown.
#[must_use]
pub fn limit_reset(host: &str, record: &Path) -> i64 {
    match host {
        "codex" => limits::codex_limit_reset(record),
        "claude" => limits::claude_limit_reset(record),
        "cursor" | "antigravity" => reported_reset(record),
        _ => 0,
    }
}

/// What to do about the coordinator for this wake's verdict.
#[must_use]
pub fn decide(site: &Site, verdict: &str, record: &Path) -> Decision {
    let host = session_host(site);
    let adapter = crate::host_adapter::for_host(&host);
    match verdict {
        "auto-continue" | "usage-limit" | "limited" | "idle" => {}
        "wait" | "wedge" => {
            let ended = adapter.is_some_and(|a| a.limit_turn_ended(record, false));
            if !ended && limit_reset(&host, record) == 0 {
                return Decision::Stay;
            }
        }
        _ => return Decision::Stay,
    }
    let Some(dest) = next(site) else {
        return Decision::Stay;
    };
    let reset = limit_reset(&host, record);
    let now = crate::clock::epoch_now();
    let wait = wait_minutes(site);
    let mut stall = stall_read(site);
    if reset > now {
        stall.unreported = 0;
        stall_write(site, &stall);
        if reset - now <= wait * 60 {
            return match verdict {
                "wait" | "auto-continue" | "usage-limit" => Decision::Stay,
                _ => Decision::Hold(format!(
                    "a usage limit on {host} resets inside the {wait} minute wait — standing by"
                )),
            };
        }
        return Decision::Switch {
            dest,
            why: "later",
            reset: Some(reset),
        };
    }
    if reset > 0 {
        stall.unreported = 0;
        stall_write(site, &stall);
        return Decision::Stay;
    }
    if stall.unreported == 0 {
        stall.unreported = now;
        stall_write(site, &stall);
    }
    if now >= stall.unreported + wait * 60 {
        return Decision::Switch {
            dest,
            why: "unreported",
            reset: None,
        };
    }
    Decision::Hold(format!(
        "no reset reported for {host} — waiting {wait} minutes before moving the coordinator"
    ))
}

/// Count a refused revival; after the second, move the coordinator.
#[must_use]
pub fn refuse(site: &Site, record: &Path) -> Option<Decision> {
    let dest = next(site)?;
    let mut stall = stall_read(site);
    stall.refused += 1;
    stall_write(site, &stall);
    if stall.refused < 2 {
        return None;
    }
    let reset = limit_reset(&session_host(site), record);
    Some(Decision::Switch {
        dest,
        why: "refused",
        reset: (reset != 0).then_some(reset),
    })
}

/// The destination as the shift log names it.
#[must_use]
pub fn dest_words(d: &Dest) -> String {
    match (d.model.is_empty(), d.effort.is_empty()) {
        (false, false) => format!("{} ({}, {})", d.host, d.model, d.effort),
        (false, true) => format!("{} ({})", d.host, d.model),
        (true, false) => format!("{} ({})", d.host, d.effort),
        (true, true) => d.host.clone(),
    }
}

/// Why the coordinator moved, in the owner's words.
#[must_use]
pub fn because(why: &str, wait: i64) -> String {
    match why {
        "later" => format!("the reset is later than the {wait} minute wait"),
        "unreported" => {
            format!("no reset in the record and the limit had not cleared after {wait} minutes")
        }
        "refused" => "the host refused the revival twice".into(),
        other => other.to_owned(),
    }
}

/// Record a move that started: the log line, the owner's notice, and the stall forgotten.
pub fn announce(site: &Site, left: &str, d: &Dest, why: &str, reset: Option<i64>) {
    let message = format!(
        "moved the coordinator from {left} to {} — {} — reset {}",
        dest_words(d),
        because(why, wait_minutes(site)),
        reset.map_or_else(|| "none".to_owned(), |r| r.to_string())
    );
    if let Err(e) = shift_log::append(site, &format!("watchman: {message}")) {
        eprintln!("nightshift: the shift log was not written: {e}");
    }
    watch::park_minute(site, &message);
    clear(site);
}
