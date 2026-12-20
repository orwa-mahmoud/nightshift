//! A shift's deadline: the two places it is kept, its file and the shift policy's
//! `deadlineEpoch`, and the change that moves both later as one.
//!
//! An extension is decided when its record is written. From then on every reader takes the new
//! deadline, whichever of the two places already holds it, so a stop between the writes neither
//! ends the shift at the old time nor loses the extension; the next writer finishes it. A
//! difference the record does not explain is left as it is, and the earlier value holds.

use std::fs;
use std::io;
use std::path::PathBuf;

use nightshift_domain::policy::ShiftPolicy;
use serde_json::{json, Map, Value};

use crate::clock::{self, Precision};
use crate::lock::PidLock;
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{shift_log, write};

/// How often the site lock is tried, a fifth of a second apart.
const LOCK_TRIES: u32 = 50;
const SECONDS_PER_HOUR: i64 = 3_600;
const NO_DEADLINE: &str =
    "this shift has no deadline: it ends when its last item is done, so there is nothing to extend";

/// How much later the owner asked the deadline to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Whole hours on top of the current deadline.
    Hours(i64),
    /// A moment, as a UNIX epoch.
    Until(i64),
}

impl Ask {
    /// The words the record keeps it by, so the same command finishes what it began.
    fn key(&self) -> String {
        match self {
            Self::Hours(n) => format!("hours {n}"),
            Self::Until(at) => format!("until {at}"),
        }
    }
}

/// A decided extension that is not yet in both places.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Change {
    file: Option<i64>,
    policy: Option<i64>,
    to: i64,
    ask: String,
    /// The line the shift log gets once both places hold the new deadline.
    line: String,
}

impl Change {
    fn to_json(&self) -> Value {
        json!({ "file": self.file, "policy": self.policy, "to": self.to, "ask": self.ask, "line": self.line })
    }

    /// The extension as one this call finishes.
    fn finished(&self) -> Extended {
        let from = self.file.into_iter().chain(self.policy).min();
        Extended {
            from: from.unwrap_or(self.to),
            to: self.to,
            finished: true,
        }
    }

    fn from_json(v: &Value) -> Option<Self> {
        let moment = |key: &str| v.get(key).and_then(Value::as_i64);
        let text = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            file: moment("file"),
            policy: moment("policy"),
            to: moment("to")?,
            ask: text("ask")?,
            line: text("line")?,
        })
    }
}

/// The deadline file as an epoch: whole seconds, or a local time the clock reads; `None` when
/// none is set or it cannot be read.
fn written_in_file(site: &Site) -> Option<i64> {
    let text: String = site
        .path("deadline")
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())?
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if text.is_empty() {
        None
    } else if text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        clock::parse_local(&text)
    }
}

/// The deadline the shift policy records, when the policy is valid.
fn written_in_policy(site: &Site) -> Option<i64> {
    let text = fs::read_to_string(site.path("shift-policy")?).ok();
    ShiftPolicy::read(text.as_deref()).deadline_epoch()
}

fn record(site: &Site) -> Option<PathBuf> {
    site.path("deadline-change")
}

/// The decided extension, while each place holds either its old value or the new one.
fn pending(site: &Site) -> Option<Change> {
    let at = record(site).filter(|p| is_plain_file(p))?;
    let change = serde_json::from_str(&fs::read_to_string(at).ok()?)
        .ok()
        .and_then(|v: Value| Change::from_json(&v))?;
    let explains = |now: Option<i64>, was: Option<i64>| now == was || now == Some(change.to);
    (explains(written_in_file(site), change.file)
        && explains(written_in_policy(site), change.policy))
    .then_some(change)
}

/// The deadline on file, as an epoch; the new one once an extension is decided.
#[must_use]
pub fn in_file(site: &Site) -> Option<i64> {
    pending(site).map_or_else(|| written_in_file(site), |c| Some(c.to))
}

/// The deadline in the shift policy, as an epoch; the new one once an extension is decided.
#[must_use]
pub fn in_policy(site: &Site) -> Option<i64> {
    pending(site).map_or_else(|| written_in_policy(site), |c| Some(c.to))
}

