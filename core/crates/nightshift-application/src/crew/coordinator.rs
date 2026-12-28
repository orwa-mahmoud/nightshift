//! Moving the shift's coordinator along `agents.coordinator.fallback` when its host is held by a
//! usage limit: hold while the reset falls inside the owner's wait, move once it does not (or once
//! no reset is reported and the wait has passed, or the host kept refusing revival). It also
//! moves when the host reports an error that trying again cannot fix, or when its launches keep
//! failing at once. A network error never moves it: another host or model cannot clear a lost
//! connection. The entry in use is remembered by its place in the list, so two entries on
//! one host are two destinations, and a destination that kept failing is left alone for a while.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;

use nightshift_domain::rules::AGENTS_BLOCK;

use crate::host::hosts;
use crate::host::limits;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::rules_loader;
use crate::shift::shift_end::rule;
use crate::shift::shift_log;
use crate::shift::shift_records::session_host;
use crate::shift::watch;

/// Minutes the coordinator waits on a limit before moving, when nothing sets it.
pub(crate) const WAIT_DEFAULT: i64 = 20;
/// Hours a limit's reset may be away before revival is held for the owner, when nothing sets it.
pub(crate) const MAX_WAIT_HOURS_DEFAULT: i64 = 5;

/// One fallback destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dest {
    pub host: String,
    /// The provider connection on that host; empty is the host's default one.
    pub connection: String,
    pub model: String,
    pub effort: String,
    /// Its place in the fallback list, counted from zero.
    pub entry: usize,
}

/// What the watchman does about the coordinator this wake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Stay,
    /// Stand by with this log line.
    Hold(String),
    /// Move to `dest`, `why` one of `later`, `unreported`, `refused`, `terminal`, `sterile`,
    /// with the reset when known.
    Switch {
        dest: Dest,
        why: &'static str,
        reset: Option<i64>,
    },
}

fn fallback(site: &Site) -> Vec<Dest> {
    let Some(raw) =
        rules_loader::in_force(site).and_then(|r| r.get_in(AGENTS_BLOCK, "coordinator.fallback"))
    else {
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
        .enumerate()
        .map(|(entry, r)| Dest {
            host: text(r, "host"),
            connection: text(r, "connection"),
            model: text(r, "model"),
            effort: text(r, "effort"),
            entry,
        })
        .filter(|d| !d.host.is_empty() && hosts::known(&d.host))
        .collect()
}

/// What the coordinator runs on, remembered across restarts of the watchman: the fallback entry
/// in use, and the destinations left alone until a time because they kept failing.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Seat {
    /// The place in the fallback list of the entry in use; `None` while the owner's own
    /// selection runs.
    entry: Option<usize>,
    /// A destination's key and the second it may be tried again.
    cooled: Vec<(String, i64)>,
}

/// The seat's record sits beside the stall's, which is forgotten whenever the session answers.
fn seat_file(site: &Site) -> Option<std::path::PathBuf> {
    site.path("coordinator-stall")
        .map(|stall| stall.with_file_name(".coordinator-seat"))
}

fn seat_read(site: &Site) -> Seat {
    let mut seat = Seat::default();
    let Some(text) = seat_file(site)
        .filter(|f| is_plain_file(f))
        .and_then(|f| fs::read_to_string(f).ok())
    else {
        return seat;
    };
    for line in text.lines().map(|l| l.trim_end_matches('\r')) {
        if let Some(v) = line.strip_prefix("entry=").and_then(|v| v.parse().ok()) {
            seat.entry = Some(v);
        } else if let Some((key, until)) = line
            .strip_prefix("cooled=")
            .and_then(|rest| rest.rsplit_once('\t'))
        {
            if let Ok(until) = until.parse() {
                seat.cooled.push((key.to_owned(), until));
            }
        }
    }
    seat
}

fn seat_write(site: &Site, seat: &Seat) {
    let Some(file) = seat_file(site) else {
        return;
    };
    let mut lines: Vec<String> = seat.entry.iter().map(|e| format!("entry={e}")).collect();
    lines.extend(
        seat.cooled
            .iter()
            .map(|(key, until)| format!("cooled={key}\t{until}")),
    );
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    let written = file
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| crate::system::write::replace(&file, &text));
    if let Err(e) = written {
        eprintln!("nightshift: {} was not written: {e}", file.display());
    }
}

