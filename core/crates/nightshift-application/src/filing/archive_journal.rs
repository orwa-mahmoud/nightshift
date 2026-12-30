//! The record that an archive of one ended run was started: which run, which shift, where it
//! files to, and what it was asked to do. It is written before the first record moves and
//! removed when the archive has finished, so a journal still there says an archive the owner
//! asked for was cut short. Only such an archive can be resumed; nothing here starts one.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::item_closing::Closing;

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;

const PREFIX: &str = "filing-";
const SUFFIX: &str = ".journal";

/// One archive that was started.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Journal {
    /// The run being filed; empty in a workspace that keeps one shift.
    pub run: String,
    pub shift_id: String,
    /// The archive folder the run files into, relative to the state folder.
    pub dest: String,
    pub date: String,
    /// The records named as closed when the archive was asked for.
    pub retire: Vec<String>,
    pub carry: bool,
    /// The open items to close instead of carrying them, each by its id or its label.
    pub close: Vec<(String, Closing)>,
    /// The shift's whole folder is being filed, its open work carried forward, rather than only
    /// what is closed.
    pub whole: bool,
    /// What is filed was left behind by a shift that is in the archive already, whose filed records
    /// are no longer work to carry.
    pub leftover: bool,
    pub started: String,
}

/// The folder the journals are kept in: beside the workspace's own lock, outside any
/// shift's folder, so a journal outlives the folder its archive moves.
fn folder(site: &Site) -> Option<PathBuf> {
    site.path("lock")?.parent().map(Path::to_path_buf)
}

fn name_of(run: &str) -> String {
    let run = if run.is_empty() { "shift" } else { run };
    format!("{PREFIX}{run}{SUFFIX}")
}

/// The journal file of `run`'s archive.
#[must_use]
pub fn file(site: &Site, run: &str) -> Option<PathBuf> {
    folder(site).map(|f| f.join(name_of(run)))
}

fn render(j: &Journal) -> String {
    let mut out = format!(
        "name={}\nshift={}\ndest={}\ndate={}\ncarry={}\nwhole={}\nleftover={}\nstarted={}\n",
        j.run, j.shift_id, j.dest, j.date, j.carry, j.whole, j.leftover, j.started
    );
    for name in &j.retire {
        out.push_str("retire=");
        out.push_str(name);
        out.push('\n');
    }
    for (item, closing) in &j.close {
        out.push_str("close=");
        out.push_str(closing.key());
        out.push('=');
        out.push_str(item);
        out.push('\n');
    }
    out
}

fn parse(text: &str) -> Journal {
    let mut j = Journal::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            // `run` is what an earlier layout called the shift's name.
            "name" | "run" => value.clone_into(&mut j.run),
            "shift" => value.clone_into(&mut j.shift_id),
            "dest" => value.clone_into(&mut j.dest),
            "date" => value.clone_into(&mut j.date),
            "carry" => j.carry = value == "true",
            "whole" => j.whole = value == "true",
            "leftover" => j.leftover = value == "true",
            "started" => value.clone_into(&mut j.started),
            "retire" => j.retire.push(value.to_owned()),
            "close" => {
                if let Some((key, item)) = value.split_once('=') {
                    j.close
                        .extend(Closing::of(key).map(|closing| (item.to_owned(), closing)));
                }
            }
            _ => {}
        }
    }
    j
}

/// Note that the archive `j` describes has started. One already noted for the run is kept as it
/// was first written: a resumed archive is the same archive. Only one of what was closed gives way
/// to one of the whole shift.
///
/// # Errors
/// The journal cannot be written.
pub fn open(site: &Site, j: &Journal) -> std::io::Result<()> {
    let Some(file) = file(site, &j.run) else {
        return Ok(());
    };
    if of(site, &j.run).is_some_and(|known| known.whole || !j.whole) {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    crate::system::write::replace(&file, &render(j))
}

/// Note that `run`'s archive has finished.
pub fn close(site: &Site, run: &str) {
    if let Some(file) = file(site, run).filter(|f| is_plain_file(f)) {
        if let Err(e) = fs::remove_file(&file) {
            eprintln!(
                "nightshift: the archive journal {} was not removed: {e}",
                file.display()
            );
        }
    }
}

/// The archive of `run` that was started and has not finished.
#[must_use]
pub fn of(site: &Site, run: &str) -> Option<Journal> {
    let file = file(site, run).filter(|f| is_plain_file(f))?;
    fs::read_to_string(file).ok().map(|text| parse(&text))
}

/// Every archive of the workspace that was started and has not finished, by run.
#[must_use]
pub fn all(site: &Site) -> Vec<Journal> {
    let Some(dir) = folder(site) else {
        return Vec::new();
    };
    let mut names: Vec<PathBuf> = fs::read_dir(dir).map_or_default(|entries| {
        entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(SUFFIX))
                    && is_plain_file(p)
            })
            .collect()
    });
    names.sort();
    names
        .iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .map(|text| parse(&text))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{parse, render, Closing, Journal};

    #[test]
    fn a_journal_reads_back_as_written() {
        let j = Journal {
            run: "night".into(),
            shift_id: "ab12".into(),
            dest: "archive/2026-12-13-night".into(),
            date: "2026-12-13".into(),
            retire: vec!["old-report.md".into(), "note.md".into()],
            carry: true,
            close: vec![
                ("bb22".into(), Closing::AlreadyDone),
                ("3. A = B.".into(), Closing::NotNeeded),
            ],
            whole: true,
            leftover: true,
            started: "2026-12-13 10:00 (UTC+04:00)".into(),
        };
        assert_eq!(parse(&render(&j)), j);
    }
}
