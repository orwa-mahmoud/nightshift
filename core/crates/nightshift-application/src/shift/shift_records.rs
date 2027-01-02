//! Small records the gate reads and writes as a shift runs: the receipts settings, an item's budget
//! state, which inbox entries an item's session has already counted, the session record, and the
//! reason the watchman last stood down.

use crate::host::ownership::session_present;
use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::io::{self, Write as _};
use std::path::Path;

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::inbox;
use nightshift_domain::punch;
use nightshift_domain::session_words::CONNECTION_FIELD;

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::prefs::pref;

/// One receipts setting, as the shift reads it.
#[must_use]
pub fn receipts(site: &Site, key: &str) -> String {
    pref(site, "receipts", key)
}

/// Whether the shift keeps receipts.
#[must_use]
pub fn receipts_enabled(site: &Site) -> bool {
    receipts(site, "enabled") != "false"
}

/// When an item reached its budget's `soft` or `hard` limit, as the budget state records it.
#[must_use]
pub fn budget_reached(site: &Site, label: &str, kind: &str) -> Option<String> {
    let file = site.path("budget").filter(|f| is_plain_file(f))?;
    let id = punch::item_id_for(&crate::shift::punch_file::text(site), label);
    fs::read_to_string(file)
        .ok()?
        .split_terminator('\n')
        .find_map(|line| {
            let c: Vec<&str> = line.split('\t').collect();
            let cell = |n: usize| c.get(n).copied().unwrap_or("");
            let mine =
                (!cell(3).is_empty() && cell(3) == id) || (cell(3).is_empty() && cell(0) == label);
            (mine && cell(1) == kind).then(|| cell(2).to_owned())
        })
}

/// The budget an item works under: its own line, else the shift's item budget.
#[must_use]
pub fn budget_text(site: &Site, label: &str) -> String {
    let own = punch::item_budget(&crate::shift::punch_file::text(site), label);
    if own.is_empty() {
        pref(site, "shift", "itemBudget")
    } else {
        own
    }
}

/// Drop an item's budget state once it is ticked.
///
/// # Errors
/// The state could not be rewritten.
pub fn budget_forget(site: &Site, label: &str) -> io::Result<()> {
    let Some(file) = site.path("budget").filter(|f| is_plain_file(f)) else {
        return Ok(());
    };
    let id = punch::item_id_for(&crate::shift::punch_file::text(site), label);
    let text = fs::read_to_string(&file)?;
    let kept: String = text
        .split_inclusive('\n')
        .filter(|line| {
            let c: Vec<&str> = line.trim_end_matches('\n').split('\t').collect();
            let id_cell = c.get(3).copied().unwrap_or("");
            !((id_cell.is_empty() && c.first() == Some(&label))
                || (!id.is_empty() && id_cell == id))
        })
        .collect();
    crate::system::write::replace(&file, &kept)
}

/// The keys of the entries below an inbox file's rule.
#[must_use]
pub fn inbox_keys(site: &Site, kind: &str) -> Vec<String> {
    let file = if kind == "parking-lot" {
        crate::shift::shift_page::parking_entries(site)
    } else {
        site.path(kind)
    };
    let Some(file) = file else {
        return Vec::new();
    };
    let text = if kind == "snag-log" {
        crate::record::snags::shown(&file)
    } else if is_plain_file(&file) {
        crate::record::record_files::shown(&file)
    } else {
        return Vec::new();
    };
    inbox::read(&text).keys()
}

fn seen_file(site: &Site) -> Option<std::path::PathBuf> {
    crate::host::usage::dir(site)
        .map(|d| d.join("inbox-seen"))
        .filter(|f| is_plain_file(f))
}

