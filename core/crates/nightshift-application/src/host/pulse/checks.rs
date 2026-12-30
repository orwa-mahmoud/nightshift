//! When a shift's checks are due: after so many items, after so many minutes, or at the end. The
//! shift runs them; this only says when, from what the log shows ran.

use crate::system::fs;

use nightshift_domain::morning_read::gate_commands;
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::shift_choices::{standing, Checks, Choices};

use crate::project::site::Site;
use crate::record::decisions::ParkNotice;
use crate::rules::rules_loader::{load, Strictness};
use crate::system::clock::epoch_now;

/// How often the log is read while nothing was ticked, in seconds.
const LOOK_AGAIN: i64 = 60;
/// How long a notice nobody acted on stands before it is said again, in seconds.
const SAY_AGAIN: i64 = 600;
pub(crate) const STATE: &str = "checks-due";

/// When the shift's checks run: as the rules in force say, the shift's own over the project's, so a
/// change made while it runs holds. A punch list written before its plan's choices were kept beside
/// it may still say it in a line of its own, read when the rules leave it to words of the punch
/// list's own. `None` when nothing says.
#[must_use]
pub fn checks_of(site: &Site, punch_list: &str) -> Option<Checks> {
    let ruled = load(site, Strictness::Lenient, &ParkNotice)
        .ok()
        .and_then(|rules| {
            let said = |key: &str| rules.get_in("shift", key).unwrap_or_default();
            Checks::of_rules(&said("verificationProfile"), &said("verificationEvery"))
        });
    ruled.or_else(|| Choices::of(punch_list).checks)
}

/// When the shift's checks run, as its agent is told: as [`checks_of`] says, and never when no rule
/// names a cadence at all, which is how a shift then works. `None` only when the rules leave it to
/// words of the punch list's own.
#[must_use]
pub fn in_force(site: &Site, punch_list: &str) -> Option<Checks> {
    checks_of(site, punch_list).or_else(|| {
        let named = load(site, Strictness::Lenient, &ParkNotice)
            .ok()
            .and_then(|rules| rules.get_in("shift", "verificationProfile"))
            .is_some_and(|profile| !profile.is_empty());
        (!named).then_some(Checks::Never)
    })
}

fn seen(site: &Site) -> (usize, i64, i64) {
    let text = site
        .path("usage")
        .and_then(|d| fs::read_to_string(d.join(STATE)).ok())
        .unwrap_or_default();
    let mut parts = text.split_whitespace();
    let ticked = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let mut number = || parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    (ticked, number(), number())
}

/// The line that says the checks are due, for the shift that runs them; empty when they are not.
pub(super) fn notice(site: &Site) -> String {
    let text = crate::shift::punch_file::text(site);
    let gates = gate_commands(&text);
    let Some(checks) = checks_of(site, &text) else {
        return String::new();
    };
    if gates.is_empty() || matches!(checks, Checks::Never | Checks::EachItem) {
        return String::new();
    }
    let items = punch::items(&text);
    let ticked: Vec<String> = items
        .iter()
        .filter(|i| i.state == ItemState::Ticked)
        .map(|i| i.label.clone())
        .collect();
    let open = items
        .iter()
        .enumerate()
        .any(|(nth, i)| punch::item_is_open_work(&text, nth, i));
    let now = epoch_now();
    let (seen_ticked, looked, told) = seen(site);
    let moved = seen_ticked != ticked.len();
    if !moved && now - looked < LOOK_AGAIN {
        return String::new();
    }
    let events = crate::shift::events::read(site).events;
    // The first thing the log says happened: a background start records none of its own.
    let started = events.iter().map(|e| e.at).min().unwrap_or(now);
    let at = standing(checks, &events, &gates, &ticked, started, now);
    let ended = !open && at.items_since > 0;
    let says = (at.due || ended)
        && (moved || at.last.is_some_and(|l| l > told) || now - told >= SAY_AGAIN);
    keep(site, ticked.len(), now, if says { now } else { told });
    if !says {
        return String::new();
    }
    let (why, then) = if ended {
        (
            "every item is ticked and they have not run since the last one".to_owned(),
            "before you finish",
        )
    } else {
        (since(checks, at.items_since), "before the next item")
    };
    format!("checks: due — {why}. Run the `## Gates` commands now, {then}, and fix what is red.")
}

/// How long it has been since the checks ran, as `checks` count it.
fn since(checks: Checks, items: u64) -> String {
    match checks {
        Checks::Minutes(n) => format!("{n} minutes passed since they last ran"),
        _ => format!("{items} items are done since they last ran"),
    }
}

/// Keeps how many items were done when the log was last read, when that was, and when a notice was
/// last said.
fn keep(site: &Site, ticked: usize, looked: i64, told: i64) {
    let Some(dir) = site.path("usage") else {
        return;
    };
    let state = format!("{ticked} {looked} {told}\n");
    if let Err(e) = fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join(STATE), state)) {
        eprintln!("nightshift: when the checks are due was not kept: {e}");
    }
}
