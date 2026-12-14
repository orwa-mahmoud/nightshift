//! What the post-tool pulse does for every host: the liveness pulse, the item marks, and the
//! notices it passes to the model (the owner's messages, unanswered phone questions, the receipt
//! lines, a budget just spent, a standing stop-work order). Silent when there is nothing to say,
//! and never fatal: a tool call never fails because the pulse could not write.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::session_words::{duration, scale};
use nightshift_domain::{budget, inbox, usage as fields};

use crate::clock::{epoch_now, today};
use crate::host_adapter::cursor_worker_id;
use crate::lease;
use crate::lock::PidLock;
use crate::run_page::{parking_entries, REVIEW_DISPOSITIONS};
use crate::shift_records::{receipts, receipts_enabled, session_line};
use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::{active, architecture, gate_usage, helpers, receipt_files, receipt_ledger};
use crate::{receipts as receipt_paths, shift_log, usage};

/// The heading an owner's message opens with in the messages file.
pub const MESSAGE_OWNER: &str = "## Owner · ";
/// The heading a worker's reply opens with.
pub const MESSAGE_WORKER: &str = "## Worker · ";
/// The marker a parking-lot entry carries while the shift waits for the owner's reply.
pub const ASK_OWNER_WAITING: &str = "waiting for owner";
/// Minutes between progress notices when nothing sets it.
const PROGRESS_MINUTES_DEFAULT: i64 = 20;
/// Tokens between progress notices when nothing sets it.
const PROGRESS_TOKENS_DEFAULT: i64 = 100_000;
/// How long the pulse waits for the site lock before leaving the marks to its holder.
const LOCK_TRIES: u32 = 20;

/// A record the pulse keeps for its next call; one that cannot be written is named on stderr and
/// never fails the tool call.
fn best<T>(result: std::io::Result<T>, what: &Path) {
    if let Err(e) = result {
        eprintln!("nightshift: {} was not updated: {e}", what.display());
    }
}

fn plain(path: Option<PathBuf>) -> Option<PathBuf> {
    path.filter(|p| is_plain_file(p))
}

fn exists(path: Option<PathBuf>) -> bool {
    path.is_some_and(|p| fs::symlink_metadata(p).is_ok())
}

fn armed(site: &Site) -> bool {
    site.path("armed").is_some_and(|a| a.is_file())
}

/// Whether `session` owns the shift: Cursor's CLI worker once one has run, otherwise the
/// conversation the session record names. Helpers never pass.
#[must_use]
pub fn owner_ok(site: &Site, session: &str) -> bool {
    if session.is_empty() {
        return false;
    }
    let worker = cursor_worker_id(site);
    if !worker.is_empty() {
        if session == worker {
            return true;
        }
        if crate::host_adapter::cursor_worker_ran(site) {
            return false;
        }
    }
    let record = session_line(site, 1);
    !record.is_empty() && session == record
}

/// Seconds between two activity events of one session.
const ACTIVITY_EVERY: i64 = 60;

/// Write the liveness pulse, `epoch session`, while the shift is armed, has open boxes and this
/// session owns it.
///
/// # Errors
/// The pulse file could not be written.
pub fn emit(site: &Site, session: &str) -> std::io::Result<()> {
    if session.is_empty() || !armed(site) {
        return Ok(());
    }
    let (Some(punch_file), Some(ended), Some(pulse)) = (
        site.path("punch-list"),
        site.path("ended"),
        site.path("pulse"),
    ) else {
        return Ok(());
    };
    if !punch_file.is_file() || is_plain_file(&ended) {
        return Ok(());
    }
    // A failed count is not zero: the session is alive either way.
    if crate::punch_file::count(&punch_file, ' ').unwrap_or(1) == 0 || !owner_ok(site, session) {
        return Ok(());
    }
    if fs::symlink_metadata(&pulse).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(&pulse)?;
    }
    let now = epoch_now();
    // One activity event a minute per session is enough to tell work from a pause.
    let previous = fs::read_to_string(&pulse).ok().and_then(|t| {
        let mut w = t.split_whitespace();
        let at: i64 = w.next()?.parse().ok()?;
        (w.next() == Some(session)).then_some(at)
    });
    if previous.is_none_or(|at| now - at >= ACTIVITY_EVERY) {
        let item = crate::usage::active(site).unwrap_or_default();
        crate::events::record(
            site,
            &crate::events::writer(&format!("session-{session}")),
            crate::events::note(
                nightshift_domain::events::Kind::Activity,
                session,
                &item,
                "",
            ),
        );
    }
    fs::write(&pulse, format!("{now} {session}\n"))
}

