//! The process list read once: who started whom, what runs under a process, and what it takes of the computer.

use std::path::Path;

use super::sys;

/// One process in the system's table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub pid: u32,
    pub parent: u32,
    /// CPU time used so far, in hundredths of a second, when the system reports it.
    pub cpu: Option<i64>,
    /// Resident memory, in bytes, when the system reports it.
    pub memory: Option<u64>,
    /// How long ago it started, in seconds, when the system reports it.
    pub age: Option<i64>,
    /// The program's name, without its folder or a Windows `.exe`.
    pub name: String,
}

/// A program name as the process table gives it, reduced to the program itself.
pub(super) fn program(raw: &str) -> String {
    let base = raw.trim().rsplit(['/', '\\']).next().unwrap_or("");
    match Path::new(base).extension() {
        Some(ext) if ext.eq_ignore_ascii_case("exe") && base.len() > 4 => {
            base[..base.len() - 4].to_owned()
        }
        _ => base.to_owned(),
    }
}

/// Every process with its parent, CPU time, memory, age and program; `None` when the table cannot
/// be read.
#[must_use]
pub fn table() -> Option<Vec<Row>> {
    sys::table().filter(|rows| !rows.is_empty())
}

/// How much older than its parent a process can read: both ages are whole seconds.
pub(super) const AGE_SLACK: i64 = 1;

/// Whether `child` was started by `parent`. Windows keeps the id of a parent that ended, and may
/// give it to another program since: a process older than the one with that id is not its child.
fn started_by(child: &Row, parent: &Row) -> bool {
    child.parent == parent.pid
        && child.pid != parent.pid
        && child
            .age
            .zip(parent.age)
            .is_none_or(|(child, parent)| child <= parent + AGE_SLACK)
}

/// The processes of `table` that `pid` descends from, nearest first: each one [`started_by`] tells
/// from a later program with the same id. Empty when the table does not hold `pid`.
#[must_use]
pub fn parents(table: &[Row], pid: u32) -> Vec<&Row> {
    let Some(mut child) = table.iter().find(|r| r.pid == pid) else {
        return Vec::new();
    };
    let mut above: Vec<&Row> = Vec::new();
    while let Some(up) = table.iter().find(|r| started_by(child, r)) {
        if up.pid == pid || above.iter().any(|seen| seen.pid == up.pid) {
            break;
        }
        above.push(up);
        child = up;
    }
    above
}

/// The processes of `table` with the ids `roots`, each once, then every one below them.
#[must_use]
pub fn tree<'a>(table: &'a [Row], roots: &[u32]) -> Vec<&'a Row> {
    let mut found: Vec<&Row> = table
        .iter()
        .filter(|row| roots.contains(&row.pid))
        .collect();
    let mut next = 0;
    while let Some(parent) = found.get(next).copied() {
        next += 1;
        for row in table.iter().filter(|row| started_by(row, parent)) {
            if !found.iter().any(|known| known.pid == row.pid) {
                found.push(row);
            }
        }
    }
    found
}

/// Every process with its full command line; `None` when the table cannot be read.
#[must_use]
pub fn commands() -> Option<Vec<(u32, String)>> {
    sys::commands()
}

/// The nearest process named `wanted`, starting at `from` and climbing at most six parents: the
/// host process every hook of a conversation descends from. `None` past the first process, when
/// the system cannot say, or when none of them is named that.
#[must_use]
pub fn ancestor(wanted: &str, from: u32) -> Option<String> {
    ancestor_named(&[wanted], from)
}

/// [`ancestor`], under any of the names `wanted`. The hook before every tool call climbs here, so
/// it asks the way that is quickest on this system.
#[must_use]
pub fn ancestor_named(wanted: &[&str], from: u32) -> Option<String> {
    const CLIMB: usize = 6;
    let step = sys::climbing();
    let mut pid = from;
    for _ in 0..CLIMB {
        let (parent, name) = step(pid).filter(|_| pid > 1)?;
        if wanted.contains(&name.as_str()) {
            return Some(pid.to_string());
        }
        pid = parent;
    }
    None
}

/// CPU time as `ps` prints it (`[dd-][hh:]mm:ss[.ff]`) in hundredths of a second.
#[must_use]
pub fn centiseconds(raw: &str) -> Option<i64> {
    let t = raw.trim();
    let (days, t) = match t.split_once('-') {
        Some((d, r)) => (d.parse::<i64>().ok()?, r),
        None => (0, t),
    };
    if t.is_empty()
        || !t
            .chars()
            .all(|c| c.is_ascii_digit() || c == ':' || c == '.')
    {
        return None;
    }
    let parts: Vec<&str> = t.split(':').collect();
    let (h, m, rest) = match parts.as_slice() {
        [h, m, r] => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?, *r),
        [m, r] => (0, m.parse::<i64>().ok()?, *r),
        [r] => (0, 0, *r),
        _ => return None,
    };
    let (s, frac) = rest.split_once('.').unwrap_or((rest, ""));
    let s: i64 = s.parse().ok()?;
    let frac: i64 = format!("{frac}00")[..2].parse().unwrap_or(0);
    Some(days * 8_640_000 + h * 360_000 + m * 6000 + s * 100 + frac)
}
