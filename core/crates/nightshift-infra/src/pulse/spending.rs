//! The shift's budget: what it has spent, in time and tokens, against the limits the owner set.

use std::fmt::Write as _;

use super::cadence::countable;
use super::{
    active, armed, budget, duration, epoch_now, fs, punch, receipt_ledger, receipt_paths, receipts,
    scale, shift_log, usage, Site,
};

/// Seconds and tokens an item has spent: its receipt's finished sessions, plus the running span
/// while it is the item being worked, less any pause inside it. `None` for a counter the owner
/// turned off.
pub(super) fn budget_spent(site: &Site, label: &str) -> (Option<i64>, Option<i64>) {
    let receipt = receipt_paths::path(site, label, None);
    let (mut secs, mut toks) = (0_i64, 0_i64);
    let digits = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<i64>().ok())
            .flatten()
    };
    for line in receipt_ledger::session_data(&receipt)
        .unwrap_or_default()
        .lines()
    {
        let c: Vec<&str> = line.split_whitespace().collect();
        if c.is_empty() {
            continue;
        }
        secs += c.get(3).and_then(|v| digits(v)).unwrap_or(0);
        toks += c.get(4).and_then(|v| digits(v)).unwrap_or(0);
        toks += c.get(5).and_then(|v| digits(v)).unwrap_or(0);
    }
    if usage::active(site).as_deref() == Some(label) {
        let (since, mut span) = usage::since_last_mark(site);
        span = span.max(0);
        let last = usage::dir(site)
            .and_then(|d| fs::read_to_string(d.join(nightshift_domain::layout::MARKS_FILE)).ok())
            .and_then(|t| {
                t.lines()
                    .last()
                    .and_then(|l| l.split('\t').next().and_then(|e| e.parse::<i64>().ok()))
            });
        if let Some(last) = last {
            if let Some(paused) = usage::paused_between(site, last, last + span) {
                let p: i64 = paused
                    .split('\t')
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                span = (span - p).max(0);
            }
        }
        secs += span;
        toks += countable(&since);
    }
    (
        (receipts(site, "duration") != "off").then_some(secs),
        (receipts(site, "usage") != "off").then_some(toks),
    )
}

pub(super) fn budget_words(secs: Option<i64>, toks: Option<i64>) -> String {
    let mut out = secs.map_or_default(|s| duration(&s.to_string()));
    if let Some(t) = toks {
        if !out.is_empty() {
            out.push_str(" / ");
        }
        nightshift_domain::put!(out, "{} tokens", scale(&t.to_string()));
    }
    out
}

pub(super) fn limit_words(l: budget::Limit) -> String {
    budget_words(
        l.seconds.and_then(|s| i64::try_from(s).ok()),
        l.tokens.and_then(|t| i64::try_from(t).ok()),
    )
}

pub(super) fn over(spent: Option<i64>, limit: Option<u64>) -> bool {
    match (spent, limit.and_then(|l| i64::try_from(l).ok())) {
        (Some(s), Some(l)) => s >= l,
        _ => false,
    }
}

/// Whether the item has spent the hard budget its own line or the shift gives it now.
pub(crate) fn hard_budget_spent(site: &Site, label: &str) -> bool {
    let Ok(limits) = budget::parse(&crate::shift_records::budget_text(site, label)) else {
        return false;
    };
    let (secs, toks) = budget_spent(site, label);
    over(secs, limits.hard.seconds) || over(toks, limits.hard.tokens)
}

/// When the item being worked has just spent a limit: record it once, journal it, and the notice
/// for the agent.
pub(super) fn budget_check(site: &Site) -> Option<String> {
    if !armed(site) {
        return None;
    }
    let label = active::item(site).filter(|l| !l.is_empty())?;
    let parsed = budget::parse(&crate::shift_records::budget_text(site, &label)).ok()?;
    if crate::shift_records::budget_reached(site, &label, "hard").is_some() {
        return None;
    }
    let (st, tk) = budget_spent(site, &label);
    let (level, limit) = if over(st, parsed.hard.seconds) || over(tk, parsed.hard.tokens) {
        ("hard", limit_words(parsed.hard))
    } else if crate::shift_records::budget_reached(site, &label, "soft").is_none()
        && (over(st, parsed.soft.seconds) || over(tk, parsed.soft.tokens))
    {
        ("soft", limit_words(parsed.soft))
    } else {
        return None;
    };
    let file = site.path("budget")?;
    fs::create_dir_all(file.parent()?).ok()?;
    if file.is_symlink() {
        return None;
    }
    let id = punch::item_id_for(&crate::punch_file::text(site), &label);
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .ok()?;
    std::io::Write::write_all(
        &mut out,
        format!("{label}\t{level}\t{}\t{id}\n", epoch_now()).as_bytes(),
    )
    .ok()?;
    let words = budget_words(st, tk);
    if let Err(e) = shift_log::append(
        site,
        &format!("budget · {label} · {level} limit reached ({limit}; spent {words})"),
    ) {
        eprintln!("nightshift: the shift log was not written: {e}");
    }
    Some(if level == "soft" {
        format!("budget: {label} has reached its soft budget ({limit}; spent {words}). Start finishing it now: complete the change in hand, run its checks, write the receipt and tick it.")
    } else {
        format!("budget: {label} has reached its hard budget ({limit}; spent {words}). From the next tool call only wrap-up is allowed: commit the work in progress (git add, then git commit -m \"wip: ...\"), write the item's receipt, then close {label} as stopped: change its box to `- [-]` and add a `Stopped:` sub-bullet naming the limit, what was spent and the commit. Never tick it. Then move to the next item.")
    })
}
