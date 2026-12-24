//! What Linux tells of its processes in `/proc`. A small container has no `ps`, and these files
//! hold the same. On every other system there are none, and each answer is `None`.

use std::fs;

/// The clock ticks Linux counts in one second for the programs that ask.
const TICKS: i64 = 100;

/// One process, as its `stat` file has it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    /// The program's name, cut after fifteen letters.
    pub name: String,
    /// One letter; `Z` for a process that ended and was not collected.
    pub state: String,
    pub parent: u32,
    /// CPU time used so far, in hundredths of a second.
    pub cpu: i64,
    /// The clock ticks from the start of the computer to its own start.
    pub began: i64,
}

impl Entry {
    /// The name in `stat` stands in parentheses and may hold blanks and parentheses itself.
    fn parse(stat: &str) -> Option<Self> {
        let (before, after) = stat.rsplit_once(')')?;
        let (_, name) = before.split_once('(')?;
        let fields: Vec<&str> = after.split_whitespace().collect();
        let count = |at: usize| fields.get(at)?.parse::<i64>().ok();
        Some(Self {
            name: name.to_owned(),
            state: (*fields.first()?).to_owned(),
            parent: fields.get(1)?.parse().ok()?,
            cpu: (count(11)? + count(12)?) * 100 / TICKS,
            began: count(19)?,
        })
    }

    /// The process `pid`; `None` when there is none.
    pub fn of(pid: &str) -> Option<Self> {
        let stat = fs::read(format!("/proc/{pid}/stat")).ok()?;
        Self::parse(&String::from_utf8_lossy(&stat))
    }

    /// How long ago it started, in seconds.
    pub fn age(&self) -> Option<i64> {
        let up = fs::read_to_string("/proc/uptime").ok()?;
        let seconds: i64 = up.split('.').next()?.parse().ok()?;
        Some((seconds - self.began / TICKS).max(0))
    }
}

/// The ids of every process.
pub(crate) fn ids() -> Option<Vec<u32>> {
    let all = fs::read_dir("/proc").ok()?.flatten();
    Some(
        all.filter_map(|entry| entry.file_name().to_string_lossy().parse().ok())
            .collect(),
    )
}

/// The command line of the process `pid`, its words with a blank between them.
pub(crate) fn command_line(pid: &str) -> Option<String> {
    let words = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let line = String::from_utf8_lossy(&words).replace('\0', " ");
    Some(line.trim_end().to_owned())
}

/// The memory the process `pid` holds, in bytes.
pub(crate) fn memory(pid: &str) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let held = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    let kib: u64 = held.split_whitespace().next()?.parse().ok()?;
    Some(kib * 1024)
}

#[cfg(test)]
mod tests {
    use super::Entry;

    #[test]
    fn a_process_is_read_whatever_its_name_holds() {
        let stat = "4242 (my (odd) cli) S 1 4242 4242 0 -1 4194560 1057 0 0 0 12 3 0 0 20 0 11 0 918273 1112 270 1844 1 1 0\n";
        let read = Entry {
            name: "my (odd) cli".to_owned(),
            state: "S".to_owned(),
            parent: 1,
            cpu: 15,
            began: 918_273,
        };
        assert_eq!(Entry::parse(stat), Some(read));
        assert_eq!(Entry::parse(""), None);
    }
}
