//! What a shift's records establish about where its time went, as claims for the time-state engine.
//! A shift that keeps event logs is read from them; the records an earlier runtime wrote (pauses,
//! resumes, marks and the shift log's watchman lines) are read too, so a shift that began before
//! the event logs keeps its history. A stretch no record establishes is left unclaimed, and the
//! engine shows it as no activity recorded.

use std::fs;
use std::sync::LazyLock;

use nightshift_domain::events::{Event, Kind};
use nightshift_domain::outage::{self, Outage};
use nightshift_domain::time_states::{Claim, State};
use regex::Regex;

use crate::site::Site;

static LOG_STAMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:- )?(\d{4}-\d{2}-\d{2} \d{2}:\d{2}(?::\d{2})?)").expect("compiles")
});

/// Text the watchman writes when a revival is answered by the usage limit, so the limit still
/// holds then.
const LIMIT_AGAIN: &str = "met the usage limit again";

fn epochs(text: &str) -> Vec<i64> {
    text.lines()
        .filter_map(|l| l.split('\t').next()?.trim().parse().ok())
        .collect()
}

/// The epoch of the time `text` opens with, as the shift log writes one.
fn stamp(text: &str) -> Option<i64> {
    let stamp = LOG_STAMP.captures(text)?.get(1)?.as_str().replace(' ', "T");
    let seconds = if stamp.len() == 16 { ":00" } else { "" };
    crate::clock::parse_local(&(stamp + seconds))
}

/// From when to when the usage limit answered every resume, as a line of the shift log says it.
fn limited_stretch(line: &str) -> Option<(i64, i64)> {
    let o = Outage::of_line(line).filter(|o| o.cause == outage::USAGE_LIMIT)?;
    Some((stamp(&o.from)?, stamp(&o.to)?))
}

/// One shift-log line's time, to the minute or the second, and the line.
fn log_lines(site: &Site) -> Vec<(i64, String)> {
    let text = site
        .path("shift-log")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    text.lines()
        .filter_map(|l| Some((stamp(l)?, l.to_owned())))
        .collect()
}

fn usage_file(site: &Site, name: &str) -> String {
    crate::usage::dir(site)
        .and_then(|d| fs::read_to_string(d.join(name)).ok())
        .unwrap_or_default()
}

/// A usage limit ends at the first resume the limit did not answer: a resume the watchman logs as
/// met by the limit again (to the minute it logs) does not end it. `None` when no resume ends it.
fn limit_end(from: i64, resumes: &[i64], again: &[i64]) -> Option<i64> {
    resumes.iter().copied().filter(|r| *r > from).find(|r| {
        let next = resumes.iter().copied().find(|n| n > r).unwrap_or(i64::MAX);
        !again.iter().any(|t| *t >= r - 60 && *t < next)
    })
}

/// The claims the earlier runtime's records establish.
fn legacy(site: &Site) -> Vec<Claim> {
    let mut resumes = epochs(&usage_file(site, nightshift_domain::layout::RESUMES_FILE));
    resumes.sort_unstable();
    let marks = usage_file(site, nightshift_domain::layout::MARKS_FILE);
    let mut starts: Vec<i64> = marks
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (matches!(f.get(3), Some(&"arm" | &"resume"))).then(|| f[0].parse().ok())?
        })
        .collect();
    starts.sort_unstable();
    let log = log_lines(site);
    let mut again: Vec<i64> = log
        .iter()
        .filter(|(_, l)| l.contains(LIMIT_AGAIN))
        .map(|(t, _)| *t)
        .collect();
    for (from, to) in log.iter().filter_map(|(_, l)| limited_stretch(l)) {
        again.extend(resumes.iter().filter(|r| (from..=to).contains(*r)));
    }
    let mut out = Vec::new();
    for line in usage_file(site, nightshift_domain::layout::PAUSES_FILE).lines() {
        let mut f = line.splitn(2, '\t');
        let (Some(Ok(at)), why) = (f.next().map(str::parse::<i64>), f.next().unwrap_or("")) else {
            continue;
        };
        let (state, end) = if why.contains("usage limit") {
            (State::UsageLimit, limit_end(at, &resumes, &again))
        } else if why.contains("stop") {
            (State::OwnerStop, starts.iter().copied().find(|s| *s > at))
        } else {
            continue;
        };
        if let Some(to) = end {
            out.push(Claim {
                from: at,
                to,
                state,
                worker: String::new(),
                reason: why.to_owned(),
            });
        }
    }
    out
}