/// The name a destination is cooled under: its place in the list, or the owner's own selection.
fn seat_key(entry: Option<usize>, host: &str) -> String {
    entry.map_or_else(|| format!("owner:{host}"), |e| format!("entry:{e}"))
}

/// The entry in use by the shift that `host` works now. One that another host took up since, as an
/// owner does who starts it again in a conversation of their own, is on their selection.
fn in_use(list: &[Dest], seat: &Seat, host: &str) -> Option<usize> {
    seat.entry
        .filter(|entry| list.iter().any(|d| d.entry == *entry && d.host == host))
}

/// The next destination after the entry in use: the first while the owner's own selection runs,
/// none after the last. An entry that only repeats the owner's host, naming no connection and no
/// model, is the selection itself and is passed over; one left alone after failing is passed
/// over until its time comes.
#[must_use]
pub fn next(site: &Site) -> Option<Dest> {
    let list = fallback(site);
    let seat = seat_read(site);
    let now = crate::system::clock::epoch_now();
    let current = session_host(site);
    let cooled = |d: &Dest| {
        seat.cooled
            .iter()
            .any(|(key, until)| *key == seat_key(Some(d.entry), &d.host) && *until > now)
    };
    let on = in_use(&list, &seat, &current);
    let from = on.map_or(0, |e| e + 1);
    list.into_iter()
        .filter(|d| d.entry >= from)
        .filter(|d| {
            on.is_some() || d.host != current || !d.connection.is_empty() || !d.model.is_empty()
        })
        .find(|d| !cooled(d))
}

/// The entry the coordinator runs on, for a report; `None` while the owner's selection runs.
#[must_use]
pub fn entry_in_use(site: &Site) -> Option<usize> {
    in_use(&fallback(site), &seat_read(site), &session_host(site))
}

/// The destinations left alone for now, with the second each may be tried again.
#[must_use]
pub fn cooled(site: &Site) -> Vec<(String, i64)> {
    let now = crate::system::clock::epoch_now();
    seat_read(site)
        .cooled
        .into_iter()
        .filter(|(_, until)| *until > now)
        .collect()
}