/// The deadline in force: the earlier of the two places when both name one.
#[must_use]
pub fn in_force(site: &Site) -> Option<i64> {
    match (in_file(site), in_policy(site)) {
        (Some(f), Some(p)) => Some(f.min(p)),
        (f, p) => f.or(p),
    }
}

/// Takes a deadline that has passed out of the policy of a shift that goes on, so it does not end
/// again at its first stop. The shift goes on without one.
///
/// # Errors
/// The policy could not be read or written.
pub fn lift_passed(site: &Site) -> Result<(), String> {
    let Some(file) = site.path("shift-policy").filter(|p| is_plain_file(p)) else {
        return Ok(());
    };
    if written_in_policy(site).is_none_or(|at| at > clock::epoch_now()) {
        return Ok(());
    }
    set_in_policy(&file, Value::Null)
}

/// Gives a shift that starts the moment `to` to end at, in both places, whatever each held.
///
/// # Errors
/// One of the two places, or the shift log, could not be written.
pub fn give(site: &Site, to: i64) -> Result<(), String> {
    let change = Change {
        file: written_in_file(site),
        policy: written_in_policy(site),
        to,
        ask: Ask::Until(to).key(),
        line: format!("the shift ends at {}, as its Start was told", spoken(to)),
    };
    finish(site, &change)
}

/// Puts `deadline` in the policy at `file`, everything else of it as it was.
fn set_in_policy(file: &std::path::Path, deadline: Value) -> Result<(), String> {
    let unread = |e: String| format!("the shift policy {} cannot be read: {e}", file.display());
    let text = fs::read_to_string(file).map_err(|e| unread(e.to_string()))?;
    let mut doc: Map<String, Value> =
        serde_json::from_str(&text).map_err(|e| unread(e.to_string()))?;
    doc.insert("deadlineEpoch".to_owned(), deadline);
    let next = nightshift_domain::json::pretty(&Value::Object(doc)) + "\n";
    write::replace(file, &next).map_err(|e| failed("the shift policy", file, &e))
}

fn failed(what: &str, at: &std::path::Path, e: &io::Error) -> String {
    format!("{what} {} could not be written: {e}", at.display())
}

/// Put `change` in both places, log it once and drop its record. The caller holds the site lock.
fn finish(site: &Site, change: &Change) -> Result<(), String> {
    if written_in_file(site) != Some(change.to) {
        let file = site
            .path("deadline")
            .ok_or("this layout keeps no deadline")?;
        write::replace(&file, &format!("{}\n", change.to))
            .map_err(|e| failed("the deadline file", &file, &e))?;
    }
    let policy = site.path("shift-policy").filter(|p| p.is_file());
    if let Some(file) = policy.filter(|_| written_in_policy(site) != Some(change.to)) {
        set_in_policy(&file, change.to.into())?;
    }
    // A finish that stopped after its line wrote it already.
    let logged = site
        .path("shift-log")
        .and_then(|l| fs::read_to_string(l).ok())
        .is_some_and(|t| t.lines().any(|l| l.ends_with(&change.line)));
    if !logged {
        shift_log::append(site, &change.line)
            .map_err(|e| format!("the shift log could not be written: {e}"))?;
    }
    if let Some(at) = record(site) {
        write::drop_path(&at).map_err(|e| format!("{} was not removed: {e}", at.display()))?;
    }
    Ok(())
}

/// Finish an extension that was decided and interrupted. The caller holds the site lock.
pub fn settle(site: &Site) {
    if let Some(change) = pending(site) {
        if let Err(e) = finish(site, &change) {
            eprintln!("nightshift: the extended deadline holds, but {e}");
        }
    }
}

/// An extension that was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extended {
    pub from: i64,
    pub to: i64,
    /// The extension was decided before and this call finished it: nothing more was added.
    pub finished: bool,
}

/// A moment as messages name it: local time with the zone's offset.
#[must_use]
pub fn spoken(at: i64) -> String {
    clock::local_time(at, Precision::Minute).unwrap_or_else(|| at.to_string())
}

