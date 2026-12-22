//! The plan room: open while the owner designs work with the model, closed by the owner alone.
//! Entering it lists what the owner resumes from: the plan record, open decision threads, the plans
//! waiting their turn and what waits for review.

use std::fs;
use std::io;

use nightshift_domain::inbox;
use nightshift_domain::punch::{item_lines, shift_name};

use crate::shift_page::{parking_entries, REVIEW_DISPOSITIONS};
use crate::site::Site;
use crate::state_dir::{is_plain_file, is_plain_folder};

/// The dispositions that close a plan-record or decision-thread entry.
pub const RECORD_CLOSED: &str = "captured|dropped";

/// Whether the room is open.
#[must_use]
pub fn is_open(site: &Site) -> bool {
    site.path("plan-room").is_some_and(|p| is_plain_file(&p))
}

/// The conversation the room is bound to; empty while it waits for its probe.
#[must_use]
pub fn bound(site: &Site) -> String {
    site.path("plan-room")
        .filter(|p| is_plain_file(p))
        .and_then(|p| crate::records::first_line(&p))
        .unwrap_or_default()
        .replace('\r', "")
}

/// The words `ns plan-enter` prints about the open room while no conversation holds it. They name
/// this opening, so a hook that finds them in a command's answer knows the command entered it.
#[must_use]
pub fn opening(site: &Site) -> String {
    let since = site
        .path("plan-room")
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| t.lines().nth(2).map(|l| l.trim_end().to_owned()))
        .unwrap_or_default();
    format!("open since {since}")
}

/// Open the room for `host`, unbound. An open room is left as it is.
///
/// # Errors
/// The marker is a link or could not be written.
pub fn enter(site: &Site, host: &str) -> io::Result<()> {
    if is_open(site) {
        return Ok(());
    }
    let file = site
        .path("plan-room")
        .ok_or_else(|| io::Error::other("this layout keeps no plan room"))?;
    if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::other(format!("{} is a link", file.display())));
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&file, format!("\n{host}\n{}\n", crate::clock::epoch_now()))
}

/// Close the room, logging who closed it and how. Planning is over, so each waiting plan's folder
/// takes the name its title gives, keeping its identity; the renames are returned as
/// `<old> -> <new>`, and a rename that could not be made keeps its folder and is returned with why.
///
/// # Errors
/// The room is not open, or its marker could not be removed.
pub fn leave(site: &Site, how: &str) -> io::Result<Vec<String>> {
    if !is_open(site) {
        return Err(io::Error::other("the plan room is not open"));
    }
    let bound = bound(site);
    let file = site.path("plan-room").unwrap_or_default();
    fs::remove_file(&file)?;
    let tail = if bound.is_empty() {
        String::new()
    } else {
        format!(" (conversation {bound})")
    };
    crate::shift_log::append(site, &format!("plan room closed by the owner: {how}{tail}"))?;
    let (mut renamed, mut moves) = (Vec::new(), Vec::new());
    for w in crate::plans::waiting(site) {
        match crate::plans::follow_title(site, &w) {
            Ok(now) if now.key != w.key => {
                moves.push((w.folder(site), now.folder(site)));
                renamed.push(format!("{} -> {}", w.key, now.key));
            }
            Ok(_) => {}
            Err(e) => renamed.push(format!("{} kept its name: {e}", w.key)),
        }
    }
    if !moves.is_empty() {
        if let Err(e) = crate::trail::refresh(site, &moves) {
            renamed.push(format!(
                "links to the renamed plans still name their old folders until ns pages runs: {e}"
            ));
        }
    }
    Ok(renamed)
}

/// Where a plan written in the room goes, as a message names it: the plans folder, one folder a
/// plan, or the staging folder of an earlier layout.
#[must_use]
pub fn place_name(site: &Site) -> String {
    if crate::plans::root(site).is_some() {
        if let Some(rel) = site.layout().relative("plans", "") {
            return format!(".nightshift/{rel}/");
        }
    }
    match site.layout().relative("staging", "") {
        Some(rel) => format!(".nightshift/{rel}/"),
        None => site.name("drafting-table"),
    }
}

/// The first line of each entry in a plain file that none of `dispositions` closes.
fn open_entries(path: Option<std::path::PathBuf>, dispositions: &str) -> Vec<String> {
    path.filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .map_or_default(|t| {
            inbox::read(&t)
                .open(dispositions)
                .into_iter()
                .map(|(_, first)| first.replace('\r', ""))
                .collect()
        })
}

/// The plans whose discussion is still open: each waiting plan's own discussion, as
/// `<plan> · <entry>`, then the open entries an earlier layout's notebook still holds.
#[must_use]
pub fn record_open(site: &Site) -> Vec<String> {
    let mut out: Vec<String> = crate::plans::waiting(site)
        .into_iter()
        .flat_map(|w| {
            let file = crate::plans::path_in(site, "plan-discussion", &w.key);
            open_entries(file, RECORD_CLOSED)
                .into_iter()
                .map(move |e| format!("{} · {e}", w.key))
        })
        .collect();
    out.extend(open_entries(site.path("plan-record"), RECORD_CLOSED));
    out
}