/// The claims a shift's event logs establish: each state from the event that opens it to the event
/// that ends it. A state nothing ended yet holds until the last event read.
fn from_events(events: &[Event]) -> Vec<Claim> {
    let last = events.last().map_or(0, |e| e.at);
    let mut out = Vec::new();
    for (i, e) in events.iter().enumerate() {
        let (state, ends): (State, &[Kind]) = match e.kind {
            Kind::UsageLimit => (
                State::UsageLimit,
                &[Kind::Replied, Kind::Activity, Kind::OwnerStop],
            ),
            Kind::OwnerStop => (State::OwnerStop, &[Kind::Started]),
            Kind::Paused => (State::Paused, &[Kind::Started]),
            Kind::Interrupted => (
                State::Interrupted,
                &[Kind::Revived, Kind::Activity, Kind::OwnerStop],
            ),
            Kind::Blocked => (State::Blocked, &[Kind::Unblocked, Kind::Activity]),
            _ => continue,
        };
        let same = |o: &Event| e.worker.is_empty() || o.worker.is_empty() || o.worker == e.worker;
        let to = events[i + 1..]
            .iter()
            .find(|o| o.at > e.at && ends.contains(&o.kind) && same(o))
            .map_or(last, |o| o.at);
        if to > e.at {
            out.push(Claim {
                from: e.at,
                to,
                state,
                worker: if state == State::Blocked {
                    e.worker.clone()
                } else {
                    String::new()
                },
                reason: if e.reason.is_empty() {
                    state.label().to_owned()
                } else {
                    e.reason.clone()
                },
            });
        }
    }
    out
}

/// Every claim `site`'s run's records establish, and the ids its event streams disagree about.
#[must_use]
pub fn claims(site: &Site) -> (Vec<Claim>, Vec<String>) {
    claims_from(site, crate::events::read(site))
}

/// The same, from event streams already read.
#[must_use]
pub fn claims_from(
    site: &Site,
    merged: nightshift_domain::events::Merged,
) -> (Vec<Claim>, Vec<String>) {
    // The earlier records speak for the time before the shift's first event; after it the events do.
    let first = merged.events.first().map_or(i64::MAX, |e| e.at);
    let mut out: Vec<Claim> = legacy(site)
        .into_iter()
        .filter(|c| c.from < first)
        .collect();
    out.extend(from_events(&merged.events));
    (out, merged.conflicts)
}

#[cfg(test)]
mod tests {
    use super::{from_events, limit_end};
    use nightshift_domain::events::{Event, Kind};
    use nightshift_domain::time_states::State;

    #[test]
    fn a_revival_the_limit_answers_does_not_end_it() {
        // The limit at 100; a revival at 200 met it again (logged at minute 180); the next resume
        // at 900 got through.
        assert_eq!(limit_end(100, &[200, 900], &[180]), Some(900));
        assert_eq!(limit_end(100, &[200], &[]), Some(200));
        assert_eq!(limit_end(100, &[200], &[200]), None);
    }

    fn e(at: i64, kind: Kind) -> Event {
        Event {
            id: format!("{at}"),
            at,
            kind,
            worker: String::new(),
            item: String::new(),
            reason: String::new(),
            data: serde_json::Map::new(),
        }
    }

    #[test]
    fn events_open_and_end_their_states() {
        let claims = from_events(&[
            e(10, Kind::UsageLimit),
            e(40, Kind::Attempt),
            e(70, Kind::Activity),
            e(80, Kind::OwnerStop),
            e(95, Kind::Started),
        ]);
        let got: Vec<(i64, i64, State)> = claims.iter().map(|c| (c.from, c.to, c.state)).collect();
        assert_eq!(
            got,
            [(10, 70, State::UsageLimit), (80, 95, State::OwnerStop)]
        );
    }
}
