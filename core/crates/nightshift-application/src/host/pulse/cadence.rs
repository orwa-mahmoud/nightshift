//! When a progress report is due: the cadence windows, receipt changes and the progress and report
//! settings.

use super::{
    active, agents, armed, cadence_line, epoch_now, fields, fs, is_plain_file, receipt_paths,
    receipts, receipts_enabled, usage, Path, Site, PROGRESS_MINUTES_DEFAULT,
    PROGRESS_TOKENS_DEFAULT,
};
use crate::system::fs::OnDisk as _;

/// A short stable digest of a receipt file, or `None` when it is not a plain file.
pub(super) fn receipt_hash(receipt: &Path) -> Option<String> {
    if !is_plain_file(receipt) {
        return None;
    }
    let bytes = fs::read(receipt).ok()?;
    Some(
        nightshift_domain::digest::sha256_hex(&bytes)
            .chars()
            .take(16)
            .collect(),
    )
}

/// Where the current cadence window started, `(epoch, total fields)`: the later of the item's
/// start mark and the last time its receipt changed, so a progress update restarts the window and
/// nothing else does.
pub(super) fn cadence_window(site: &Site, receipt: &Path) -> Option<(i64, String)> {
    let dir = usage::dir(site)?;
    let marks = fs::read_to_string(dir.join(nightshift_domain::layout::MARKS_FILE)).ok()?;
    let last = marks.lines().last().unwrap_or("");
    let cells: Vec<&str> = last.split('\t').collect();
    let epoch: i64 = cells.first().and_then(|e| e.parse().ok()).unwrap_or(0);
    let total = cells.get(2).copied().unwrap_or("").to_owned();
    let stamp = dir.join("window");
    if let Some(hash) = receipt_hash(receipt) {
        if !is_plain_file(&stamp) {
            // First sight of this file is not a refresh, so the window stays where the item began.
            fs::create_dir_all(&dir).ok()?;
            if let Err(e) = fs::write(&stamp, format!("{epoch}\t{hash}\t{total}\n")) {
                eprintln!("nightshift: {} was not written: {e}", stamp.display());
            }
        } else if stamp_hash(&stamp) != hash {
            restart_window(site, &stamp, &hash);
        }
    }
    Some(
        window_stamp(&stamp)
            .filter(|(at, _)| *at > epoch)
            .unwrap_or((epoch, total)),
    )
}

/// The receipt hash the window stamp at `stamp` was written for.
pub(super) fn stamp_hash(stamp: &Path) -> String {
    fs::read_to_string(stamp)
        .ok()
        .and_then(|t| {
            t.lines()
                .next()
                .and_then(|l| l.split('\t').nth(1).map(str::to_owned))
        })
        .unwrap_or_default()
}

/// The window restarted now for a receipt that changed to `hash`, and the receipt and report
/// reminders cleared.
pub(super) fn restart_window(site: &Site, stamp: &Path, hash: &str) {
    let now_total = usage::total(site).unwrap_or_default();
    if let Err(e) = fs::write(stamp, format!("{}\t{hash}\t{now_total}\n", epoch_now())) {
        eprintln!("nightshift: {} was not written: {e}", stamp.display());
    }
    for p in ["receipt-due", "report-due"]
        .into_iter()
        .filter_map(|key| site.path(key))
        .filter(|p| p.is_named())
    {
        if let Err(e) = fs::remove_file(&p) {
            eprintln!("nightshift: {} was not removed: {e}", p.display());
        }
    }
}

/// The start and total fields the window stamp at `stamp` records.
pub(super) fn window_stamp(stamp: &Path) -> Option<(i64, String)> {
    if !is_plain_file(stamp) {
        return None;
    }
    let line = fs::read_to_string(stamp).unwrap_or_default();
    let cells: Vec<&str> = line.lines().next().unwrap_or("").split('\t').collect();
    let at = cells.first().and_then(|e| e.parse::<i64>().ok())?;
    Some((at, cells.get(2).copied().unwrap_or("").to_owned()))
}

pub(super) fn whole_setting(site: &Site, key: &str, default: i64) -> i64 {
    let v = receipts(site, key);
    if nightshift_domain::words::is_digits(&v) {
        v.parse().unwrap_or(default)
    } else {
        default
    }
}

pub(super) fn countable(f: &str) -> i64 {
    let n = |k: &str| {
        fields::field(f, k)
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0)
    };
    n("input") + n("output")
}

/// Whether the owner's cadence says a progress update is due for `label`.
pub(super) fn progress_due(site: &Site, label: &str) -> bool {
    let mut mode = receipts(site, "progressMode");
    if mode.is_empty() {
        mode = "time".into();
    }
    if mode == "completion-only" {
        return false;
    }
    let receipt = receipt_paths::path(site, label, None);
    let Some((epoch, base)) = cadence_window(site, &receipt) else {
        return false;
    };
    let now = epoch_now();
    let minutes = whole_setting(site, "progressMinutes", PROGRESS_MINUTES_DEFAULT);
    let tokens = whole_setting(site, "progressTokens", PROGRESS_TOKENS_DEFAULT);
    let time_due = now - epoch >= minutes * 60;
    match mode.as_str() {
        "time" => time_due,
        "tokens" | "either" => {
            let spent = if receipts(site, "usage") == "off" {
                None
            } else {
                usage::total(site)
            };
            if let Some(spent) = spent {
                if countable(&fields::sub(&spent, &base)) >= tokens {
                    return true;
                }
            } else if mode == "tokens" && time_due {
                // A token cadence with no counter to read is a time cadence, not a silence.
                return true;
            }
            mode == "either" && time_due
        }
        _ => false,
    }
}

/// The cadence line, once due, standing until the receipt changes or the item is ticked.
pub(super) fn report_due(site: &Site) -> Option<String> {
    if !armed(site) || !receipts_enabled(site) {
        return None;
    }
    let label = active::item(site).filter(|l| !l.is_empty())?;
    let receipt = receipt_paths::path(site, &label, None);
    if !receipt.holds_file()
        && !agents::held_items(site, &site.selected_shift().unwrap_or_default()).is_empty()
    {
        return None;
    }
    let want = cadence_line(site, &label);
    let marker = site.path("receipt-due")?;
    if is_plain_file(&marker) {
        let due = fs::read_to_string(&marker).unwrap_or_default();
        if due.contains(&format!("for {label} —")) || due.ends_with(&format!("for {label}")) {
            // Refreshing the receipt is what answers the notice.
            cadence_window(site, &receipt);
            if marker.holds_file() {
                return Some(due);
            }
        } else if let Err(e) = fs::remove_file(&marker) {
            eprintln!("nightshift: {} was not removed: {e}", marker.display());
        }
    }
    if !progress_due(site, &label) {
        return None;
    }
    fs::write(&marker, &want).ok()?;
    Some(want)
}

pub(super) fn previous_get(dir: &Path, key: &str) -> Option<String> {
    let file = dir.join("previous-pulse");
    if !is_plain_file(&file) {
        return None;
    }
    fs::read_to_string(file)
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{key}\t")).map(str::to_owned))
}
