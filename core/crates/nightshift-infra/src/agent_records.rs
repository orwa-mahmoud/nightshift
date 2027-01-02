//! The adapter for the records that agents write of their conversations. Codex packs an old one with
//! Zstandard, which can only be unpacked from its beginning on.

use std::collections::VecDeque;
use std::fmt::Display;
use std::fs::File;
use std::io::{self, BufRead as _, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use nightshift_domain::codex_rollout::is_packed;
use nightshift_domain::ports::agent_records::{AgentRecords, OpenRecord};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};

/// How much of what was unpacked last is held, in bytes, so that the end of a record is read backwards
/// without unpacking it again.
const HELD: usize = 16 * 1024 * 1024;
/// How much is unpacked at a time, in bytes.
const CHUNK: usize = 64 * 1024;

/// The records on the disk.
pub struct Records;

impl AgentRecords for Records {
    fn open(&self, path: &Path) -> io::Result<Box<dyn OpenRecord>> {
        open(path)
    }
}

/// The record at `path`, which reads the same packed or not.
pub(crate) fn open(path: &Path) -> io::Result<Box<dyn OpenRecord>> {
    let file = File::open(path)?;
    if is_packed(path) {
        return Ok(Box::new(Unpacked::new(file, HELD)?));
    }
    Ok(Box::new(file))
}

fn not_unpacked(why: &dyn Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("the packed record is damaged or cut short: {why}"),
    )
}

/// A packed file, unpacked from its beginning to its end.
struct Packed {
    source: BufReader<File>,
    decoder: FrameDecoder,
}

impl Packed {
    fn new(file: File) -> io::Result<Self> {
        let mut packed = Self {
            source: BufReader::with_capacity(CHUNK, file),
            decoder: FrameDecoder::new(),
        };
        packed.begin_frame()?;
        Ok(packed)
    }

    fn begin_frame(&mut self) -> io::Result<()> {
        self.decoder
            .reset(&mut self.source)
            .map_err(|e| not_unpacked(&e))
    }

    fn start_again(&mut self) -> io::Result<()> {
        self.source.rewind()?;
        self.begin_frame()
    }

    /// Whether what was unpacked is what was packed, as far as the file says.
    fn check(&self) -> io::Result<()> {
        let told = self.decoder.get_checksum_from_data();
        if told.is_some() && told != self.decoder.get_calculated_checksum() {
            return Err(not_unpacked(&"its checksum does not match"));
        }
        Ok(())
    }

    /// Unpacks the next bytes into `into`, and says how many; none at the end.
    fn unpack(&mut self, into: &mut [u8]) -> io::Result<usize> {
        loop {
            let read = self.decoder.read(into)?;
            if read > 0 {
                return Ok(read);
            }
            if !self.decoder.is_finished() {
                self.decoder
                    .decode_blocks(&mut self.source, BlockDecodingStrategy::UptoBlocks(1))
                    .map_err(|e| not_unpacked(&e))?;
                continue;
            }
            self.check()?;
            // A file may hold one packed part after another.
            if self.source.fill_buf()?.is_empty() {
                return Ok(0);
            }
            self.begin_frame()?;
        }
    }
}

/// A packed record that reads as the file it was packed from. Going on is cheap, and so is going back in
/// what is held; going further back unpacks it from the beginning.
struct Unpacked {
    packed: Packed,
    chunk: Vec<u8>,
    /// The last of what was unpacked, which ends at the place `unpacked`.
    held: VecDeque<u8>,
    holds: usize,
    unpacked: u64,
    /// How long it is, once its end was seen.
    size: Option<u64>,
    /// Where the next read begins.
    at: u64,
}

impl Unpacked {
    /// The record in `file`, which holds `holds` bytes of what it unpacked last.
    fn new(file: File, holds: usize) -> io::Result<Self> {
        Ok(Self {
            packed: Packed::new(file)?,
            chunk: vec![0; CHUNK],
            held: VecDeque::new(),
            holds,
            unpacked: 0,
            size: None,
            at: 0,
        })
    }

    /// Where what is held begins.
    fn held_from(&self) -> u64 {
        self.unpacked - self.held.len() as u64
    }

    /// Unpacks a little more. Whether there was any.
    fn go_on(&mut self) -> io::Result<bool> {
        let read = self.packed.unpack(&mut self.chunk)?;
        if read == 0 {
            self.size = Some(self.unpacked);
            return Ok(false);
        }
        self.held.extend(&self.chunk[..read]);
        self.held
            .drain(..self.held.len().saturating_sub(self.holds));
        self.unpacked += read as u64;
        Ok(true)
    }

