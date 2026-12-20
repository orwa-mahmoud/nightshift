//! The owner's messages and questions: which are new, the notices that carry them, and what the
//! shift has seen.

use std::fmt::Write as _;

use super::{
    armed, epoch_now, exists, fs, inbox, is_plain_file, parking_entries, plain, Path, PidLock,
    Site, ASK_OWNER_WAITING, LOCK_TRIES, MESSAGE_AGENT, MESSAGE_EARLIER_AGENT, MESSAGE_OWNER,
    REVIEW_DISPOSITIONS,
};

/// The owner's messages this session has not been shown, from the messages file's unseen bytes:
/// each owner block with its heading, a blank line between them. Marks them seen.
pub(super) fn message_unseen(site: &Site) -> String {
    let (Some(file), Some(seen)) = (plain(site.path("messages")), site.path("messages-seen"))
    else {
        return String::new();
    };
    let Ok(bytes) = fs::read(&file) else {
        return String::new();
    };
    let length = bytes.len();
    let off = if is_plain_file(&seen) {
        fs::read_to_string(&seen)
            .ok()
            .and_then(|t| t.lines().next().and_then(|l| l.parse::<usize>().ok()))
            .unwrap_or(0)
    } else {
        0
    };
    if length <= off {
        if length != off {
            mark_seen(&seen, length);
        }
        return String::new();
    }
    let text = String::from_utf8_lossy(&bytes[off..length]).into_owned();
    let mut out: Vec<&str> = Vec::new();
    let (mut owner, mut shown) = (false, false);
    for line in text.lines() {
        if line.starts_with(MESSAGE_OWNER) {
            owner = true;
            if shown {
                out.push("");
            }
            shown = true;
            out.push(line);
        } else if [MESSAGE_AGENT, MESSAGE_EARLIER_AGENT]
            .iter()
            .any(|heading| line.starts_with(heading))
        {
            owner = false;
        } else if owner {
            out.push(line);
        }
    }
    mark_seen(&seen, length);
    out.join("\n").trim_end_matches('\n').to_owned()
}

pub(super) fn mark_seen(seen: &Path, size: usize) {
    if let Some(dir) = seen.parent() {
        if fs::create_dir_all(dir).is_err() {
            return;
        }
    }
    if let Err(e) = crate::write::replace(seen, &format!("{size}\n")) {
        eprintln!("nightshift: {} was not written: {e}", seen.display());
    }
}

/// The notice for the owner's new messages; empty when there are none.
pub(super) fn message_notice(site: &Site) -> String {
    let text = message_unseen(site);
    let Some(file) = site.path("messages") else {
        return String::new();
    };
    if text.is_empty() {
        return String::new();
    }
    format!(
        "The owner sent this shift a message in {}:\n\n{text}\n\nAnswer each one once, by appending a \"{MESSAGE_AGENT}<time>\" block with your answer to that file (skip a message you already answered there), then carry on with the item.",
        file.display()
    )
}

/// The notice for each parking-lot entry that waited for the owner's reply for the whole wait,
/// once per entry, under the site lock. Nothing while not armed, under a stop-work order, with
/// askOwner off, or in an agent, which shares its parent's parking lot.
pub(super) fn ask_owner_notice(site: &Site) -> String {
    if !armed(site) || exists(site.path("stop")) {
        return String::new();
    }
    if let Some(run) = site.selected_shift() {
        if site.layout().agent_field(&run, "parent").is_some() {
            return String::new();
        }
    }
    let live = crate::ask_owner::mode(site) == nightshift_domain::ask::Mode::Ask;
    if !live && !crate::ask_owner::enabled(site) {
        return String::new();
    }
    if live {
        // The cards carry their own time and state; the phone's waiting list is not kept twice.
        let held = site
            .path("lock")
            .and_then(|l| PidLock::acquire(&l, LOCK_TRIES));
        return held.map_or_default(|_held| crate::ask_owner::cards_tick(site));
    }
    let (Some(seen), Some(lot)) = (site.path("ask-owner-seen"), parking_entries(site)) else {
        return String::new();
    };
    let Some(lock_path) = site.path("lock") else {
        return String::new();
    };
    let Some(_held) = PidLock::acquire(&lock_path, LOCK_TRIES) else {
        return String::new();
    };
    ask_owner_tick(&seen, &lot, crate::ask_owner::wait(site))
}