/// The inbox keys of `kind` no session has counted yet, once each.
#[must_use]
pub fn unseen_keys(site: &Site, kind: &str) -> Vec<String> {
    let Some(seen) = seen_file(site) else {
        return Vec::new();
    };
    let known: Vec<String> = fs::read_to_string(seen)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            l.split_once('\t')
                .filter(|(k, _)| *k == kind)
                .map(|(_, key)| key.to_owned())
        })
        .collect();
    let mut out: Vec<String> = Vec::new();
    for key in inbox_keys(site, kind) {
        if !key.is_empty() && !known.contains(&key) && !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// Record that a session counted these keys.
///
/// # Errors
/// The record could not be written.
pub fn remember(site: &Site, kind: &str, keys: &[String]) -> io::Result<()> {
    let Some(seen) = seen_file(site) else {
        return Ok(());
    };
    let mut file = fs::OpenOptions::new().append(true).open(seen)?;
    for key in keys.iter().filter(|k| !k.is_empty()) {
        file.write_all(format!("{kind}\t{key}\n").as_bytes())?;
    }
    Ok(())
}

/// One line of the session record, counted from one.
#[must_use]
pub fn session_line(site: &Site, n: usize) -> String {
    if !session_present(site) {
        return String::new();
    }
    let text = site
        .path("session")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    text.split('\n')
        .nth(n.saturating_sub(1))
        .unwrap_or("")
        .trim_end_matches('\r')
        .to_owned()
}

/// The conversation the owner's shift was in before the watchman took it on in a session of its own
/// on the same host; the recorded one while it never did.
#[must_use]
pub fn owners_chat(site: &Site) -> String {
    let first = session_line(site, 6);
    if first.is_empty() {
        session_line(site, 1)
    } else {
        first
    }
}

/// The host the session runs on: the record's fifth line, else the lease's, else the one a worker of
/// the shift was launched on, else Claude Code.
#[must_use]
pub fn session_host(site: &Site) -> String {
    let h: String = session_line(site, 5)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if !h.is_empty() {
        return h;
    }
    crate::shift::lease::load(site)
        .map(|l| l.host)
        .filter(|h| !h.is_empty())
        .or_else(|| launch_host(site))
        .unwrap_or_else(|| crate::host::hosts::legacy_default().to_owned())
}

/// The host the shift's last worker was launched on; `None` when nothing launched one.
fn launch_host(site: &Site) -> Option<String> {
    Some(launched_with(site, "host")).filter(|h| !h.is_empty())
}

/// The host the shift's own records name; `None` for a shift no conversation or worker has held.
#[must_use]
pub fn recorded_host(site: &Site) -> Option<String> {
    let held = site.path("session").is_some_and(|f| is_plain_file(&f))
        || crate::shift::lease::load(site).is_some()
        || launch_host(site).is_some();
    held.then(|| session_host(site))
}

/// What the Coordinator of the shift runs on: the host that holds it, with the connection, the model
/// and the effort it was launched with there. `None` for a shift nobody has held.
#[must_use]
pub fn coordinator_seat(site: &Site) -> Option<Seat> {
    let host = recorded_host(site)?;
    let is_its = launched_with(site, "host") == host;
    let part = |v: String| Some(v).filter(|v| is_its && !v.is_empty());
    let connection = part(launched_with(site, CONNECTION_FIELD))
        .and_then(|id| crate::crew::agents_config::told(&host, &id));
    Some(Seat {
        host,
        connection,
        model: part(launch_model(site)),
        effort: part(launch_effort(site)),
    })
}

/// The effort the session was launched with, as its launch record says.
#[must_use]
pub fn launch_effort(site: &Site) -> String {
    launched_with(site, "effort")
}

/// The model the session was launched on, as its launch record says.
#[must_use]
pub fn launch_model(site: &Site) -> String {
    launched_with(site, "model")
}

fn launched_with(site: &Site, field: &str) -> String {
    let Some(file) = site.path("worker-result").filter(|f| is_plain_file(f)) else {
        return String::new();
    };
    fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix(field)?.strip_prefix('='))
        .unwrap_or("")
        .to_owned()
}

/// Record why the watchman stood down; an unknown code is recorded as `stand-down`.
///
/// # Errors
/// The state folder is missing or the record could not be written.
pub fn record_reason(site: &Site, code: &str, detail: &str) -> io::Result<()> {
    if !site.state().root().holds_folder() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no state folder"));
    }
    let code = if nightshift_domain::watch_reason::known(code) {
        code
    } else {
        "stand-down"
    };
    let detail: String = detail.chars().filter(|c| u32::from(*c) >= 0x20).collect();
    let file = site
        .path("watch-reason")
        .ok_or_else(|| io::Error::other("no watch-reason path"))?;
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(Path::new(&file), format!("{code}\n{}\n", detail.trim_end()))
}

