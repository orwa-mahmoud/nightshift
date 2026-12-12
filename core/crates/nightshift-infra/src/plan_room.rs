//! The plan room: open while the owner designs work with the model, closed by the owner alone.
//! Entering it lists what the owner resumes from: the plan record, open decision threads, the plans
//! waiting their turn and what waits for review.

use std::fs;
use std::io;

use nightshift_domain::inbox;
use nightshift_domain::punch::{item_lines, shift_name};

use crate::run_page::{parking_entries, REVIEW_DISPOSITIONS};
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

/// Close the room, logging who closed it and how.
///
/// # Errors
/// The room is not open, or its marker could not be removed.
pub fn leave(site: &Site, how: &str) -> io::Result<()> {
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
    crate::shift_log::append(site, &format!("plan room closed by the owner: {how}{tail}"))
}

/// Where a plan written in the room goes, as a message names it.
#[must_use]
pub fn place_name(site: &Site) -> String {
    match site.layout().relative("staging", "") {
        Some(rel) => format!(".nightshift/{rel}/"),
        None => site.name("drafting-table"),
    }
}

/// The first line of each entry in a plain file that none of `dispositions` closes.
fn open_entries(path: Option<std::path::PathBuf>, dispositions: &str) -> Vec<String> {
    path.filter(|p| is_plain_file(p))
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|t| {
            inbox::read(&t)
                .open(dispositions)
                .into_iter()
                .map(|(_, first)| first.replace('\r', ""))
                .collect()
        })
        .unwrap_or_default()
}

/// The plans the record holds open.
#[must_use]
pub fn record_open(site: &Site) -> Vec<String> {
    open_entries(site.path("plan-record"), RECORD_CLOSED)
}

/// The open entries of every decision thread, each as `<file> · <entry>`.
#[must_use]
pub fn threads_open(site: &Site) -> Vec<String> {
    let Some(dir) = site.path("decisions").filter(|d| is_plain_folder(d)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = fs::read_dir(&dir)
        .map(|e| {
            e.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| {
                    !n.starts_with('.')
                        && std::path::Path::new(n)
                            .extension()
                            .is_some_and(|e| e == "md")
                })
                .collect()
        })
        .unwrap_or_default();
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
    let Some(dir) = site.path("plans").filter(|d| is_plain_folder(d)) else {
        return Vec::new();
    };
    let mut out: Vec<(String, String, usize)> = fs::read_dir(&dir)
        .map(|e| {
            e.filter_map(Result::ok)
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let key = name.strip_suffix(".md")?.to_owned();
                    if name.starts_with('.') || !is_plain_file(&e.path()) {
                        return None;
                    }
                    let text = fs::read_to_string(e.path()).unwrap_or_default();
                    let title = shift_name(&text);
                    let title = if title.is_empty() { key.clone() } else { title };
                    Some((key, title, open_count(&text)))
                })
                .collect()
        })
        .unwrap_or_default();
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
        for line in item_lines(&text) {
            let kind = if line.starts_with("- [ ]") {
                "open"
            } else if line.starts_with("- [-]") {
                "stopped"
            } else {
                continue;
            };
            let rest = line[5..].trim_start_matches(|c: char| c.is_whitespace());
            let rest = match (rest.find("<!--"), rest.rfind("-->")) {
                (Some(a), Some(b)) if b > a && rest[b + 3..].chars().all(char::is_whitespace) => {
                    rest[..a].trim_end_matches(char::is_whitespace)
                }
                _ => rest,
            };
            out.push(format!("review {kind} {rest}"));
        }
    }
    if out.is_empty() {
        out.push("review none".to_owned());
    }
    out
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
