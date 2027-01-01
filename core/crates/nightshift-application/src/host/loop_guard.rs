//! The loop guard at work: each completed tool call a host reports moves the session's streak of
//! identical failures, the model is told once when it reaches the warning threshold, and, only
//! where the rules set a stopping threshold, the next identical request is refused once. The
//! streak is the person's own, kept beside what Nightshift installs for them, and holds
//! fingerprints, never a command or its output.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use nightshift_domain::loop_guard::{
    self, fingerprint, Seen, Streak, DEFAULT_STOP_AT, DEFAULT_WARN_AT,
};
use nightshift_domain::observed::{self, Outcome, Reported};
use serde_json::Value;

use crate::host::hook_io::field;
use crate::host::hosts;
use crate::project::site::Site;
use crate::record::said::{said, Said};
use crate::rules::rules_loader;

const BLOCK: &str = "loopGuard";

/// The ending of the file that holds a session's streak.
pub const STREAK_ENDING: &str = "streak";

/// One threshold of the rules in force for the site's shift; `default` when no rule states a whole
/// number.
fn threshold(site: &Site, key: &str, default: u32) -> u32 {
    rules_loader::in_force(site)
        .and_then(|r| r.get_in(BLOCK, key))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// How many identical failures in a row bring one warning; zero never warns.
#[must_use]
pub fn warn_at(site: &Site) -> u32 {
    threshold(site, "warnAt", DEFAULT_WARN_AT)
}

/// How many identical failures in a row refuse the next identical request once; zero, the shipped
/// value, never refuses.
#[must_use]
pub fn stop_at(site: &Site) -> u32 {
    threshold(site, "stopAt", DEFAULT_STOP_AT)
}

/// Where a session's streak is kept; `None` for a session with no usable name or a person with no
/// data folder, and then nothing is counted.
fn file(session: &str) -> Option<PathBuf> {
    let named = !session.is_empty()
        && session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    named
        .then(crate::installed::core_release::user_data)
        .flatten()
        .map(|d| {
            d.join("sessions")
                .join(format!("{session}.{STREAK_ENDING}"))
        })
}

fn load(session: &str) -> Option<Streak> {
    fs::read_to_string(file(session)?)
        .ok()
        .and_then(|text| Streak::parse(&text))
}

fn save(session: &str, streak: Option<&Streak>) {
    let Some(file) = file(session) else {
        return;
    };
    let done = match streak {
        Some(streak) => file
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| crate::system::write::replace(&file, &streak.line())),
        None if file.is_there() => fs::remove_file(&file),
        None => Ok(()),
    };
    if let Err(e) = done {
        eprintln!(
            "nightshift: the streak in {} was not kept: {e}",
            file.display()
        );
    }
}

/// The fingerprint of a request: its tool, its input and where it runs.
fn input_of(host: &str, doc: &Value, tool: &str) -> String {
    let of = |name: &str| field(doc, &hosts::field(host, name).unwrap_or_default());
    fingerprint(&[tool, &of("IN_TOOL_INPUT"), &of("IN_CWD")])
}