/// The plugin copies that answered the latest session of `host` within the last `window` seconds
/// and get in each other's way: `(root, version)` once each, in byte order. Empty when one copy
/// answered, or when the copies were installed for different hosts: those share each event, as
/// `hooks::once` says, so every record is written once.
#[must_use]
pub fn clashing_copies(site: &Site, host: &str, window: i64) -> Vec<(String, String)> {
    let copies = hook_copies(site, host, window);
    let owners: Vec<String> = copies
        .iter()
        .map(|(root, _)| crate::host::hosts::installing_host(Path::new(root)))
        .collect();
    let clash = |a: usize, b: usize| {
        a != b
            && (owners[a] == owners[b]
                || [&owners[a], &owners[b]]
                    .iter()
                    .any(|owner| *owner == crate::host::hosts::ANY_HOST))
    };
    copies
        .iter()
        .enumerate()
        .filter(|(at, _)| (0..copies.len()).any(|other| clash(*at, other)))
        .map(|(_, copy)| copy.clone())
        .collect()
}

/// The plugin copies that answered the latest session of `host` within the last `window`
/// seconds: `(root, version)` once each, in byte order.
fn hook_copies(site: &Site, host: &str, window: i64) -> Vec<(String, String)> {
    let Some(text) = site
        .path("hook-copies")
        .filter(|p| crate::project::state_dir::is_plain_file(p))
        .and_then(|p| crate::system::fs::read_to_string(p).ok())
    else {
        return Vec::new();
    };
    let cut = crate::system::clock::epoch_now() - window;
    let rows: Vec<Vec<&str>> = text
        .lines()
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|f| f.get(1) == Some(&host))
        .filter(|f| {
            f.first()
                .and_then(|e| e.parse::<i64>().ok())
                .is_some_and(|e| e >= cut)
        })
        .collect();
    let mut latest = i64::MIN;
    let mut session = "";
    for f in &rows {
        let at = f[0].parse::<i64>().unwrap_or(i64::MIN);
        if at >= latest {
            latest = at;
            session = f.get(2).copied().unwrap_or("");
        }
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for f in rows
        .iter()
        .filter(|f| f.get(2).copied().unwrap_or("") == session)
    {
        let root = f.get(3).copied().unwrap_or("").to_owned();
        if !out.iter().any(|(r, _)| *r == root) {
            out.push((root, f.get(4).copied().unwrap_or("").to_owned()));
        }
    }
    out.sort_by(|a, b| {
        format!("{}\t{}", a.0, a.1)
            .as_bytes()
            .cmp(format!("{}\t{}", b.0, b.1).as_bytes())
    });
    out
}

