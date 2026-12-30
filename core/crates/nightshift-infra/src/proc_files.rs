//! What Linux tells of its processes in `/proc`. A small container has no `ps`, and these files
//! hold the same. On every other system there are none, and each answer is `None`.

use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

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
    /// The process that leads its group.
    pub group: u32,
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
            group: fields.get(2)?.parse().ok()?,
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

/// The environment the process `pid` began with, each variable ended by a NUL, where this user may
/// read it.
pub(crate) fn environment(pid: &str) -> Option<String> {
    let held = fs::read(format!("/proc/{pid}/environ")).ok()?;
    Some(String::from_utf8_lossy(&held).into_owned())
}

/// The memory the process `pid` holds, in bytes.
pub(crate) fn memory(pid: &str) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let held = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    let kib: u64 = held.split_whitespace().next()?.parse().ok()?;
    Some(kib * 1024)
}

/// The memory the process `pid` holds, in bytes, with a page it shares counted by its part of it;
/// `None` where the kernel does not add it up.
#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn shared_out_memory(pid: &str) -> Option<u64> {
    let added = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    let held = added.lines().find_map(|l| l.strip_prefix("Pss:"))?;
    let kib: u64 = held.split_whitespace().next()?.parse().ok()?;
    Some(kib * 1024)
}

/// The state of a socket that waits for connections, in `/proc/net/tcp`.
const LISTENS: &str = "0A";

/// An address as `/proc/net/tcp` and `tcp6` write it: words of four bytes, each in the byte order
/// of the computer.
fn address(hex: &str) -> Option<IpAddr> {
    let words: Vec<[u8; 4]> = (0..hex.len() / 8)
        .map(|at| u32::from_str_radix(hex.get(at * 8..at * 8 + 8)?, 16).ok())
        .map(|word| word.map(u32::to_ne_bytes))
        .collect::<Option<_>>()?;
    let bytes = words.concat();
    if let Ok(four) = <[u8; 4]>::try_from(bytes.as_slice()) {
        return Some(Ipv4Addr::from(four).into());
    }
    let sixteen = <[u8; 16]>::try_from(bytes.as_slice()).ok()?;
    Some(Ipv6Addr::from(sixteen).to_canonical())
}

/// The socket that a line of `/proc/net/tcp` says waits for connections: its inode, address and port.
pub(crate) fn listening(line: &str) -> Option<(String, IpAddr, u16)> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if *fields.get(3)? != LISTENS {
        return None;
    }
    let (ip, port) = fields.get(1)?.split_once(':')?;
    let inode = (*fields.get(9)?).to_owned();
    Some((inode, address(ip)?, u16::from_str_radix(port, 16).ok()?))
}

#[cfg(test)]
mod tests {
    use super::Entry;

    #[cfg(target_endian = "little")]
    #[test]
    fn a_socket_that_listens_is_read_with_its_address_and_a_connection_is_not() {
        let line = "   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 4242 1 0 100 0 0 10 0";
        assert_eq!(
            super::listening(line),
            Some((
                "4242".into(),
                "127.0.0.1".parse().expect("an address"),
                8080
            ))
        );
        let six = line.replace("0100007F", "00000000000000000000000001000000");
        assert_eq!(
            super::listening(&six).map(|(_, ip, _)| ip),
            Some("::1".parse().expect("an address"))
        );
        assert_eq!(super::listening(&line.replace(" 0A ", " 01 ")), None);
    }

    #[test]
    fn a_process_is_read_whatever_its_name_holds() {
        let stat = "4242 (my (odd) cli) S 1 4242 4242 0 -1 4194560 1057 0 0 0 12 3 0 0 20 0 11 0 918273 1112 270 1844 1 1 0\n";
        let read = Entry {
            name: "my (odd) cli".to_owned(),
            state: "S".to_owned(),
            parent: 1,
            group: 4242,
            cpu: 15,
            began: 918_273,
        };
        assert_eq!(Entry::parse(stat), Some(read));
        assert_eq!(Entry::parse(""), None);
    }
}