/// The open entries of every decision thread, each as `<file> · <entry>`: each waiting plan's
/// own threads, named `<plan>/decisions/<file>`, then those an earlier layout kept in staging.
#[must_use]
pub fn threads_open(site: &Site) -> Vec<String> {
    let mut out = Vec::new();
    for w in crate::plans::waiting(site) {
        if let Some(dir) = crate::plans::path_in(site, "plan-threads", &w.key) {
            for line in threads_in(&dir) {
                out.push(format!("{}/decisions/{line}", w.key));
            }
        }
    }
    if let Some(dir) = site.path("decisions") {
        out.extend(threads_in(&dir));
    }
    out
}

/// The open entries of the decision threads in `dir`, each as `<file> · <entry>`.
fn threads_in(dir: &std::path::Path) -> Vec<String> {
    if !is_plain_folder(dir) {
        return Vec::new();
    }
    let mut names: Vec<String> = fs::read_dir(dir).map_or_default(|e| {
        e.filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| {
                !n.starts_with('.')
                    && std::path::Path::new(n)
                        .extension()
                        .is_some_and(|e| e == "md")
            })
            .collect()
    });
    names.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    names
        .into_iter()
        .flat_map(|n| {
            open_entries(Some(dir.join(&n)), RECORD_CLOSED)
                .into_iter()
                .map(move |e| format!("{n} · {e}"))
        })
        .collect()
}

/// How many boxes are open under `## Items` in a plan.
#[must_use]
pub fn open_count(text: &str) -> usize {
    let mut on = false;
    let mut n = 0;
    for line in text.lines() {
        if line
            .strip_prefix("## Items")
            .is_some_and(|t| t.chars().all(char::is_whitespace))
        {
            on = true;
            continue;
        }
        if line.starts_with("## ") {
            on = false;
        }
        if on && line.starts_with("- [ ]") {
            n += 1;
        }
    }
    n
}

/// Every plan waiting its turn: `(key, name, open items)`, in byte order.
#[must_use]
pub fn plans(site: &Site) -> Vec<(String, String, usize)> {
    let mut out: Vec<(String, String, usize)> = crate::plans::waiting(site)
        .into_iter()
        .map(|w| {
            let text = fs::read_to_string(w.list(site)).unwrap_or_default();
            let title = shift_name(&text);
            let title = if title.is_empty() {
                w.key.clone()
            } else {
                title
            };
            (w.key, title, open_count(&text))
        })
        .collect();
    out.sort_unstable_by(|a, b| {
        let line = |p: &(String, String, usize)| format!("{}\t{}\t{}", p.0, p.1, p.2);
        line(a).as_bytes().cmp(line(b).as_bytes())
    });
    out
}

/// What waits for the owner's review: the latest morning page, the receipts index, open parked
/// decisions and snags, and the open and stopped items of a list no shift is working.
#[must_use]
pub fn review(site: &Site) -> Vec<String> {
    let mut out = Vec::new();
    let receipts = crate::receipts::dir(site);
    if is_plain_folder(&receipts) {
        if let Some(name) = crate::receipts_index::morning_names(&receipts).pop() {
            out.push(format!("review morning {}/{name}", site.name("receipts")));
        }
    }
    if site
        .path("receipts-index")
        .is_some_and(|p| is_plain_file(&p))
    {
        out.push(format!("review receipts {}", site.name("receipts-index")));
    }
    for line in open_entries(parking_entries(site), REVIEW_DISPOSITIONS) {
        out.push(format!(
            "review parked {}",
            line.strip_prefix("- ").unwrap_or(&line)
        ));
    }
    for line in open_entries(site.path("snag-log"), REVIEW_DISPOSITIONS) {
        out.push(format!(
            "review snag {}",
            line.strip_prefix("- ").unwrap_or(&line)
        ));
    }
    let armed = site.path("armed").is_some_and(|p| p.is_file());
    let ended = site.path("ended").is_some_and(|p| is_plain_file(&p));
    if !armed || ended {
        let text = site
            .path("punch-list")
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_default();
        out.extend(
            item_lines(&text)
                .iter()
                .filter_map(|line| item_review(line)),
        );
    }
    if out.is_empty() {
        out.push("review none".to_owned());
    }
    out
}