/// Whether the owner wants usage measured for this session's reading: armed, no stop-work order,
/// this session owns the shift, receipts on and usage not off.
#[must_use]
pub fn usage_wanted(site: &Site, session: &str) -> bool {
    armed(site)
        && !exists(site.path("stop"))
        && owner_ok(site, session)
        && receipts_enabled(site)
        && receipts(site, "usage") != "off"
}

/// Mark every item ticked since the last mark, at this moment, and follow the item being worked,
/// under the site lock. A pulse that cannot take the lock leaves the marks to its holder; the gate
/// catches up on its next stop.
///
/// # Errors
/// A mark, pause or switch could not be written.
pub fn marks(site: &Site, session: &str, transcript: Option<&Path>) -> std::io::Result<()> {
    if !site.state().root().is_dir()
        || !armed(site)
        || !owner_ok(site, session)
        || !receipts_enabled(site)
    {
        return Ok(());
    }
    let Some(punch_file) = site.path("punch-list").filter(|p| p.is_file()) else {
        return Ok(());
    };
    if crate::punch_file::count(&punch_file, 'x').is_none() {
        return Ok(());
    }
    let Some(lock_path) = site.path("lock") else {
        return Ok(());
    };
    let Some(_held) = PidLock::acquire(&lock_path, LOCK_TRIES) else {
        return Ok(());
    };
    if exists(site.path("stop")) {
        return Ok(());
    }
    // A pause stays open until the next tool call after work resumes.
    if usage::dir(site).is_some_and(|d| d.join("pause-open").is_file()) {
        usage::resume(site, None)?;
    }
    let transcripts: Vec<&Path> = transcript.into_iter().collect();
    gate_usage::sync(site, &transcripts)?;
    gate_usage::switch(site, &active::item(site).unwrap_or_default());
    Ok(())
}

/// The owner's messages this session has not been shown, from the messages file's unseen bytes:
/// each owner block with its heading, a blank line between them. Marks them seen.
fn message_unseen(site: &Site) -> String {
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
        } else if line.starts_with(MESSAGE_WORKER) {
            owner = false;
        } else if owner {
            out.push(line);
        }
    }
    mark_seen(&seen, length);
    out.join("\n").trim_end_matches('\n').to_owned()
}