    fn size(&mut self) -> io::Result<u64> {
        loop {
            if let Some(size) = self.size {
                return Ok(size);
            }
            self.go_on()?;
        }
    }
}

impl Read for Unpacked {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if into.is_empty() {
            return Ok(0);
        }
        if self.at < self.held_from() {
            self.packed.start_again()?;
            self.held.clear();
            self.unpacked = 0;
        }
        while self.at >= self.unpacked {
            if !self.go_on()? {
                return Ok(0);
            }
        }
        let from = usize::try_from(self.at - self.held_from()).map_err(io::Error::other)?;
        let (first, second) = self.held.as_slices();
        let there = first
            .get(from..)
            .filter(|rest| !rest.is_empty())
            .unwrap_or_else(|| &second[from - first.len()..]);
        let read = there.len().min(into.len());
        into[..read].copy_from_slice(&there[..read]);
        self.at += read as u64;
        Ok(read)
    }
}

impl Seek for Unpacked {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let place = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
            SeekFrom::End(by) => self.size()?.checked_add_signed(by),
        };
        self.at = place.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "a place before the beginning of the record",
            )
        })?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::io::{self, Read as _, Seek as _, SeekFrom};
    use std::path::PathBuf;

    use ruzstd::encoding::{compress_to_vec, CompressionLevel};

    use super::{Unpacked, CHUNK};

    /// A record long enough to be unpacked in many parts.
    fn lines() -> Vec<u8> {
        (0..40_000)
            .flat_map(|n: u32| {
                format!("{{\"n\":{n},\"m\":{}}}\n", n.wrapping_mul(7919)).into_bytes()
            })
            .collect()
    }

    fn packed(bytes: &[u8]) -> Vec<u8> {
        compress_to_vec(bytes, CompressionLevel::Fastest)
    }

    /// What `read` makes of a file that holds `bytes`.
    fn of_file<T>(name: &str, bytes: &[u8], read: impl FnOnce(File) -> T) -> T {
        let path: PathBuf =
            std::env::temp_dir().join(format!("ns-packed-{name}-{}", std::process::id()));
        fs::write(&path, bytes).expect("the file is written");
        let made = read(File::open(&path).expect("the file opens"));
        fs::remove_file(&path).expect("the file goes");
        made
    }

    fn whole(file: File) -> io::Result<Vec<u8>> {
        let mut read = Vec::new();
        Unpacked::new(file, CHUNK)?.read_to_end(&mut read)?;
        Ok(read)
    }

    #[test]
    fn a_packed_record_reads_as_it_was_from_every_place() {
        let plain = lines();
        of_file("places", &packed(&plain), |file| {
            let mut record = Unpacked::new(file, CHUNK).expect("it opens");
            let size = record.seek(SeekFrom::End(0)).expect("it has an end");
            assert_eq!(size, plain.len() as u64);
            // Near the end, then at the beginning, which is held no more, then past it again.
            for from in [plain.len() - 100, 0, 3 * CHUNK + 5, CHUNK] {
                record
                    .seek(SeekFrom::Start(from as u64))
                    .expect("it goes there");
                let mut part = Vec::new();
                record
                    .by_ref()
                    .take(1000)
                    .read_to_end(&mut part)
                    .expect("it reads");
                let to = plain.len().min(from + 1000);
                assert!(part == plain[from..to], "from {from}");
            }
        });
    }

    #[test]
    fn a_record_packed_in_two_parts_reads_to_its_end() {
        let plain = lines();
        let (one, two) = plain.split_at(plain.len() / 3);
        let both = [packed(one), packed(two)].concat();
        let read = of_file("parts", &both, whole).expect("it reads");
        assert!(read == plain);
    }

    #[test]
    fn a_packed_record_that_is_cut_short_or_changed_is_an_error_and_not_a_shorter_one() {
        let good = packed(&lines());
        let mut changed = good.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        for (name, bytes) in [
            ("empty", &b""[..]),
            ("cut", &good[..good.len() / 2]),
            ("changed", &changed[..]),
        ] {
            let why = of_file(name, bytes, whole).expect_err(name);
            assert_eq!(why.kind(), io::ErrorKind::InvalidData, "{name}: {why}");
        }
    }
}
