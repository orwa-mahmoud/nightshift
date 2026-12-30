//! Reading a file that grows for as long as a session lasts, such as a host's transcript, which
//! reaches hundreds of megabytes: what was added to it, or its lines one by one from either end,
//! and never the whole of it at once. Undecodable bytes are replaced.

use crate::system::fs::File;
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
    let mut file = File::open(path)?;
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
    let lines = BufReader::new(File::open(path)?)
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
    unless_it_fails(Backwards::open(path)?, read)
}

/// What `read` makes of `lines`, or the error it met: `read` sees the lines end there.
fn unless_it_fails<T>(
    lines: impl Iterator<Item = io::Result<String>>,
    read: impl FnOnce(&mut dyn Iterator<Item = String>) -> T,
) -> io::Result<T> {
    let mut failed = None;
    let mut whole = lines.map_while(|line| line.map_err(|e| failed = Some(e)).ok());
    let made = read(&mut whole);
    drop(whole);
    failed.map_or(Ok(made), Err)
}

/// The lines of a file from its end.
struct Backwards {
    file: File,
    /// Where `held` begins in the file.
    at: u64,
    /// What is read and not given yet.
    held: Vec<u8>,
    /// How much of the end of `held` holds no line break.
    searched: usize,
    is_over: bool,
}

impl Backwards {
    fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let at = file.seek(SeekFrom::End(0))?;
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

    fn line(&mut self) -> io::Result<String> {
        loop {
            let unsearched = self.held.len() - self.searched;
            if let Some(end) = self.held[..unsearched].iter().rposition(|b| *b == b'\n') {
                let line = text(&self.held[end + 1..]);
                self.held.truncate(end);
                self.searched = 0;
                return Ok(line);
            }
            if self.at == 0 {
                self.is_over = true;
                return Ok(text(&self.held));
            }
            self.searched = self.held.len();
            self.hold_more()?;
        }
    }
}

impl Iterator for Backwards {
    type Item = io::Result<String>;

    fn next(&mut self) -> Option<Self::Item> {
        (!self.is_over).then(|| self.line())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::{added, first_to_last, last_to_first, BLOCK};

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
    fn what_was_added_is_read_alone() {
        let path = file("added", b"one\ntwo\n");
        assert_eq!(added(&path, 4).expect("it reads"), b"two\n");
        assert_eq!(added(&path, 8).expect("it reads"), b"");
        fs::remove_file(path).expect("the file goes");
    }
}
