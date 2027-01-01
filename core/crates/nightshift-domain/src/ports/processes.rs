//! The processes that run on the computer.

use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// Whether a process runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alive {
    Yes,
    No,
    /// What was asked for is no process id.
    Invalid,
    /// The system did not say.
    Unknown,
}

/// How a process is asked to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Ask it to end.
    Term,
    /// End it.
    Kill,
}

/// Every process of one look: whether it runs and when it started.
pub type Listing = Option<HashMap<u32, (Alive, String)>>;

/// A process with a folder as its working folder, or a file in it open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inside {
    pub pid: u32,
    pub name: String,
    /// The folder is its working folder, or holds its program: it runs from there. Else it only has
    /// a file there open.
    pub runs: bool,
}

impl fmt::Display for Inside {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (process {})", self.name, self.pid)
    }
}

/// An address that a process listens at.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Listener {
    pub pid: u32,
    pub ip: IpAddr,
    pub port: u16,
}

/// One process of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub pid: u32,
    pub parent: u32,
    /// The process that leads its group; `None` where the system has no groups.
    pub group: Option<u32>,
    /// Hundredths of a second of processor time.
    pub cpu: Option<i64>,
    /// Memory in bytes, what it shares with others included.
    pub memory: Option<u64>,
    /// Seconds since it started.
    pub age: Option<i64>,
    pub name: String,
}

/// How much older than its parent a child may read: both ages are whole seconds.
pub const AGE_SLACK: i64 = 1;

/// A process id is given again once its holder ended, so a parent that is younger than its child is
/// another process.
#[must_use]
pub fn started_by(child: &Row, parent: &Row) -> bool {
    child.parent == parent.pid
        && child.pid != parent.pid
        && child
            .age
            .zip(parent.age)
            .is_none_or(|(child, parent)| child <= parent + AGE_SLACK)
}

/// The processes above `pid`, the nearest first.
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

/// The processes `roots` and every one below them.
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

/// The processes of the computer.
pub trait Processes: Send + Sync {
    /// Whether a process with this id runs.
    fn alive(&self, pid: &str) -> Alive;
    /// When it started, as this system writes it; empty when that is not known.
    fn start_time(&self, pid: &str) -> String;
    /// When it started, in epoch seconds.
    fn started(&self, pid: &str) -> Option<i64>;
    /// Whether `now`, a process's start, is the start `was` that a record holds, in this release's
    /// words or an earlier one's.
    fn same_start(&self, pid: &str, was: &str, now: &str) -> bool;
    /// Whether `pid` is alive and, when a start time was recorded and the system can answer, still
    /// the process that started then.
    fn recorded(&self, pid: &str, start: &str) -> Alive {
        let alive = self.alive(pid);
        if alive == Alive::Yes && !start.is_empty() {
            return self.still(pid, start, &self.start_time(pid));
        }
        alive
    }

    /// Whether the running `pid`, which began at `now`, is the process recorded as begun at `start`.
    fn still(&self, pid: &str, start: &str, now: &str) -> Alive {
        if self.same_start(pid, start, now) {
            Alive::Yes
        } else {
            Alive::No
        }
    }

    /// Every process at once.
    fn listing(&self) -> Listing;
    /// Whether a sandbox on this system numbers its own processes, so one outside reads as gone.
    fn sandbox_has_own_pids(&self) -> bool;
    fn parent(&self, pid: &str) -> Option<String>;
    fn command_line(&self, pid: &str) -> Option<String>;
    /// The folder it works in.
    fn folder(&self, pid: &str) -> Option<String>;
    /// The processes in each of `folders`, without this one.
    ///
    /// # Errors
    /// The system does not say.
    fn inside_each(&self, folders: &[PathBuf]) -> Result<Vec<Vec<Inside>>, String>;
    /// The processes in one folder.
    ///
    /// # Errors
    /// It cannot be opened, or the system does not say.
    fn inside(&self, folder: &Path) -> Result<Vec<Inside>, String>;
    /// The files the process `pid` has open, where the system tells them.
    fn open_files(&self, pid: u32) -> Vec<PathBuf>;
    /// The addresses that any of `pids` listens at.
    fn listeners(&self, pids: &[u32]) -> Vec<Listener>;
    /// The processes whose program has this name.
    fn named(&self, name: &str) -> Option<Vec<String>>;
    /// Every process. None when the system does not say.
    fn table(&self) -> Option<Vec<Row>>;
    /// Every process with its whole command line.
    fn commands(&self) -> Option<Vec<(u32, String)>>;
    /// The variables `names` in the environment of `pids`, each as the process, the name and the
    /// value, up to its first blank. A process the system does not say it of has none, and no other
    /// variable is given.
    fn variables(&self, pids: &[u32], names: &[&str]) -> Vec<(u32, String, String)>;
    /// The nearest process above `from`, itself included, whose program has one of these names.
    fn ancestor_named(&self, wanted: &[&str], from: u32) -> Option<String>;
    /// Ask one process to end. Whether it was asked.
    fn signal(&self, pid: u32, how: Signal) -> bool;
    /// Ask a process and all it started to end. Whether they were asked.
    fn end_group(&self, pid: u32, how: Signal) -> bool;
    /// Whether a process has ended and only waits to be collected.
    fn finished(&self, pid: &str) -> bool;
    /// The name of a signal's number.
    fn signal_name(&self, number: i32) -> String;
    /// The name of the system the program runs on.
    fn system_name(&self) -> String;
}

#[cfg(test)]
mod tests {
    use super::{parents, tree, Row};

    fn row(pid: u32, parent: u32, age: i64) -> Row {
        Row {
            pid,
            parent,
            group: None,
            cpu: Some(0),
            memory: Some(1),
            age: Some(age),
            name: "agent".into(),
        }
    }

    #[test]
    fn a_tree_holds_what_its_roots_started_and_nothing_else() {
        let table = [
            row(1, 0, 9_000),
            row(10, 1, 100),
            row(11, 10, 90),
            row(12, 11, 91),
            row(20, 1, 100),
            // Started by a program that ended, whose id the process 10 has now.
            row(30, 10, 5_000),
        ];
        let ids =
            |roots: &[u32]| -> Vec<u32> { tree(&table, roots).iter().map(|row| row.pid).collect() };
        assert_eq!(ids(&[10]), [10, 11, 12]);
        assert_eq!(ids(&[11, 10, 77]), [10, 11, 12]);
        assert_eq!(ids(&[77]), [] as [u32; 0]);
    }

    #[test]
    fn the_parents_of_a_process_end_where_one_ended_and_its_id_is_another_programs() {
        let table = [
            row(1, 0, 9_000),
            row(10, 1, 100),
            row(11, 10, 90),
            row(12, 11, 91),
            // Started by a program that ended, whose id the process 10 has now.
            row(30, 10, 5_000),
            row(31, 30, 4_000),
            // Two that name each other.
            row(40, 41, 5),
            row(41, 40, 5),
        ];
        let ids =
            |pid: u32| -> Vec<u32> { parents(&table, pid).iter().map(|row| row.pid).collect() };
        assert_eq!(ids(12), [11, 10, 1]);
        assert_eq!(ids(31), [30]);
        assert_eq!(ids(40), [41]);
        assert_eq!(ids(77), [] as [u32; 0]);
    }
}