fn mark_seen(seen: &Path, size: usize) {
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
fn message_notice(site: &Site) -> String {
    let text = message_unseen(site);
    let Some(file) = site.path("messages") else {
        return String::new();
    };
    if text.is_empty() {
        return String::new();
    }
    format!(
        "The owner sent this shift a message in {}:\n\n{text}\n\nAnswer each one once, by appending a \"{MESSAGE_WORKER}<time>\" block with your answer to that file (skip a message you already answered there), then carry on with the item.",
        file.display()
    )
}

/// The notice for each parking-lot entry that waited for the owner's reply for the whole wait,
/// once per entry, under the site lock. Nothing while not armed, under a stop-work order, with
/// askOwner off, or in a helper run, which shares its parent's parking lot.
fn ask_owner_notice(site: &Site) -> String {
    if !armed(site) || exists(site.path("stop")) {
        return String::new();
    }
    if let Some(run) = site.selected_run() {
        if site.layout().helper_field(&run, "parent").is_some() {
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

fn ask_owner_tick(seen: &Path, lot: &Path, wait: u64) -> String {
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
fn question_rows(questions: &[String], before: &str, wait: u64) -> (String, Vec<String>) {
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
fn waiting_questions(lot: &Path) -> Vec<String> {
    if !is_plain_file(lot) {
        return Vec::new();
    }
    fs::read_to_string(lot)
        .map_or_default(|t| inbox::read(&t).waiting(REVIEW_DISPOSITIONS, ASK_OWNER_WAITING))
}

/// When question `q` was first seen waiting and whether the owner was told of it, from the
/// record `before`; a question new to it waits from `now`. The flag is set when its wait of
/// `wait_seconds` runs out on this tick, which tells it.
fn question_state(before: &str, q: &str, now: i64, wait_seconds: i64) -> (String, String, bool) {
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
fn write_seen(seen: &Path, rows: &str) -> bool {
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

/// Whether the contract, outside HTML comments, names helpers.
fn contract_allows_helpers(text: &str) -> bool {
    let mut comment = false;
    for line in punch::contract_lines(text) {
        if line.contains("<!--") {
            comment = true;
        }
        if !comment && line.to_lowercase().contains("helper") {
            return true;
        }
        if line.contains("-->") {
            comment = false;
        }
    }
    false
}

/// The reminder an item gets at its start when its text says it comes after other items: that
/// line, quoted, and which of those items are still open. Nothing for an item with no such line.
fn item_order_notice(text: &str, label: &str) -> String {
    let open: Vec<u64> = punch::items(text)
        .into_iter()
        .filter(|i| i.state == ItemState::Open)
        .filter_map(|i| {
            let digits: String = i.label.chars().take_while(char::is_ascii_digit).collect();
            (!digits.is_empty() && i.label[digits.len()..].starts_with('.'))
                .then(|| digits.parse().ok())
                .flatten()
        })
        .collect();
    let Some(block) = punch::item_text(text, Some(label)) else {
        return String::new();
    };
    let Some((nums, quote)) = block.lines().find_map(|line| {
        nightshift_domain::item_order::on_line(line).map(|nums| {
            let quote = line.trim_start_matches([' ', '\t']);
            let quote = quote.strip_prefix("- ").unwrap_or(quote);
            (nums, quote.trim_end_matches([' ', '\t']).to_owned())
        })
    }) else {
        return String::new();
    };
    let still: Vec<u64> = nums.iter().copied().filter(|n| open.contains(n)).collect();
    let quote = if quote.chars().count() > 200 {
        format!("{}...", quote.chars().take(197).collect::<String>())
    } else {
        quote
    };
    let state = match still.as_slice() {
        [] if nums.len() == 1 => "it is ticked".to_owned(),
        [] => "all of them are ticked".to_owned(),
        [one] => format!("item {one} is still open"),
        many => {
            let last = many.len() - 1;
            let head: Vec<String> = many[..last].iter().map(u64::to_string).collect();
            format!(
                "items {} and {} are still open",
                head.join(", "),
                many[last]
            )
        }
    };
    format!("order: this item says \"{quote}\" — {state}.")
}

fn strip_dot(s: &mut String) {
    if s.ends_with('.') {
        s.pop();
    }
}

/// The value of an item's `- <field>: <value>` bullet, one indented under its title line.
fn bullet<'a>(block: &'a str, field: &str) -> Option<&'a str> {
    block.lines().skip(1).find_map(|line| {
        let rest = line.trim_start_matches([' ', '\t']);
        if line.len() == rest.len() {
            return None;
        }
        let after = rest.strip_prefix('-')?;
        if !after.starts_with([' ', '\t']) {
            return None;
        }
        after
            .trim_start()
            .strip_prefix(field)?
            .strip_prefix(':')
            .map(str::trim)
    })
}

/// The file of the entry `key` of the catalog `name` this site reads; `None` when it holds none.
fn entry_file(site: &Site, name: &str, key: &str) -> Option<String> {
    let root = crate::plugin::root()?;
    crate::catalog::survey(&root, Some(site), name)
        .tree
        .entries
        .into_iter()
        .find(|entry| entry.key == key)
        .map(|entry| entry.file.to_string_lossy().into_owned())
}

/// The approach clause on an item-start notice: the sections to write, or the template to follow
/// (the item's own `- Receipt: <key>` entry of the receipts catalog, else the owner's), and where
/// large evidence goes when the item or the shift asks for evidence.
fn receipt_sections(site: &Site, label: &str) -> String {
    let base = receipt_paths::base(site, label, None);
    let folder_for = || format!("{}/{base}/", site.name("receipts"));
    let block = punch::item_text(&crate::punch_file::text(site), Some(label));
    let asked = block
        .as_deref()
        .and_then(|b| bullet(b, "Evidence"))
        .is_some();
    let mut shift_default = String::new();
    let folder = if asked {
        folder_for()
    } else {
        shift_default = receipts(site, "evidence.default");
        if shift_default.is_empty() {
            String::new()
        } else {
            folder_for()
        }
    };
    let named = block
        .as_deref()
        .and_then(|b| bullet(b, "Receipt"))
        .filter(|key| !key.is_empty());
    let mut out = String::new();
    let (template, whose) = match named.map(|key| (key, entry_file(site, "receipts", key))) {
        Some((_, Some(file))) => (file, "the item's receipt template"),
        Some((key, None)) => {
            nightshift_domain::put!(
                out,
                "the item names the receipt template {key}, which the receipts catalog does not hold, so "
            );
            (receipts(site, "templatePath"), "the owner's template")
        }
        None => (receipts(site, "templatePath"), "the owner's template"),
    };
    if template.is_empty() {
        if folder.is_empty() {
            out.push_str("sections: What was delivered · Why · Tried and rejected · Verification · Not verified · Check it yourself · Outputs · Parked decisions and snags.");
            return out;
        }
        out.push_str("sections: What was delivered · Why · Tried and rejected · Verification · Not verified · Evidence · Check it yourself · Outputs · Parked decisions and snags");
    } else {
        nightshift_domain::put!(out, "follow {whose} at {template}");
        if folder.is_empty() {
            return out;
        }
        out.push_str(", linking the evidence wherever that template puts it");
    }
    if !shift_default.is_empty() {
        nightshift_domain::put!(
            out,
            "; the shift asks every item for this evidence: {shift_default}"
        );
    }
    nightshift_domain::put!(
        out,
        "; short evidence inline, large files in {folder} linked relatively, and evidence that could not be produced written as `unavailable — <reason>`."
    );
    out
}

/// What an attempt or a judge of an item's several attempts is told in place of the receipt
/// notice: the item's receipt is the coordinator's, so an attempt writes its own account and a
/// judge records a verdict. `None` for every other run.
fn lane_line(site: &Site, label: &str) -> Option<String> {
    use nightshift_domain::run_records::HelperRole;
    let (role, _, item) = crate::attempts::role_of(site)?;
    match role {
        HelperRole::Attempt(lane) => {
            let base = receipt_paths::base(site, label, None);
            Some(format!(
                "attempts: you are attempt {lane} at item {label}. The item's receipt is the coordinator's: do not write it. Write your own account (what you built, the checks you ran with their results, what you did not verify) in {}/{base}/{}, commit your work on this branch, never tick the item, then stop.",
                site.name("receipts"),
                crate::attempts::account_name(lane)
            ))
        }
        HelperRole::Judge(lane) => Some(format!(
            "attempts: you are judge {lane} of the attempts at item {label}. Change no file of the work and write no receipt. List the attempts with `ns attempts show --item {item}`, compare them against the item's criteria, checks and evidence, and record your verdict with `ns attempts judge --item {item} --recommend --take <attempt> --by \"judge {lane}\" --why \"<reasons>\"`, then stop."
        )),
        HelperRole::Helper | HelperRole::Review => None,
    }
}

/// What the coordinator is told about an item set for several attempts.
fn attempts_notice(text: &str, label: &str) -> Option<String> {
    let plan = nightshift_domain::attempts::of_label(text, label)?;
    let id = punch::items(text)
        .into_iter()
        .find(|i| i.label == label)
        .map(|i| i.id)
        .filter(|id| !id.is_empty())?;
    Some(format!(
        "this item is set for {} attempts, {}, judged by {}: do not work it yourself; start them with `ns attempts start --item {id}`, carry on with other items while they work, and follow Several attempts in the Helpers section of the nightshift skill for the verdict, the merge and the tick",
        plan.count,
        plan.pace.words(),
        plan.judge.words()
    ))
}

/// The notice for an item that has just started.
fn start_line(site: &Site, label: &str) -> String {
    if let Some(line) = lane_line(site, label) {
        return line;
    }
    let text = crate::punch_file::text(site);
    let mut sections = receipt_sections(site, label);
    let diagram = architecture::notice(site);
    if !diagram.is_empty() {
        strip_dot(&mut sections);
        nightshift_domain::put!(sections, "; {diagram}.");
    }
    if receipts(site, "templatePath").is_empty() {
        strip_dot(&mut sections);
        nightshift_domain::put!(
            sections,
            "; if this item changes a database, write database.md in its receipt folder under {} and add a Database changes section after Verification, as the database-changes guide of the nightshift skill says; Nightshift draws the diagrams from that file.",
            site.name("receipts")
        );
    }
    let helper_run = site
        .selected_run()
        .is_some_and(|run| site.layout().helper_field(&run, "parent").is_some());
    if contract_allows_helpers(&text) && !helper_run {
        strip_dot(&mut sections);
        sections.push_str("; the contract allows helpers: before you start it, hand any open item that touches other files and needs nothing from this one to a helper with `ns start-helper --item <id> --host <host>`, then merge, gate and tick it as the Helpers section of the nightshift skill says.");
    }
    let criteria = nightshift_domain::done_criteria::of_label(&text, label).len();
    if criteria > 0 {
        strip_dot(&mut sections);
        nightshift_domain::put!(
            sections,
            "; this item lists {criteria} done criteria: answer each by its number in a Done criteria section placed first in the receipt, as met, not met or not checked, with the check or evidence that shows it."
        );
    }
    let order = item_order_notice(&text, label);
    if !order.is_empty() {
        strip_dot(&mut sections);
        nightshift_domain::put!(sections, "; {order}");
    }
    if let Some(attempts) = attempts_notice(&text, label).filter(|_| !helper_run) {
        strip_dot(&mut sections);
        nightshift_domain::put!(sections, "; {attempts}.");
    }
    format!(
        "receipts: item {label} started — open {}/{}.md with one paragraph on the approach; {sections}",
        site.name("receipts"),
        receipt_paths::base(site, label, None)
    )
}

fn tick_line(site: &Site, label: &str) -> String {
    format!(
        "receipts: item {label} is ticked — write its closing paragraph in {}/{}.md now, before starting the next item.",
        site.name("receipts"),
        receipt_paths::base(site, label, None)
    )
}

fn cadence_line(site: &Site, label: &str) -> String {
    format!(
        "receipts: progress update due for {label} — refresh the progress paragraph in {}/{}.md: where it stands, what is left.",
        site.name("receipts"),
        receipt_paths::base(site, label, None)
    )
}

/// A short stable digest of a receipt file, or `None` when it is not a plain file.
fn receipt_hash(receipt: &Path) -> Option<String> {
    if !is_plain_file(receipt) {
        return None;
    }
    let bytes = fs::read(receipt).ok()?;
    Some(punch::digest_bytes(&bytes).chars().take(16).collect())
}

/// Where the current cadence window started, `(epoch, total fields)`: the later of the item's
/// start mark and the last time its receipt changed, so a progress update restarts the window and
/// nothing else does.
fn cadence_window(site: &Site, receipt: &Path) -> Option<(i64, String)> {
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
fn stamp_hash(stamp: &Path) -> String {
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
fn restart_window(site: &Site, stamp: &Path, hash: &str) {
    let now_total = usage::total(site).unwrap_or_default();
    if let Err(e) = fs::write(stamp, format!("{}\t{hash}\t{now_total}\n", epoch_now())) {
        eprintln!("nightshift: {} was not written: {e}", stamp.display());
    }
    for p in ["receipt-due", "report-due"]
        .into_iter()
        .filter_map(|key| site.path(key))
        .filter(|p| fs::symlink_metadata(p).is_ok())
    {
        if let Err(e) = fs::remove_file(&p) {
            eprintln!("nightshift: {} was not removed: {e}", p.display());
        }
    }
}

/// The start and total fields the window stamp at `stamp` records.
fn window_stamp(stamp: &Path) -> Option<(i64, String)> {
    if !is_plain_file(stamp) {
        return None;
    }
    let line = fs::read_to_string(stamp).unwrap_or_default();
    let cells: Vec<&str> = line.lines().next().unwrap_or("").split('\t').collect();
    let at = cells.first().and_then(|e| e.parse::<i64>().ok())?;
    Some((at, cells.get(2).copied().unwrap_or("").to_owned()))
}

fn whole_setting(site: &Site, key: &str, default: i64) -> i64 {
    let v = receipts(site, key);
    if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) {
        v.parse().unwrap_or(default)
    } else {
        default
    }
}

fn countable(f: &str) -> i64 {
    let n = |k: &str| {
        fields::field(f, k)
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0)
    };
    n("input") + n("output")
}

/// Whether the owner's cadence says a progress update is due for `label`.
fn progress_due(site: &Site, label: &str) -> bool {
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
fn report_due(site: &Site) -> Option<String> {
    if !armed(site) || !receipts_enabled(site) {
        return None;
    }
    let label = active::item(site).filter(|l| !l.is_empty())?;
    let receipt = receipt_paths::path(site, &label, None);
    if !receipt.is_file()
        && !helpers::held_items(site, &site.selected_run().unwrap_or_default()).is_empty()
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
            if marker.is_file() {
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

fn previous_get(dir: &Path, key: &str) -> Option<String> {
    let file = dir.join("previous-pulse");
    if !is_plain_file(&file) {
        return None;
    }
    fs::read_to_string(file)
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{key}\t")).map(str::to_owned))
}

/// The start, tick and cadence lines for this pulse, each once for a change. Records what this
/// pulse saw for the next one.
fn receipts_notice(site: &Site) -> Option<String> {
    if !armed(site) || !receipts_enabled(site) {
        return None;
    }
    let dir = site.path("usage")?;
    let prev_active = previous_get(&dir, "active").unwrap_or_default();
    let prev_ticked: usize = previous_get(&dir, "ticked")
        .filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|t| t.parse().ok())
        .unwrap_or(0);
    let active = active::item(site).unwrap_or_default();
    let ticked = site
        .path("punch-list")
        .and_then(|p| crate::punch_file::count(&p, 'x'))
        .unwrap_or(0);
    let labels_file = dir.join("previous-ticked");
    let now_file = dir.join(".ticked-now");
    best(fs::create_dir_all(&dir), &dir);
    let now_labels: Vec<String> = punch::items(&crate::punch_file::text(site))
        .into_iter()
        .filter(|i| i.state == ItemState::Ticked)
        .map(|i| i.label)
        .collect();
    let now_text: String = now_labels.iter().fold(String::new(), |mut a, l| {
        a.push_str(l);
        a.push('\n');
        a
    });
    best(fs::write(&now_file, &now_text), &now_file);
    let mut lines: Vec<String> = Vec::new();
    if ticked > prev_ticked {
        lines.extend(new_tick_lines(site, &labels_file, &now_labels));
    }
    if !active.is_empty() && active != prev_active {
        lines.push(started_line(site, &active));
    }
    // An attempt and a judge keep no receipt of their own to report progress in.
    let lane = crate::attempts::role_of(site).is_some_and(|(role, _, _)| role.lane().is_some());
    if let Some(due) = report_due(site).filter(|_| !lane) {
        lines.push(due);
    }
    remember_pulse(&dir, (&active, ticked), &now_file, &labels_file);
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// A tick line for each ticked label that the last pulse's list at `labels_file` did not hold.
fn new_tick_lines(site: &Site, labels_file: &Path, now_labels: &[String]) -> Vec<String> {
    let before = if is_plain_file(labels_file) {
        fs::read_to_string(labels_file).unwrap_or_default()
    } else {
        String::new()
    };
    now_labels
        .iter()
        .filter(|l| !l.is_empty() && !before.lines().any(|b| b == l.as_str()))
        .map(|label| tick_line(site, label))
        .collect()
}

/// The start line for the item now `active`, its receipt label tracked first: an item carried
/// from an earlier shift may have been renumbered or retitled since.
fn started_line(site: &Site, active: &str) -> String {
    if let Err(e) =
        receipt_files::track_label(&receipt_paths::path(site, active, None), active, &today())
    {
        eprintln!("nightshift: the receipt label was not tracked: {e}");
    }
    // The shift log records the start, so the run's timeline shows the item in hand while it is
    // worked, not only once its session is counted.
    if let Some(number) = active
        .split_once('.')
        .map(|(n, _)| n)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        if let Err(e) = shift_log::append(site, &format!("item {number} started")) {
            eprintln!("nightshift: the shift log did not take item {number}'s start: {e}");
        }
    }
    start_line(site, active)
}

/// What this pulse saw, kept in `dir` for the next one: the active item and ticked count, and
/// the ticked labels at `now_file` moved to `labels_file`.
fn remember_pulse(
    dir: &Path,
    (active, ticked): (&str, usize),
    now_file: &Path,
    labels_file: &Path,
) {
    if !dir.is_symlink() && fs::create_dir_all(dir).is_ok() {
        let previous = dir.join("previous-pulse");
        if previous.is_symlink() {
            best(fs::remove_file(&previous), &previous);
        }
        best(
            fs::write(&previous, format!("active\t{active}\nticked\t{ticked}\n")),
            &previous,
        );
    }
    if labels_file.is_symlink() {
        best(fs::remove_file(labels_file), labels_file);
    }
    if dir.is_dir() && !dir.is_symlink() {
        best(fs::rename(now_file, labels_file), labels_file);
    }
}

/// Seconds and tokens an item has spent: its receipt's finished sessions, plus the running span
/// while it is the item being worked, less any pause inside it. `None` for a counter the owner
/// turned off.
fn budget_spent(site: &Site, label: &str) -> (Option<i64>, Option<i64>) {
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

fn budget_words(secs: Option<i64>, toks: Option<i64>) -> String {
    let mut out = secs.map_or_default(|s| duration(&s.to_string()));
    if let Some(t) = toks {
        if !out.is_empty() {
            out.push_str(" / ");
        }
        nightshift_domain::put!(out, "{} tokens", scale(&t.to_string()));
    }
    out
}

fn limit_words(l: budget::Limit) -> String {
    budget_words(
        l.seconds.and_then(|s| i64::try_from(s).ok()),
        l.tokens.and_then(|t| i64::try_from(t).ok()),
    )
}

fn over(spent: Option<i64>, limit: Option<u64>) -> bool {
    match (spent, limit.and_then(|l| i64::try_from(l).ok())) {
        (Some(s), Some(l)) => s >= l,
        _ => false,
    }
}

/// When the item being worked has just spent a limit: record it once, journal it, and the notice
/// for the agent.
fn budget_check(site: &Site) -> Option<String> {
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
        format!("budget: {label} has reached its soft budget ({limit}; spent {words}). Start finishing it now: complete the change in hand, run its Verify, write the receipt and tick it.")
    } else {
        format!("budget: {label} has reached its hard budget ({limit}; spent {words}). From the next tool call only wrap-up is allowed: commit the work in progress (git add, then git commit -m \"wip: ...\"), write the item's receipt, then close {label} as stopped: change its box to `- [-]` and add a `Stopped:` sub-bullet naming the limit, what was spent and the commit. Never tick it. Then move to the next item.")
    })
}

/// Every notice for the session that owns the shift: messages, unanswered phone questions, the
/// receipt lines, then a budget just spent.
fn notices(site: &Site) -> String {
    let receipts_part = receipts_notice(site).unwrap_or_default();
    let budget_part = budget_check(site).unwrap_or_default();
    let messages = message_notice(site);
    let ask = ask_owner_notice(site);
    // A question or a request on a receipt, of this run or an earlier one, reaches the shift.
    let comments = if armed(site) && !exists(site.path("stop")) {
        crate::reviews::notice(site)
    } else {
        String::new()
    };
    // A person's choice among an item's attempts reaches the shift that merges it.
    let verdicts = if armed(site) && !exists(site.path("stop")) {
        crate::attempts::notice(site)
    } else {
        String::new()
    };
    [
        messages,
        ask,
        comments,
        verdicts,
        receipts_part,
        budget_part,
    ]
    .into_iter()
    .filter(|p| !p.is_empty())
    .collect::<Vec<_>>()
    .join("\n")
}

/// The notice for a stop-work order standing on a shift that has not ended, for the session that
/// owns the shift or a worker holding its lease. Nothing for anyone else.
fn stop_notice(site: &Site, session: &str, host: &str) -> String {
    let (Some(stop), Some(ended)) = (site.path("stop"), site.path("ended")) else {
        return String::new();
    };
    if !is_plain_file(&stop) || is_plain_file(&ended) {
        return String::new();
    }
    let nonce = std::env::var("NIGHTSHIFT_LEASE_NONCE").unwrap_or_default();
    let generation = std::env::var("NIGHTSHIFT_LEASE_GENERATION").unwrap_or_default();
    let worker = !nonce.is_empty()
        && !generation.is_empty()
        && lease::load(site).is_some_and(|l| {
            l.host == host && l.generation.to_string() == generation && l.nonce == nonce
        });
    if !owner_ok(site, session) && !worker {
        return String::new();
    }
    "A stop-work order is in place for this shift. Start nothing new: commit the work in hand as a wip: commit (in artifact mode, mark the item's receipt in progress), add one handover line to the shift log, and end your turn.".into()
}

/// What this pulse tells this session: a standing stop-work order first, then, for the session
/// that owns the shift, every other notice.
#[must_use]
pub fn notices_for(site: &Site, session: &str, host: &str) -> String {
    let stop = stop_notice(site, session, host);
    let rest = if owner_ok(site, session) {
        notices(site)
    } else {
        String::new()
    };
    match (stop.is_empty(), rest.is_empty()) {
        (false, false) => format!("{stop}\n{rest}"),
        _ => format!("{stop}{rest}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "# P\n\n## Items\n\n- [ ] **1. One.**\n- [x] **2. Two.**\n- [ ] **3. Three.**\n  - After items 1 to 2.\n- [ ] **4. Four.**\n  - after items 1, 2 and 3\n";

    #[test]
    fn an_item_names_its_receipt_template_in_a_bullet_of_its_own() {
        let block =
            "- [ ] **2. Tidy the logs.**\n  - Receipt: release/notes\n  - Evidence: before.png";
        assert_eq!(bullet(block, "Receipt"), Some("release/notes"));
        assert_eq!(
            bullet("- [ ] **2. Tidy.**\n  - Evidence: a.png", "Receipt"),
            None
        );
        assert_eq!(
            bullet("- [ ] **Receipt: in the title, not a bullet.**", "Receipt"),
            None
        );
    }

    #[test]
    fn the_order_notice_names_the_items_still_open() {
        assert_eq!(
            item_order_notice(LIST, "3. Three."),
            "order: this item says \"After items 1 to 2.\" — item 1 is still open."
        );
        assert_eq!(
            item_order_notice(LIST, "4. Four."),
            "order: this item says \"after items 1, 2 and 3\" — items 1 and 3 are still open."
        );
        assert_eq!(item_order_notice(LIST, "1. One."), "");
    }

    #[test]
    fn an_item_set_for_several_attempts_is_named_with_the_command_that_starts_them() {
        let list = "## Items\n\n- [ ] **1. Speed up.** <!-- id: aa11 -->\n  - Attempts: 3, one after the other\n  - Judge: person\n- [ ] **2. Tidy.** <!-- id: bb22 -->\n";
        let said = attempts_notice(list, "1. Speed up.").expect("the item is set");
        assert!(
            said.starts_with("this item is set for 3 attempts, one after the other, judged by person: do not work it yourself; start them with `ns attempts start --item aa11`"),
            "{said}"
        );
        assert_eq!(attempts_notice(list, "2. Tidy."), None);
    }

    #[test]
    fn helpers_named_in_a_comment_do_not_count() {
        assert!(contract_allows_helpers(
            "# P\n\nUse one helper.\n\n## Items\n"
        ));
        assert!(!contract_allows_helpers(
            "# P\n\n<!-- a helper\nline -->\n\n## Items\n"
        ));
    }
}