pub(super) fn ask_owner_tick(seen: &Path, lot: &Path, wait: u64) -> String {
    if fs::symlink_metadata(seen).is_ok_and(|m| m.file_type().is_symlink()) {
        return String::new();
    }
    let questions = waiting_questions(lot);
    if questions.is_empty() {
        if fs::symlink_metadata(seen).is_ok() {
            if let Err(e) = fs::remove_file(seen) {
                eprintln!("nightshift: {} was not removed: {e}", seen.display());
            }
        }
        return String::new();
    }
    let before = fs::read_to_string(seen).unwrap_or_default();
    let (rows, out) = question_rows(&questions, &before, wait);
    if write_seen(seen, &rows) {
        out.join("\n")
    } else {
        String::new()
    }
}

/// Each distinct waiting question's row for the record, and a reminder for each whose wait of
/// `wait` minutes runs out on this tick; `before` is the record as the last tick left it.
pub(super) fn question_rows(
    questions: &[String],
    before: &str,
    wait: u64,
) -> (String, Vec<String>) {
    let now = epoch_now();
    let unit = if wait == 1 { "minute" } else { "minutes" };
    let wait_seconds = i64::try_from(wait.saturating_mul(60)).unwrap_or(i64::MAX);
    let mut kept: Vec<&str> = Vec::new();
    let (mut rows, mut out) = (String::new(), Vec::new());
    for q in questions
        .iter()
        .map(String::as_str)
        .filter(|q| !q.is_empty())
    {
        if kept.contains(&q) {
            continue;
        }
        kept.push(q);
        let (t, s, due) = question_state(before, q, now, wait_seconds);
        if due {
            out.push(format!(
                "No reply from the owner on '{q}' after {wait} {unit}. Apply your default and close the entry with the no-reply note."
            ));
        }
        writeln!(rows, "{t}\t{s}\t{q}").expect("a String takes any text");
    }
    (rows, out)
}

/// The questions in the parking lot at `lot` still waiting on the owner.
pub(super) fn waiting_questions(lot: &Path) -> Vec<String> {
    if !is_plain_file(lot) {
        return Vec::new();
    }
    fs::read_to_string(lot)
        .map_or_default(|t| inbox::read(&t).waiting(REVIEW_DISPOSITIONS, ASK_OWNER_WAITING))
}

/// When question `q` was first seen waiting and whether the owner was told of it, from the
/// record `before`; a question new to it waits from `now`. The flag is set when its wait of
/// `wait_seconds` runs out on this tick, which tells it.
pub(super) fn question_state(
    before: &str,
    q: &str,
    now: i64,
    wait_seconds: i64,
) -> (String, String, bool) {
    let (mut t, mut s) = before
        .lines()
        .find_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let (Some(t), Some(s), Some(question)) = (parts.next(), parts.next(), parts.next())
            else {
                return None;
            };
            (question == q).then(|| (t.to_owned(), s.to_owned()))
        })
        .unwrap_or_default();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
        t = now.to_string();
        s = "waiting".into();
    }
    if s != "told" {
        s = "waiting".into();
    }
    let due = s == "waiting" && now - t.parse::<i64>().unwrap_or(now) >= wait_seconds;
    if due {
        s = "told".into();
    }
    (t, s, due)
}

/// The record of waiting questions written to `seen`; whether it was.
pub(super) fn write_seen(seen: &Path, rows: &str) -> bool {
    if let Some(dir) = seen.parent() {
        if fs::create_dir_all(dir).is_err() {
            return false;
        }
    }
    if let Err(e) = crate::write::replace(seen, rows) {
        eprintln!("nightshift: {} was not written: {e}", seen.display());
        return false;
    }
    true
}