/// What a post-tool payload says was done; `None` for a payload that names no tool.
fn seen(host: &str, doc: &Value) -> Option<(String, Seen)> {
    let of = |name: &str| field(doc, &hosts::field(host, name).unwrap_or_default());
    let tool = of("IN_TOOL");
    if tool.is_empty() {
        return None;
    }
    if hosts::listed(host, "READ_TOOLS", &tool) {
        return Some((tool, Seen::Outside));
    }
    let call = of("IN_CALL");
    let event = of("IN_EVENT");
    let output = [of("IN_OUTPUT"), of("IN_ERROR_OUTPUT")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let (outcome, exit) = observed::outcome(&Reported {
        failure_event: hosts::listed(host, "FAILED_EVENTS", &event),
        success_event: hosts::listed(host, "SUCCESS_EVENTS", &event),
        interrupted: of("IN_INTERRUPTED") == "true",
        output: &output,
        exit: of("IN_EXIT").parse().ok(),
    });
    // A wait or a poll is a planned pause, and a result the host did not report cannot be
    // matched: both are something else that was done.
    let planned = hosts::listed(host, "SHELL_TOOLS", &tool) && loop_guard::waits(&of("IN_COMMAND"));
    if outcome != Outcome::Failed || planned {
        return Some((tool, Seen::Other { call }));
    }
    let ended_ms = crate::system::clock::epoch_now().saturating_mul(1000);
    // Whole milliseconds; a fraction a host adds is below what ordering needs.
    let started_ms = of("IN_DURATION")
        .split('.')
        .next()
        .and_then(|whole| whole.parse::<i64>().ok())
        .filter(|took| *took >= 0)
        .map(|took| ended_ms - took);
    let failure = Seen::Failure {
        input: input_of(host, doc, &tool),
        result: fingerprint(&[
            &exit.map_or_default(|code| code.to_string()),
            &loop_guard::steady(&output),
        ]),
        call,
        started_ms,
        ended_ms,
    };
    Some((tool, failure))
}

fn log(site: &Site, line: &str) {
    if let Err(e) = crate::shift::shift_log::append(site, line) {
        eprintln!("nightshift: the shift log was not written: {e}");
    }
}

/// The shift and the item a session's calls belong to.
fn scope(site: &Site) -> (String, String) {
    (
        site.selected_shift().unwrap_or_default(),
        crate::host::usage::active(site).unwrap_or_default(),
    )
}

/// Take one post-tool payload into the session's streak, and return the warning the model is
/// owed, if one is. A payload that cannot be read leaves the streak as it is and work goes on.
#[must_use]
pub fn observe(site: &Site, host: &str, session: &str, payload: &str) -> String {
    let Ok(doc) = serde_json::from_str::<Value>(payload) else {
        return String::new();
    };
    let Some((tool, what)) = seen(host, &doc) else {
        return String::new();
    };
    let (run, item) = scope(site);
    let before = load(session);
    let owed = before.as_ref().is_some_and(|s| s.warn_due);
    let after = loop_guard::step(before.clone(), &run, &item, &what, warn_at(site));
    if after != before {
        save(session, after.as_ref());
    }
    let Some(streak) = after.filter(|s| s.warn_due) else {
        return String::new();
    };
    if !owed {
        log(
            site,
            &format!(
                "loop guard: the same {tool} call failed the same way {} times in a row during {item}; the model was told",
                streak.count
            ),
        );
    }
    loop_guard::warning(&tool, streak.count)
}

/// Record that the warning the session was owed has been said.
pub fn said(session: &str) {
    if let Some(mut streak) = load(session).filter(|s| s.warn_due) {
        streak.warn_due = false;
        save(session, Some(&streak));
    }
}

/// Why the request in a pre-tool payload is refused, when the rules set a stopping threshold and
/// it is the request that keeps failing. Refusing resets the streak, so the same request runs
/// when it is sent again. `None` lets it through, which is what every doubt does.
#[must_use]
pub fn refuse(site: &Site, host: &str, session: &str, payload: &str) -> Option<String> {
    let stop_at = stop_at(site);
    if stop_at == 0 {
        return None;
    }
    let streak = load(session)?;
    let doc = serde_json::from_str::<Value>(payload).ok()?;
    let tool = field(&doc, &hosts::field(host, "IN_TOOL").unwrap_or_default());
    let (run, item) = scope(site);
    if tool.is_empty() || !streak.refuses(&run, &item, &input_of(host, &doc, &tool), stop_at) {
        return None;
    }
    save(session, None);
    log(
        site,
        &format!(
            "loop guard: refused one {tool} request after {} identical failures in a row during {item} (loopGuard.stopAt {stop_at})",
            streak.count
        ),
    );
    Some(loop_guard::refusal(&tool, streak.count))
}

/// What the host's events leave the guard unable to see, for Doctor; empty for a host with no gap.
#[must_use]
pub fn gaps(host: &str) -> Vec<Said> {
    let has = |name: &str| hosts::field(host, name).is_some_and(|v| !v.is_empty());
    let mut out = Vec::new();
    if !has("FAILED_EVENTS") && !has("IN_EXIT") {
        out.push(said!(
            "loopGuardNoResult",
            "the host reports no result for a tool call, so repeated failures are not counted"
        ));
    } else if !has("FAILED_EVENTS") {
        out.push(said!(
            "loopGuardNoFailure",
            "the host sends no event for a failed call, so a failure is counted only where the payload carries an exit status"
        ));
    }
    if has("FAILED_EVENTS") || has("IN_EXIT") {
        if !has("IN_CALL") {
            out.push(said!(
                "loopGuardNoCallId",
                "the host gives a call no id, so an event sent twice counts twice"
            ));
        }
        if !has("IN_DURATION") {
            out.push(said!(
                "loopGuardNoDuration",
                "the host does not say how long a call took, so calls that overlap are counted in the order they end"
            ));
        }
    }
    out
}
