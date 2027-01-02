//! Reading a file that grows for as long as a session lasts, such as a host's transcript, which
//! reaches hundreds of megabytes: what was added to it, or its lines one by one from either end,
//! and never the whole of it at once. A record that its agent packed reads as it was before. Undecodable
//! bytes are replaced.

use crate::system::agent_records::{self, OpenRecord};
use std::io::{self, BufRead as _, BufReader, Read as _, Seek as _, SeekFrom};
use std::path::Path;

/// How much is read at a time on the way back from the end, at least.
const BLOCK: usize = 256 * 1024;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What the file holds past its first `from` bytes, as it is now.
///
/// # Errors
/// The file cannot be read.
pub fn added(path: &Path, from: u64) -> io::Result<Vec<u8>> {
    let mut file = agent_records::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// What `read` makes of the lines, the first one first. It may stop before the last.
///
/// # Errors
/// The file, or a line `read` came to, cannot be read.
pub fn first_to_last<T>(
    path: &Path,
    read: impl FnOnce(&mut dyn Iterator<Item = String>) -> T,
) -> io::Result<T> {
    let lines = BufReader::new(agent_records::open(path)?)
        .split(b'\n')
        .map(|line| line.map(|bytes| text(&bytes)));
    unless_it_fails(lines, read)
}

/// What `read` makes of the lines, the last one first. Only what it comes to is read from the disk.
///
/// # Errors
/// As [`first_to_last`].
pub fn last_to_first<T>(
    path: &Path,
    read: impl FnOnce(&mut dyn Iterator<Item = String>) -> T,
) -> io::Result<T> {
    unless_it_fails(
        Backwards::open(agent_records::open(path)?, None)?.map(|line| Ok(line?.text)),
        read,
    )
}

/// A line with where it stands in its file.
#[derive(Debug, PartialEq, Eq)]
pub struct Placed {
    /// The byte it begins at.
    pub at: u64,
    pub text: String,
}

/// What `read` makes of the lines of `file` before the byte `end`, or before its end, the last one
/// first. Only what it comes to is read from the disk.
///
/// # Errors
/// As [`first_to_last`].
pub fn back_from<T>(
    file: Box<dyn OpenRecord>,
    end: Option<u64>,
    read: impl FnOnce(&mut dyn Iterator<Item = Placed>) -> T,
) -> io::Result<T> {
    unless_it_fails(Backwards::open(file, end)?, read)
}

/// What `read` makes of `lines`, or the error it met: `read` sees the lines end there.
fn unless_it_fails<T, L>(
    lines: impl Iterator<Item = io::Result<L>>,
    read: impl FnOnce(&mut dyn Iterator<Item = L>) -> T,
) -> io::Result<T> {
    let mut failed = None;
    let mut whole = lines.map_while(|line| line.map_err(|e| failed = Some(e)).ok());
    let made = read(&mut whole);
    drop(whole);
    failed.map_or(Ok(made), Err)
}

/// The lines of a file from its end.
struct Backwards {
    file: Box<dyn OpenRecord>,
    /// Where `held` begins in the file.
    at: u64,
    /// What is read and not given yet.
    held: Vec<u8>,
    /// How much of the end of `held` holds no line break.
    searched: usize,
    is_over: bool,
}

impl Backwards {
    fn open(mut file: Box<dyn OpenRecord>, end: Option<u64>) -> io::Result<Self> {
        let size = file.seek(SeekFrom::End(0))?;
        let at = end.map_or(size, |end| end.min(size));
        let mut lines = Self {
            file,
            at,
            held: Vec::new(),
            searched: 0,
            is_over: at == 0,
        };
        lines.hold_more()?;
        // The break that ends the last line begins no other.
        if lines.held.last() == Some(&b'\n') {
            lines.held.pop();
        }
        Ok(lines)
    }

    /// Reads what is before the part held: a block, or as much again for a line longer than one.
    fn hold_more(&mut self) -> io::Result<()> {
        let size = self.at.min(BLOCK.max(self.held.len()) as u64);
        self.at -= size;
        self.file.seek(SeekFrom::Start(self.at))?;
        let mut held = Vec::new();
        self.file.by_ref().take(size).read_to_end(&mut held)?;
        held.append(&mut self.held);
        self.held = held;
        Ok(())
    }

    fn line(&mut self) -> io::Result<Placed> {
        loop {
            let unsearched = self.held.len() - self.searched;
            if let Some(end) = self.held[..unsearched].iter().rposition(|b| *b == b'\n') {
                let line = Placed {
                    at: self.at + end as u64 + 1,
                    text: text(&self.held[end + 1..]),
                };
                self.held.truncate(end);
                self.searched = 0;
                return Ok(line);
            }
            if self.at == 0 {
                self.is_over = true;
                return Ok(Placed {
                    at: 0,
                    text: text(&self.held),
                });
            }
            self.searched = self.held.len();
            self.hold_more()?;
        }
    }
}

impl Iterator for Backwards {
    type Item = io::Result<Placed>;

    fn next(&mut self) -> Option<Self::Item> {
        (!self.is_over).then(|| self.line())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::{added, agent_records, back_from, first_to_last, last_to_first, BLOCK};

    fn file(name: &str, holds: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("ns-growing-{name}-{}", std::process::id()));
        fs::write(&path, holds).expect("the file is written");
        path
    }

    /// The lines from both ends, those from the last one turned round.
    fn both(path: &std::path::Path) -> (Vec<String>, Vec<String>) {
        let forwards = first_to_last(path, |lines| lines.collect()).expect("it reads");
        let mut backwards: Vec<String> =
            last_to_first(path, |lines| lines.collect()).expect("it reads");
        backwards.reverse();
        (forwards, backwards)
    }

    #[test]
    fn the_lines_are_the_same_from_either_end() {
        // Lines that end inside a block, on its edge and blocks later, with letters of two bytes.
        let long = "é".repeat(BLOCK);
        let edge = "x".repeat(BLOCK - 1);
        for holds in [
            String::new(),
            "\n".to_owned(),
            "one".to_owned(),
            "one\n\ntwo\r\n".to_owned(),
            format!("one\n{long}\n{edge}\ntwo"),
            format!("{long}\n{edge}\n"),
        ] {
            let path = file("ends", holds.as_bytes());
            let expected: Vec<&str> = holds.split_terminator('\n').collect();
            let (forwards, backwards) = both(&path);
            assert!(forwards == expected, "forwards, {} bytes", holds.len());
            assert!(backwards == expected, "backwards, {} bytes", holds.len());
            fs::remove_file(path).expect("the file goes");
        }
    }

    #[test]
    fn the_lines_before_a_place_are_read_with_where_they_begin() {
        let path = file("before", b"one\ntwo\nthree\n");
        let before = |end| {
            let file = agent_records::open(&path).expect("it opens");
            back_from(file, end, |lines| {
                lines.map(|line| (line.at, line.text)).collect::<Vec<_>>()
            })
            .expect("it reads")
        };
        let [one, two, three] = [(0, "one"), (4, "two"), (8, "three")]
            .map(|(at, text): (u64, &str)| (at, text.to_owned()));
        assert_eq!(before(None), [three, two.clone(), one.clone()]);
        assert_eq!(before(Some(8)), [two, one]);
        assert_eq!(before(Some(0)), []);
        fs::remove_file(path).expect("the file goes");
    }

    #[test]
    fn what_was_added_is_read_alone() {
        let path = file("added", b"one\ntwo\n");
        assert_eq!(added(&path, 4).expect("it reads"), b"two\n");
        assert_eq!(added(&path, 8).expect("it reads"), b"");
        fs::remove_file(path).expect("the file goes");
    }
}
