//! The plan room: open while the owner designs work with the model, closed by the owner alone. Each
//! planning conversation has a room of its own; the marker file keeps three lines for each, the
//! conversation, its host and when it opened, and is gone when no room is open.
//! Entering it lists what the owner resumes from: the plan record, open decision threads, the plans
//! waiting their turn and what waits for review.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::io;

use nightshift_domain::inbox;
use nightshift_domain::punch::{is_blank_box, item_lines, items_section, shift_name};
use nightshift_domain::put;

use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::shift::shift_page::{parking_entries, REVIEW_DISPOSITIONS};

/// The dispositions that close a plan-record or decision-thread entry.
pub const RECORD_CLOSED: &str = "captured|dropped";

/// One open room.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Room {
    /// The conversation it holds; empty until its opening is seen in one.
    conversation: String,
    host: String,
    since: String,
}

/// Whose rooms to close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose<'a> {
    /// The room of this conversation, or the one no conversation holds yet when it has none.
    Conversation(&'a str),
    /// Every open room, for an exit made outside any conversation.
    Everyone,
}

fn rooms(site: &Site) -> Vec<Room> {
    let text = site
        .path("plan-room")
        .filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines
        .chunks(3)
        .map(|room| {
            let line = |at: usize| room.get(at).map_or_default(|l| (*l).to_owned());
            Room {
                conversation: line(0),
                host: line(1),
                since: line(2),
            }
        })
        .collect()
}