/// Why the shift of `site` cannot be extended; `None` when it can.
fn refused(site: &Site) -> Option<String> {
    let plain = |key: &str| site.path(key).is_some_and(|p| is_plain_file(&p));
    if plain("ended") {
        return Some("this shift has ended, and an ended shift has no deadline to extend; start the shift again with its new length".to_owned());
    }
    if !site.path("armed").is_some_and(|a| a.is_file()) {
        return Some("no shift is armed here, so there is no deadline to extend; give the plan its length, then start it".to_owned());
    }
    if site
        .path("stop")
        .is_some_and(|s| fs::symlink_metadata(s).is_ok())
    {
        return Some("a stop-work order stands, and extending a shift does not lift it; resume the shift with Start first".to_owned());
    }
    if let ShiftPolicy::Malformed(why) = crate::policy_view::shift_policy(site) {
        return Some(format!("the shift policy cannot be read ({why}), so the deadline cannot change in both places; run ns doctor"));
    }
    None
}

/// The moment `ask` names, after `from` and after `now`.
fn target(ask: &Ask, from: i64, now: i64) -> Result<i64, String> {
    let to = match ask {
        Ask::Hours(n) => n
            .checked_mul(SECONDS_PER_HOUR)
            .and_then(|s| from.checked_add(s)),
        Ask::Until(at) => Some(*at),
    }
    .filter(|at| clock::local_time(*at, Precision::Minute).is_some())
    .ok_or("that is past the last date the clock can hold")?;
    if to <= from {
        return Err(format!(
            "{} is not after the current deadline, {}, and extending never shortens a shift",
            spoken(to),
            spoken(from)
        ));
    }
    if to <= now {
        return Err(format!(
            "the current deadline, {}, has passed, and {} has passed too; name a later time with --until",
            spoken(from),
            spoken(to)
        ));
    }
    Ok(to)
}

/// What extending the armed shift as `ask` says would do, without doing it.
///
/// # Errors
/// Why it cannot be done.
pub fn preview(site: &Site, ask: &Ask) -> Result<Extended, String> {
    if let Some(why) = refused(site) {
        return Err(why);
    }
    if let Some(change) = pending(site).filter(|c| c.ask == ask.key()) {
        return Ok(change.finished());
    }
    let from = in_force(site).ok_or(NO_DEADLINE)?;
    Ok(Extended {
        from,
        to: target(ask, from, clock::epoch_now())?,
        finished: false,
    })
}

/// Move the armed shift's deadline later, as `ask` says, in both places at once. `said` is how the
/// owner asked, for the shift log.
///
/// # Errors
/// Why nothing changed; or, when a write failed after the extension was decided, that it holds and
/// how to finish it.
pub fn extend(site: &Site, ask: &Ask, said: &str) -> Result<Extended, String> {
    let at = record(site)
        .ok_or("this project's records are in an earlier layout; run ns migrate-state, then run this again")?;
    let _held = site
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or("another Nightshift command holds this project's lock; wait a moment, then run this again")?;
    // The shift may have ended while the lock was held.
    if let Some(why) = refused(site) {
        return Err(why);
    }
    let holds = |change: &Change, why: &str| {
        format!(
            "the new deadline, {}, is recorded and holds, but {why}. Fix that, then run the same command again: it finishes this extension and adds nothing to it",
            spoken(change.to)
        )
    };
    if let Some(change) = pending(site) {
        finish(site, &change).map_err(|e| holds(&change, &e))?;
        if change.ask == ask.key() {
            return Ok(change.finished());
        }
    }
    let from = in_force(site).ok_or(NO_DEADLINE)?;
    let to = target(ask, from, clock::epoch_now())?;
    let change = Change {
        file: written_in_file(site),
        policy: written_in_policy(site),
        to,
        ask: ask.key(),
        line: format!(
            "deadline extended at the owner's request: {} ({from}) → {} ({to}); {said}",
            spoken(from),
            spoken(to)
        ),
    };
    write::replace(&at, &change.to_json().to_string())
        .map_err(|e| format!("{}; nothing was changed", failed("the record", &at, &e)))?;
    finish(site, &change).map_err(|e| holds(&change, &e))?;
    Ok(Extended {
        from,
        to,
        finished: false,
    })
}