/// Record that the plugin copy at `root` answered a hook of `host` in `session`, at most once a
/// minute per copy, as `epoch<TAB>host<TAB>session<TAB>root<TAB>version`. Two copies answering one
/// session leave two roots under one session id; Start refuses and Doctor names those that clash.
/// Appends, so two copies writing at once keep each other's line; past 500 lines the record is cut
/// back to its last day. Nothing without a session or where the record is a link.
///
/// # Errors
/// The record cannot be read, appended to or cut back.
pub fn note_hook_copy(site: &Site, host: &str, session: &str, root: &Path) -> std::io::Result<()> {
    const ONCE_A: i64 = 60;
    const KEEP_LINES: usize = 500;
    const KEEP_SECONDS: i64 = 86_400;
    if session.is_empty() {
        return Ok(());
    }
    let Some(file) = site.path("hook-copies") else {
        return Ok(());
    };
    if file.is_link() {
        return Ok(());
    }
    let Ok(root) = crate::system::fs::resolved(root) else {
        return Ok(());
    };
    let root_text = root.display().to_string();
    let now = crate::system::clock::epoch_now();
    let existing = match crate::system::fs::read_to_string(&file) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if let Some(text) = &existing {
        let last = text
            .lines()
            .map(|l| l.split('\t').collect::<Vec<_>>())
            .filter(|f| {
                f.get(1) == Some(&host)
                    && f.get(2) == Some(&session)
                    && f.get(3) == Some(&root_text.as_str())
            })
            .filter_map(|f| f.first().and_then(|e| e.parse::<i64>().ok()))
            .next_back()
            .unwrap_or(0);
        if now - last < ONCE_A {
            return Ok(());
        }
    }
    if let Some(parent) = file.parent() {
        crate::system::fs::create_dir_all(parent)?;
    }
    let version = crate::installed::plugin::version(&root, Some(host));
    crate::system::write::append(
        &file,
        &format!("{now}\t{host}\t{session}\t{root_text}\t{version}\n"),
    )?;
    let text = crate::system::fs::read_to_string(&file)?;
    if text.lines().count() > KEEP_LINES {
        let cut = now - KEEP_SECONDS;
        let kept: String = text
            .lines()
            .filter(|l| {
                l.split('\t')
                    .next()
                    .and_then(|e| e.parse::<i64>().ok())
                    .is_some_and(|e| e >= cut)
            })
            .fold(String::new(), |mut acc, l| {
                acc.push_str(l);
                acc.push('\n');
                acc
            });
        crate::system::write::replace(&file, &kept)?;
    }
    Ok(())
}

/// The last sign of work: the epoch the pulse record starts with.
#[must_use]
pub fn pulse_epoch(site: &Site) -> Option<i64> {
    let text = site
        .path("pulse")
        .filter(|p| crate::project::state_dir::is_plain_file(p))
        .and_then(|p| crate::system::fs::read_to_string(p).ok())?;
    epoch_of_pulse(&text)
}

/// The epoch the text of a pulse record starts with.
#[must_use]
pub fn epoch_of_pulse(text: &str) -> Option<i64> {
    let first = text.lines().next().unwrap_or("");
    let epoch = first.split(' ').next().unwrap_or("");
    nightshift_domain::words::is_digits(epoch)
        .then(|| epoch.parse().ok())
        .flatten()
}

/// The label of an item whose hard budget is spent while it is still open, or whose identity is
/// gone from the list: removing or replacing an item does not release a reached limit.
#[must_use]
pub fn budget_hard_open(site: &Site) -> Option<String> {
    let file = site.path("budget").filter(|f| is_plain_file(f))?;
    let text = fs::read_to_string(file).ok()?;
    let list = crate::shift::punch_file::text(site);
    let items = punch::items(&list);
    for line in text.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        let cell = |n: usize| c.get(n).copied().unwrap_or("");
        if cell(1) != "hard" {
            continue;
        }
        let (label, id) = (cell(0), cell(3));
        let found = items
            .iter()
            .enumerate()
            .find(|(_, i)| (!id.is_empty() && i.id == id) || (id.is_empty() && i.label == label));
        match found {
            Some((nth, i)) if punch::item_is_open_work(&list, nth, i) => {
                return Some(i.label.clone());
            }
            Some(_) => {}
            None => return Some(label.to_owned()),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn hooks_that_answer_at_once_each_keep_a_whole_line() {
        let ws = std::env::temp_dir().join(format!("ns-hook-lines-{}", std::process::id()));
        std::fs::create_dir_all(ws.join(".nightshift/runtime")).unwrap();
        std::fs::write(ws.join(".nightshift/state-version"), "5\n").unwrap();
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let ws = &ws;
                scope.spawn(move || {
                    let site = crate::project::site::Site::open(ws, None).unwrap();
                    for n in 0..40 {
                        super::note_hook_copy(&site, "claude", &format!("s{thread}-{n}"), ws)
                            .unwrap();
                    }
                });
            }
        });
        let kept = std::fs::read_to_string(ws.join(".nightshift/runtime/hook-copies")).unwrap();
        std::fs::remove_dir_all(&ws).unwrap();
        assert_eq!(kept.lines().count(), 320);
        for line in kept.lines() {
            assert_eq!(line.split('\t').count(), 5, "torn: {line}");
        }
    }
}