/// A `review open` or `review stopped` line for an open or stopped item, its trailing comment
/// left out; `None` for any other item.
fn item_review(line: &str) -> Option<String> {
    let kind = if line.starts_with("- [ ]") {
        "open"
    } else if line.starts_with("- [-]") {
        "stopped"
    } else {
        return None;
    };
    let rest = line[5..].trim_start_matches(|c: char| c.is_whitespace());
    let rest = match (rest.find("<!--"), rest.rfind("-->")) {
        (Some(a), Some(b)) if b > a && rest[b + 3..].chars().all(char::is_whitespace) => {
            rest[..a].trim_end_matches(char::is_whitespace)
        }
        _ => rest,
    };
    Some(format!("review {kind} {rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_boxes_are_counted_under_items_only() {
        let plan = "# P\n\n- [ ] above\n## Items\n- [ ] one\n- [x] two\n  - [ ] sub\n- [ ] three\n## Notes\n- [ ] after\n";
        assert_eq!(open_count(plan), 2);
    }
}

/// Bind the open room to `session` of `host`, under the site lock; a room already bound answers
/// whether it is bound to this session.
#[must_use]
pub fn bind(site: &Site, session: &str, host: &str) -> bool {
    if session.is_empty() {
        return false;
    }
    let Some(lock) = site.path("lock") else {
        return false;
    };
    let Some(_held) = crate::lock::PidLock::acquire(&lock, 20) else {
        return false;
    };
    if !is_open(site) {
        return false;
    }
    let current = bound(site);
    if !current.is_empty() {
        return current == session;
    }
    let file = site.path("plan-room").unwrap_or_default();
    let third = fs::read_to_string(&file)
        .ok()
        .and_then(|t| t.lines().nth(2).map(|l| l.replace('\r', "")))
        .unwrap_or_default();
    crate::write::replace(&file, &format!("{session}\n{host}\n{third}\n")).is_ok()
}

/// Withdraw a room no conversation bound yet, because `session` is working the shift.
///
/// # Errors
/// The room is bound, or its marker could not be removed.
pub fn withdraw(site: &Site, session: &str) -> io::Result<()> {
    if !bound(site).is_empty() {
        return Err(io::Error::other("the plan room is bound"));
    }
    fs::remove_file(site.path("plan-room").unwrap_or_default())?;
    crate::shift_log::append(
        site,
        &format!("plan room not opened: conversation {session} is working the shift"),
    )
}

/// The room's own command list when the owner names none: nothing is committed or published
/// while planning.
pub const BLOCKED_COMMANDS_DEFAULT: &str = "git (commit|push|tag)";

/// Why a room list check could not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListError {
    /// The rules file cannot be read, or the list is not the shape it must be.
    Unreadable(String),
}

fn room_rules(site: &Site) -> Result<Option<crate::rules_loader::Rules>, ListError> {
    if !site.path("rules").is_some_and(|r| r.is_file()) {
        return Ok(None);
    }
    crate::rules_loader::load(
        site,
        crate::rules_loader::Strictness::Lenient,
        &crate::decisions::ParkNotice,
    )
    .map(Some)
    .map_err(|_| ListError::Unreadable("rules.json cannot be read".into()))
}

/// The entry of `planRoom.blockedTools` (a `*` glob) that names `tool`, if any.
///
/// # Errors
/// The rules cannot be read, or the list is not a list of tool names.
pub fn blocked_tool(site: &Site, tool: &str) -> Result<Option<String>, ListError> {
    let Some(rules) = room_rules(site)? else {
        return Ok(None);
    };
    let not_list =
        || ListError::Unreadable("planRoom.blockedTools is not a list of tool names".into());
    let Some(head) = rules
        .rows
        .iter()
        .find(|r| r.p1 == "planRoom" && r.p2 == "blockedTools" && r.p3.is_empty())
    else {
        return Ok(None);
    };
    if head.kind != nightshift_domain::rules::Kind::Array {
        return Err(not_list());
    }
    for r in rules
        .rows
        .iter()
        .filter(|r| r.p1 == "planRoom" && r.p2 == "blockedTools" && !r.p3.is_empty())
    {
        if r.kind != nightshift_domain::rules::Kind::String {
            return Err(not_list());
        }
        let entry = crate::rules_loader::json_text(&r.value);
        if entry.is_empty() {
            continue;
        }
        let pattern = format!("^{}$", regex::escape(&entry).replace("\\*", ".*"));
        if regex::Regex::new(&pattern).is_ok_and(|re| re.is_match(tool)) {
            return Ok(Some(entry));
        }
    }
    Ok(None)
}

/// The `planRoom.blockedCommands` pattern (or the room's default) when it matches `cmd`.
///
/// # Errors
/// The rules cannot be read, or the pattern is not one `grep -E` accepts.
pub fn blocked_command(site: &Site, cmd: &str) -> Result<Option<String>, ListError> {
    let mut pattern = BLOCKED_COMMANDS_DEFAULT.to_owned();
    if let Some(rules) = room_rules(site)? {
        if let Some(r) = rules
            .rows
            .iter()
            .find(|r| r.p1 == "planRoom" && r.p2 == "blockedCommands" && r.p3.is_empty())
        {
            if r.kind != nightshift_domain::rules::Kind::String {
                return Err(ListError::Unreadable(
                    "planRoom.blockedCommands is not a pattern".into(),
                ));
            }
            pattern = crate::rules_loader::json_text(&r.value);
        }
    }
    if pattern.is_empty() {
        return Ok(None);
    }
    let lines: Vec<String> = cmd.split('\n').map(str::to_owned).collect();
    match crate::elevation::matches(&pattern, &lines) {
        Some(hits) if hits.iter().any(|h| *h) => Ok(Some(pattern)),
        Some(_) => Ok(None),
        None => Err(ListError::Unreadable(
            "planRoom.blockedCommands is not a valid pattern".into(),
        )),
    }
}