/// Change the open rooms under the site lock; the marker goes with the last of them.
fn change<T>(site: &Site, with: impl FnOnce(&mut Vec<Room>) -> io::Result<T>) -> io::Result<T> {
    let file = site
        .path("plan-room")
        .ok_or_else(|| io::Error::other("this layout keeps no plan room"))?;
    if file.is_link() {
        return Err(io::Error::other(format!("{} is a link", file.display())));
    }
    let lock = site
        .path("lock")
        .ok_or_else(|| io::Error::other("this layout keeps no lock"))?;
    let _held = crate::system::lock::PidLock::acquire(&lock, 20)
        .ok_or_else(|| io::Error::other("the project's records are busy"))?;
    let before = rooms(site);
    let mut now = before.clone();
    let out = with(&mut now)?;
    if now == before {
        return Ok(out);
    }
    if now.is_empty() {
        fs::remove_file(&file)?;
        return Ok(out);
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut text = String::new();
    for r in &now {
        put!(text, "{}\n{}\n{}\n", r.conversation, r.host, r.since);
    }
    crate::system::write::replace(&file, &text)?;
    Ok(out)
}

/// Whether any room is open.
#[must_use]
pub fn is_open(site: &Site) -> bool {
    site.path("plan-room").is_some_and(|p| is_plain_file(&p))
}

/// Whether a room is open that no conversation holds yet.
#[must_use]
pub fn is_waiting(site: &Site) -> bool {
    rooms(site).iter().any(|r| r.conversation.is_empty())
}

/// The conversations that are in a room, in the order they entered.
#[must_use]
pub fn conversations(site: &Site) -> Vec<String> {
    rooms(site)
        .into_iter()
        .map(|r| r.conversation)
        .filter(|c| !c.is_empty())
        .collect()
}

/// Whether `session` is in a room of its own.
#[must_use]
pub fn holds(site: &Site, session: &str) -> bool {
    !session.is_empty() && rooms(site).iter().any(|r| r.conversation == session)
}

fn opened(room: &Room) -> String {
    open_since(&room.since)
}

fn open_since(when: &str) -> String {
    format!("open since {when}")
}

/// How the planning discussion of the plan `title` begins, before its first entry.
#[must_use]
pub fn discussion_of(title: &str) -> String {
    format!("# Discussion — {title}\n\n---\n\n")
}

/// The entry `topic` of a discussion, open from now on.
#[must_use]
pub fn open_entry(topic: &str) -> String {
    let now = crate::system::clock::local_now(crate::system::clock::Precision::Minute);
    format!("- **{topic}** · {}\n", open_since(&now))
}

/// Whether the discussion `text` has an entry nothing closed.
#[must_use]
pub fn discusses(text: &str) -> bool {
    !open_in(text, RECORD_CLOSED).is_empty()
}

/// The words `ns plan-enter` prints about the room that waits for its conversation. They name this
/// opening, so a hook that finds them in a command's answer knows the command entered it.
#[must_use]
pub fn opening(site: &Site) -> Option<String> {
    rooms(site)
        .iter()
        .find(|r| r.conversation.is_empty())
        .map(opened)
}

/// Whether `answer` holds the words of an opening of any room of the project.
#[must_use]
pub fn names_an_opening(site: &Site, answer: &str) -> bool {
    rooms(site).iter().any(|r| answer.contains(&opened(r)))
}

/// Open a room for `host` that waits for its conversation; whether it is new. One that waits
/// already is left as it is.
///
/// # Errors
/// The marker is a link or could not be written.
pub fn enter(site: &Site, host: &str) -> io::Result<bool> {
    change(site, |rooms| {
        let new = rooms.iter().all(|r| !r.conversation.is_empty());
        if new {
            rooms.push(Room {
                conversation: String::new(),
                host: host.to_owned(),
                since: crate::system::clock::epoch_now().to_string(),
            });
        }
        Ok(new)
    })
}

/// Close the rooms of `whose`, logging who closed them and how. Once no room is open, planning is
/// over, so each waiting plan's folder takes the name its title gives, keeping its identity; the
/// renames are returned as `<old> -> <new>`, and a rename that could not be made keeps its folder and
/// is returned with why.
///
/// # Errors
/// None of those rooms is open, or the marker could not be changed.
pub fn leave(site: &Site, whose: Whose<'_>, how: &str) -> io::Result<Vec<String>> {
    let closed = change(site, |rooms| {
        let goes = |r: &Room| match whose {
            Whose::Everyone => true,
            Whose::Conversation(session) if rooms.iter().any(|r| r.conversation == session) => {
                r.conversation == session
            }
            Whose::Conversation(_) => r.conversation.is_empty(),
        };
        let (closed, open): (Vec<Room>, Vec<Room>) = rooms.iter().cloned().partition(goes);
        *rooms = open;
        Ok(closed)
    })?;
    if closed.is_empty() {
        return Err(io::Error::other("the plan room is not open"));
    }
    for room in &closed {
        let tail = if room.conversation.is_empty() {
            String::new()
        } else {
            format!(" (conversation {})", room.conversation)
        };
        crate::shift::shift_log::append(
            site,
            &format!("plan room closed by the owner: {how}{tail}"),
        )?;
    }
    if is_open(site) {
        return Ok(Vec::new());
    }
    let (mut renamed, mut moves) = (Vec::new(), Vec::new());
    for w in crate::planning::plans::waiting(site) {
        match crate::planning::plans::follow_title(site, &w) {
            Ok(now) if now.key != w.key => {
                moves.push((w.folder(site), now.folder(site)));
                renamed.push(format!("{} -> {}", w.key, now.key));
            }
            Ok(_) => {}
            Err(e) => renamed.push(format!("{} kept its name: {e}", w.key)),
        }
    }
    if !moves.is_empty() {
        if let Err(e) = crate::record::trail::refresh(site, &moves) {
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
    let kept = |key: &str| site.layout().relative(key, "").is_some();
    if crate::planning::plans::root(site).is_some() && kept("plans") {
        return format!("{}/", site.name("plans"));
    }
    if kept("staging") {
        return format!("{}/", site.name("staging"));
    }
    site.name("drafting-table")
}

/// The first line of each entry in a plain file that none of `dispositions` closes.
fn open_entries(path: Option<std::path::PathBuf>, dispositions: &str) -> Vec<String> {
    path.filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .map_or_default(|text| open_in(&text, dispositions))
}

/// The first line of every entry of the list `text` that has none of the `dispositions`.
fn open_in(text: &str, dispositions: &str) -> Vec<String> {
    inbox::read(text)
        .open(dispositions)
        .into_iter()
        .map(|(_, first)| first.replace('\r', ""))
        .collect()
}

/// The plans whose discussion is still open: each waiting plan's own discussion, as
/// `<plan> · <entry>`, then the open entries an earlier layout's notebook still holds.
#[must_use]
pub fn record_open(site: &Site) -> Vec<String> {
    let mut out: Vec<String> = crate::planning::plans::waiting(site)
        .into_iter()
        .flat_map(|w| {
            let file = crate::planning::plans::path_in(site, "plan-discussion", &w.key);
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
    for w in crate::planning::plans::waiting(site) {
        if let Some(dir) = crate::planning::plans::path_in(site, "plan-threads", &w.key) {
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

/// How many items of a plan are open, under `## Items` and every later heading, as the clock-out
/// gate holds a shift for them.
#[must_use]
pub fn open_count(text: &str) -> usize {
    items_section(text)
        .filter(|line| line.starts_with("- [ ]") && !is_blank_box(line))
        .count()
}

/// Every plan waiting its turn: `(key, name, open items)`, in byte order.
#[must_use]
pub fn plans(site: &Site) -> Vec<(String, String, usize)> {
    let mut out: Vec<(String, String, usize)> = crate::planning::plans::waiting(site)
        .into_iter()
        .map(|w| {
            let text = crate::shift::punch_file::read(&w.list(site)).unwrap_or_default();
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
    let receipts = crate::receipt::receipts::dir(site);
    if is_plain_folder(&receipts) {
        if let Some(name) = crate::receipt::receipts_index::morning_names(&receipts).pop() {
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
    let snags = site
        .path("snag-log")
        .map_or_default(|log| crate::record::snags::shown(&log));
    for line in open_in(&snags, REVIEW_DISPOSITIONS) {
        out.push(format!(
            "review snag {}",
            line.strip_prefix("- ").unwrap_or(&line)
        ));
    }
    let armed = site.path("armed").is_some_and(|p| p.holds_file());
    let ended = site.path("ended").is_some_and(|p| is_plain_file(&p));
    if !armed || ended {
        let text = site
            .path("punch-list")
            .and_then(|p| crate::shift::punch_file::read(&p).ok())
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
    fn open_items_are_counted_from_the_items_heading_to_the_end() {
        let plan = "# P\n\n- [ ] above\n## Items\n- [ ] one\n- [x] two\n  - [ ] sub\n- [ ] three\n## Phase 2\n- [ ] four\n";
        assert_eq!(open_count(plan), 3);
    }
}

/// Bind the room that waits to `session` of `host`; whether the session is in a room. One already in
/// a room keeps it, and the room that waits goes.
#[must_use]
pub fn bind(site: &Site, session: &str, host: &str) -> bool {
    if session.is_empty() {
        return false;
    }
    change(site, |rooms| {
        let held = rooms.iter().any(|r| r.conversation == session);
        if held {
            rooms.retain(|r| !r.conversation.is_empty());
        } else if let Some(waits) = rooms.iter_mut().find(|r| r.conversation.is_empty()) {
            session.clone_into(&mut waits.conversation);
            host.clone_into(&mut waits.host);
        } else {
            return Err(io::Error::other("no plan room waits for a conversation"));
        }
        Ok(())
    })
    .is_ok()
}

/// Open a room for `session` of `host`, whose own command entered at the same moment as another
/// conversation's, which took the room they both found.
///
/// # Errors
/// The marker could not be written.
pub fn open_beside(site: &Site, session: &str, host: &str) -> io::Result<()> {
    change(site, |rooms| {
        if rooms.iter().all(|r| r.conversation != session) {
            rooms.push(Room {
                conversation: session.to_owned(),
                host: host.to_owned(),
                since: crate::system::clock::epoch_now().to_string(),
            });
        }
        Ok(())
    })
}

/// Withdraw the room no conversation holds yet, because `session` is working the shift.
///
/// # Errors
/// No room waits, or the marker could not be changed.
pub fn withdraw(site: &Site, session: &str) -> io::Result<()> {
    change(site, |rooms| {
        let open = rooms.len();
        rooms.retain(|r| !r.conversation.is_empty());
        if rooms.len() == open {
            return Err(io::Error::other("no plan room waits for a conversation"));
        }
        Ok(())
    })?;
    crate::shift::shift_log::append(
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

fn room_rules(site: &Site) -> Result<Option<crate::rules::rules_loader::Rules>, ListError> {
    if !site.path("rules").is_some_and(|r| r.holds_file()) {
        return Ok(None);
    }
    crate::rules::rules_loader::load(
        site,
        crate::rules::rules_loader::Strictness::Lenient,
        &crate::record::decisions::ParkNotice,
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
        let entry = crate::rules::rules_loader::json_text(&r.value);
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
            pattern = crate::rules::rules_loader::json_text(&r.value);
        }
    }
    if pattern.is_empty() {
        return Ok(None);
    }
    let lines: Vec<String> = cmd.split('\n').map(str::to_owned).collect();
    match crate::rules::elevation::matches(&pattern, &lines) {
        Some(hits) if hits.iter().any(|h| *h) => Ok(Some(pattern)),
        Some(_) => Ok(None),
        None => Err(ListError::Unreadable(
            "planRoom.blockedCommands is not a valid pattern".into(),
        )),
    }
}