/// A whole number from the `workers` rules; `default` when none is set.
fn workers_number(site: &Site, key: &str, default: i64) -> i64 {
    rules_loader::in_force(site)
        .and_then(|r| r.get_in(AGENTS_BLOCK, key))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// How many tries in a row may fail before the coordinator moves; 1 moves on the first, 0 turns
/// moving for failed tries off.
#[must_use]
pub fn fallback_after(site: &Site) -> i64 {
    workers_number(
        site,
        "fallbackAfter",
        nightshift_domain::launch::DEFAULT_FALLBACK_AFTER,
    )
}

/// Minutes a destination that kept failing is left alone.
#[must_use]
pub fn cooldown_minutes(site: &Site) -> i64 {
    workers_number(
        site,
        "cooldownMinutes",
        nightshift_domain::launch::DEFAULT_COOLDOWN_MINUTES,
    )
}

/// What a host's CLI reported about its last launch, read from the end of what it printed past the
/// first `from` bytes of `output`, which holds the launches before it too. The host's descriptor says where each figure is and which words mean an error that will not clear.
#[must_use]
pub fn launch_report(host: &str, output: &Path, from: u64) -> nightshift_domain::launch::Report {
    use nightshift_domain::launch::Report;
    let Some(text) = limits::tail_of_lines_from(output, from, 262_144) else {
        return Report::default();
    };
    let field = |name: &str| hosts::field(host, name).unwrap_or_default();
    let words = crate::crew::worker::own_words(&text);
    // Only English letters change, so a place in one is the same place in the other.
    let lower = words.to_ascii_lowercase();
    let terminal = field("TERMINAL_ERRORS")
        .split('|')
        .map(str::trim)
        .filter(|phrase| !phrase.is_empty())
        .find_map(|phrase| {
            let found = lower.rfind(&phrase.to_ascii_lowercase())?;
            // The line the host said it on, as the owner will read it.
            let start = words[..found].rfind('\n').map_or(0, |n| n + 1);
            let end = words[found..].find('\n').map_or(words.len(), |n| found + n);
            Some(
                words[start..end]
                    .trim()
                    .chars()
                    .take(200)
                    .collect::<String>(),
            )
        });
    let result = text
        .lines()
        .rev()
        .filter(|l| l.trim_start().starts_with('{'))
        .find_map(|l| serde_json::from_str::<serde_json::Value>(l).ok());
    let number = |paths: &str| -> Option<f64> {
        let doc = result.as_ref()?;
        let found: Vec<f64> = paths
            .split_whitespace()
            .filter_map(|path| crate::host::hook_io::field(doc, path).parse::<f64>().ok())
            .collect();
        // Every part named must be there: a missing part is unknown, not nothing.
        (!found.is_empty() && found.len() == paths.split_whitespace().count())
            .then(|| found.iter().sum())
    };
    let error = result.as_ref().and_then(|doc| {
        let path = field("RESULT_ERROR");
        (!path.is_empty()).then(|| {
            doc.pointer(&path.replace('.', "/"))
                .and_then(serde_json::Value::as_bool)
        })?
    });
    // A count the CLI gives as a number with nothing after the point.
    let whole = |v: f64| format!("{v:.0}").parse::<u64>().ok();
    Report {
        error,
        turns: number(&field("RESULT_TURNS")).and_then(whole),
        tokens: number(&field("RESULT_TOKENS")).and_then(whole),
        seconds: number(&field("RESULT_MS")).map(|ms| ms / 1000.0),
        terminal,
    }
}

/// Whether this launch failed because the network could not be used: what it said last decides, so
/// a warning before another error does not.
fn launch_lost_network(output: &Path, from: u64) -> bool {
    use nightshift_domain::outage;
    let said = crate::crew::agents::last_words_from(output, from);
    outage::cause(said.lines().next_back().unwrap_or_default()) == outage::NETWORK
}

/// Take one failed launch of the coordinator into account, whose words begin `from` bytes into
/// `output`. A terminal error moves it at once,
/// and launches that fail at once move it after the owner's count; anything else forgets the
/// count. A network error moves nothing and leaves the count as it was: a lost connection
/// between two other failures says nothing about them. With the count set to zero nothing here
/// moves anything. The destination it leaves is left alone for the cooldown.
#[must_use]
pub fn launch_failed(site: &Site, output: &Path, from: u64) -> Option<Decision> {
    use nightshift_domain::launch::{classify, Failure};
    let after = fallback_after(site);
    if after <= 0 {
        return None;
    }
    if launch_lost_network(output, from) {
        return None;
    }
    let host = session_host(site);
    let mut stall = stall_read(site);
    let why = match classify(&launch_report(&host, output, from)) {
        Failure::Terminal(_) => "terminal",
        Failure::Sterile => {
            stall.sterile += 1;
            stall_write(site, &stall);
            if stall.sterile < after {
                return None;
            }
            "sterile"
        }
        Failure::None => {
            if stall.sterile != 0 {
                stall.sterile = 0;
                stall_write(site, &stall);
            }
            return None;
        }
    };
    // Only a destination the owner configured is ever moved to; with none, the selection stays.
    let dest = next(site)?;
    let mut seat = seat_read(site);
    let until = crate::system::clock::epoch_now() + cooldown_minutes(site) * 60;
    let left = seat_key(in_use(&fallback(site), &seat, &host), &host);
    seat.cooled.retain(|(key, _)| *key != left);
    seat.cooled.push((left, until));
    seat_write(site, &seat);
    Some(Decision::Switch {
        dest,
        why,
        reset: Some(until),
    })
}

/// Minutes the coordinator waits on a limit before moving.
#[must_use]
pub fn wait_minutes(site: &Site) -> i64 {
    rules_loader::in_force(site)
        .and_then(|r| r.get_in(AGENTS_BLOCK, "coordinator.waitMinutes"))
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
    reset > 0 && hours > 0 && reset - crate::system::clock::epoch_now() > hours * 3600
}

#[derive(Default)]
struct Stall {
    unreported: i64,
    refused: i64,
    /// Launches in a row that failed at once.
    sterile: i64,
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
        } else if let Some(v) = line.strip_prefix("sterile=").and_then(|v| v.parse().ok()) {
            s.sterile = v;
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
    if let Err(e) = crate::system::write::replace(
        &file,
        &format!(
            "unreported={}\nrefused={}\nsterile={}\n",
            s.unreported, s.refused, s.sterile
        ),
    ) {
        eprintln!("nightshift: {} was not written: {e}", file.display());
    }
}

/// Forget the coordinator's stall: the session answered.
pub fn clear(site: &Site) {
    if let Some(file) = site.path("coordinator-stall").filter(|f| f.is_there()) {
        if let Err(e) = fs::remove_file(&file) {
            eprintln!("nightshift: {} was not removed: {e}", file.display());
        }
    }
}

/// The latest reset a record names: `resetsAt`/`resets_at` seconds, else a Codex-style "try
/// again at" line read against when the record last changed.
pub(crate) fn reported_reset(record: &Path) -> i64 {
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
    let failed = fs::written_at(record).unwrap_or(0);
    limits::codex_message_reset(line, failed).unwrap_or(0)
}

/// When the limit on `host` resets, from its record; 0 when unknown.
#[must_use]
pub fn limit_reset(host: &str, record: &Path) -> i64 {
    crate::host::hosts::adapter(host).map_or(0, |adapter| adapter.limit_reset(record))
}

/// What to do about the coordinator for this wake's verdict.
#[must_use]
pub fn decide(site: &Site, verdict: &str, record: &Path) -> Decision {
    let host = session_host(site);
    let adapter = crate::host::host_adapter::for_host(&host);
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
    let now = crate::system::clock::epoch_now();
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

/// Count a refused revival; after the owner's count, move the coordinator. With the count set to
/// zero nothing here moves anything. A revival that failed on
/// the network is not counted: another host cannot clear a lost connection, and the count of
/// other refusals stays as it was.
#[must_use]
pub fn refuse(site: &Site, record: &Path, output: &Path, from: u64) -> Option<Decision> {
    let after = fallback_after(site);
    if after <= 0 || launch_lost_network(output, from) {
        return None;
    }
    let dest = next(site)?;
    let mut stall = stall_read(site);
    stall.refused += 1;
    stall_write(site, &stall);
    if stall.refused < after {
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
    // Each part is named only where the entry sets it; one left out is the host's own default.
    let parts: Vec<String> = [
        (!d.connection.is_empty()).then(|| format!("connection {}", d.connection)),
        (!d.model.is_empty()).then(|| d.model.clone()),
        (!d.effort.is_empty()).then(|| d.effort.clone()),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        d.host.clone()
    } else {
        format!("{} ({})", d.host, parts.join(", "))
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
        "refused" => "the host kept refusing the revival".into(),
        "terminal" => "the host reported an error that trying again cannot fix".into(),
        "sterile" => "its launches kept failing at once, having done nothing".into(),
        other => other.to_owned(),
    }
}

/// Record a move that started: the log line, the owner's notice, and the stall forgotten.
pub fn announce(site: &Site, left: &str, d: &Dest, why: &str, reset: Option<i64>) {
    let when = reset.map_or_else(|| "none".to_owned(), |r| r.to_string());
    let message = if matches!(why, "terminal" | "sterile") {
        // What `reset` holds for a failed launch is when the destination left may be tried again.
        format!(
            "moved the coordinator from {left} to {} — {} — {left} is left alone for {} minutes, until {when}",
            dest_words(d),
            because(why, wait_minutes(site)),
            cooldown_minutes(site)
        )
    } else {
        format!(
            "moved the coordinator from {left} to {} — {} — reset {when}",
            dest_words(d),
            because(why, wait_minutes(site)),
        )
    };
    // The entry in use is remembered by its place, so the next move starts after it.
    let mut seat = seat_read(site);
    seat.entry = Some(d.entry);
    seat_write(site, &seat);
    if let Err(e) = shift_log::append(site, &format!("watchman: {message}")) {
        eprintln!("nightshift: the shift log was not written: {e}");
    }
    watch::park_minute(site, &message);
    clear(site);
}

#[cfg(test)]
mod tests {
    use super::launch_report;

    #[test]
    fn a_lost_sign_in_is_told_whole_after_letters_that_grow_when_lowered() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let output = scratch.path().join("output");
        std::fs::write(&output, "İİİİ\nNot logged in\n").expect("written");
        let report = launch_report("codex", &output, 0);
        assert_eq!(report.terminal.as_deref(), Some("Not logged in"));
    }
}
