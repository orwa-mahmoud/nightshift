//! The process list read once: who started whom, what runs under a process, and what it takes of the computer.

use std::path::Path;

use nightshift_domain::ports::processes::Row;

use super::sys;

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

/// Every process with its full command line; `None` when the table cannot be read.
#[must_use]
pub fn commands() -> Option<Vec<(u32, String)>> {
    sys::commands()
}

/// The variables `names` in the environment of `pids`, where the system says them.
pub fn variables(pids: &[u32], names: &[&str]) -> Vec<(u32, String, String)> {
    sys::variables(pids, names)
}

/// The nearest process with one of the names `wanted`, starting at `from` and climbing at most six
/// parents: the host process every hook of a conversation descends from. `None` past the first
/// process, when the system cannot say, or when none of them is named that. The hook before every
/// tool call climbs here, so it asks the way that is quickest on this system.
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
#[cfg(any(unix, test))]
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
