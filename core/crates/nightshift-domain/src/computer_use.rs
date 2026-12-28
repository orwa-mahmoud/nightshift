//! What a shift uses of the computer: the memory, the processor and the disk its processes and
//! folders take, and its agents at work, sampled while it runs. A figure that could not be read is
//! absent, never zero. The record stays small: once it is full, neighbouring samples become one
//! that keeps the highest of each figure, so it covers the whole run and loses no peak.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::bytes::{self, size};

/// The most samples a record holds.
pub const MOST_SAMPLES: usize = 720;

/// How long after one sample the next still tells what the processor did between them, and how long
/// a sample tells what is used now, in milliseconds: over a longer gap nothing was watching.
pub const GAP: i64 = 5 * 60 * 1000;

/// What a record writes for a figure that could not be read.
const ABSENT: &str = "-";

/// The figures of one moment, or the highest of many; each absent when it could not be read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Figures {
    /// The memory the shift's processes hold, in bytes.
    pub memory: Option<u64>,
    /// The processor time they used for the time that passed, in hundredths of a core.
    pub processor: Option<u32>,
    /// The shift's folder and its worktrees, in bytes.
    pub disk: Option<u64>,
    /// The agents at work.
    pub agents: Option<u32>,
}

impl Figures {
    /// The higher of each figure.
    #[must_use]
    pub fn highest(self, other: Self) -> Self {
        Self {
            memory: self.memory.max(other.memory),
            processor: self.processor.max(other.processor),
            disk: self.disk.max(other.disk),
            agents: self.agents.max(other.agents),
        }
    }

    /// The processor figure as cores in use: 1.5 is one and a half cores.
    #[must_use]
    pub fn cores(&self) -> Option<f64> {
        cores(self.processor)
    }
}

/// Hundredths of a core as cores.
fn cores(processor: Option<u32>) -> Option<f64> {
    processor.map(|hundredths| f64::from(hundredths) / 100.0)
}

/// A figure in words, or that it could not be read.
fn told(figure: Option<String>) -> String {
    figure.unwrap_or_else(|| "could not be read".to_owned())
}

fn cores_told(processor: Option<u32>) -> String {
    told(cores(processor).map(|cores| format!("{cores:.1} cores")))
}

/// The figures as a person reads them: `memory 2.1 GB, processor 1.5 cores, disk 3.4 GB, agents 3`.
impl std::fmt::Display for Figures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "memory {}, processor {}, disk {}, agents {}",
            told(self.memory.map(bytes::memory)),
            cores_told(self.processor),
            told(self.disk.map(size)),
            told(self.agents.map(|agents| agents.to_string())),
        )
    }
}

/// What several running shifts use together. The disk is not among it: shifts of one project share
/// folders, so their figures do not add up to what they fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Together {
    /// In bytes.
    pub memory: Option<u64>,
    /// In hundredths of a core.
    pub processor: Option<u32>,
    pub agents: Option<u32>,
    /// One of them counts memory that programs share in each of them, so they take less than this.
    pub memory_at_most: bool,
}

impl Together {
    /// The processor figure as cores in use, as [`Figures::cores`] gives it.
    #[must_use]
    pub fn cores(&self) -> Option<f64> {
        cores(self.processor)
    }
}

/// As the figures of one shift read: `memory 2.1 GB, processor 1.5 cores, agents 3`.
impl std::fmt::Display for Together {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "memory {}, processor {}, agents {}",
            told(self.memory.map(|memory| {
                let amount = bytes::memory(memory);
                if self.memory_at_most {
                    format!("at most {amount}")
                } else {
                    amount
                }
            })),
            cores_told(self.processor),
            told(self.agents.map(|agents| agents.to_string())),
        )
    }
}

/// The figures of `each` running shift added together, one absent when nothing tells what it uses
/// now. A figure that one of them lacks is absent, since the sum would leave that shift out. `None`
/// when nothing tells it of any. `shared_in_each` says that one of them counts memory programs share
/// in each of them.
#[must_use]
pub fn together(each: &[Option<Figures>], shared_in_each: bool) -> Option<Together> {
    if each.iter().all(Option::is_none) {
        return None;
    }
    let all: Vec<Figures> = each.iter().map(|one| one.unwrap_or_default()).collect();
    let memory: Option<u64> = all.iter().map(|one| one.memory).sum();
    Some(Together {
        memory,
        memory_at_most: shared_in_each && memory.is_some(),
        processor: all.iter().map(|one| one.processor).sum(),
        agents: all.iter().map(|one| one.agents).sum(),
    })
}

/// What the shift used at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// When, in milliseconds since 1970.
    pub at: i64,
    pub figures: Figures,
    /// At least one of the agents ran inside a session of its host, whose memory it shares.
    pub inside_session: bool,
}

impl Sample {
    /// Its line in the record: the moment, the four figures and whether an agent ran inside a
    /// session, tab separated.
    #[must_use]
    pub fn line(&self) -> String {
        let told = |figure: Option<u64>| {
            figure.map_or_else(|| ABSENT.to_owned(), |number| number.to_string())
        };
        let Figures {
            memory,
            processor,
            disk,
            agents,
        } = self.figures;
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            self.at,
            told(memory),
            told(processor.map(u64::from)),
            told(disk),
            told(agents.map(u64::from)),
            u8::from(self.inside_session)
        )
    }

    /// The sample a line of the record holds; `None` for one that was cut short or is no sample.
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let fields: Vec<&str> = line.trim_end().split('\t').collect();
        let [at, memory, processor, disk, agents, inside] = fields.as_slice() else {
            return None;
        };
        Some(Self {
            at: at.parse().ok()?,
            figures: Figures {
                memory: memory.parse().ok(),
                processor: processor.parse().ok(),
                disk: disk.parse().ok(),
                agents: agents.parse().ok(),
            },
            inside_session: match *inside {
                "0" => false,
                "1" => true,
                _ => return None,
            },
        })
    }

    /// Whether it still tells at `at`, in milliseconds since 1970, what is used then.
    #[must_use]
    pub fn is_fresh(&self, at: i64) -> bool {
        (0..=GAP).contains(&(at - self.at))
    }

    /// This one and a later neighbour as one sample, from when this one was taken.
    fn joined(self, later: &Self) -> Self {
        Self {
            at: self.at,
            figures: self.figures.highest(later.figures),
            inside_session: self.inside_session || later.inside_session,
        }
    }
}

/// The samples of a record, in the order they were taken.
#[must_use]
pub fn samples(record: &str) -> Vec<Sample> {
    record.lines().filter_map(Sample::parse).collect()
}

/// The newest sample of a record, found from its end.
#[must_use]
pub fn newest(record: &str) -> Option<Sample> {
    record.lines().rev().find_map(Sample::parse)
}

/// `samples` as a record holds them.
#[must_use]
pub fn record(samples: &[Sample]) -> String {
    samples.iter().map(Sample::line).collect()
}

/// The highest of each figure over `samples`; `None` when there are none.
#[must_use]
pub fn highest(samples: &[Sample]) -> Option<Figures> {
    samples
        .iter()
        .map(|sample| sample.figures)
        .reduce(Figures::highest)
}

/// Whether agents were at work in some of `samples` that have no memory, though others have it: the
/// highest of the others may not be the highest there was.
#[must_use]
pub fn memory_read_in_part(samples: &[Sample]) -> bool {
    let is_read = |sample: &Sample| sample.figures.memory.is_some();
    let at_work = |sample: &Sample| sample.figures.agents.is_some_and(|agents| agents > 0);
    samples.iter().any(is_read) && samples.iter().any(|s| !is_read(s) && at_work(s))
}

/// `samples` made half as many once they are more than a record holds; `None` while they fit. The
/// time they cover is cut into even stretches and the neighbours in one stretch are joined, so
/// the start of a long run is told as finely as its end. The newest one stays as it is.
#[must_use]
pub fn thinned(samples: &[Sample]) -> Option<Vec<Sample>> {
    let (newest, older) = samples
        .split_last()
        .filter(|_| samples.len() > MOST_SAMPLES)?;
    let from = older.iter().map(|sample| sample.at).min()?;
    let to = older.iter().map(|sample| sample.at).max()?;
    let stretches = i64::try_from(MOST_SAMPLES / 2).ok()?;
    let length = (to - from) / stretches + 1;
    let stretch = |sample: &Sample| (sample.at - from) / length;
    let mut kept: Vec<Sample> = Vec::new();
    for sample in older {
        match kept.last_mut() {
            Some(last) if stretch(last) == stretch(sample) => *last = last.joined(sample),
            _ => kept.push(*sample),
        }
    }
    kept.push(*newest);
    Some(kept)
}

/// One process of a shift, as the system lists it; what it does not tell is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    /// The memory it holds, in bytes.
    pub memory: Option<u64>,
    /// The processor time it used since it started, in hundredths of a second.
    pub spent: Option<i64>,
    /// How long ago it started, in seconds.
    pub age: Option<i64>,
}

/// The memory of `processes` together; `None` when there are none, or one of them could not be
/// read: a part of the sum would read as the whole.
#[must_use]
pub fn memory(processes: &[Process]) -> Option<u64> {
    if processes.is_empty() {
        return None;
    }
    processes.iter().map(|process| process.memory).sum()
}

/// What one sample leaves for the next: when it was taken, the processor time each process had
/// used by then, and the disk, which is measured more rarely than the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    /// When, in milliseconds since 1970; 0 before the first sample.
    pub at: i64,
    /// The processor time of each process by its id, in hundredths of a second.
    pub spent: BTreeMap<u32, i64>,
    /// The disk as it was last measured, in bytes.
    pub disk: Option<u64>,
    /// When the disk is due to be measured again, in milliseconds since 1970.
    pub disk_due: i64,
}

/// The names of a reading's lines, `name=value`; a process's line ends its name with the id.
const AT: &str = "at";
const DISK: &str = "disk";
const DISK_DUE: &str = "diskDue";
const SPENT: &str = "spent.";

impl Reading {
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = format!("{AT}={}\n{DISK_DUE}={}\n", self.at, self.disk_due);
        if let Some(disk) = self.disk {
            put!(out, "{DISK}={disk}\n");
        }
        for (pid, spent) in &self.spent {
            put!(out, "{SPENT}{pid}={spent}\n");
        }
        out
    }

    /// The reading `text` holds; a line it does not know, or one that was cut short, is left out.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut reading = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match name {
                AT => reading.at = value.parse().unwrap_or_default(),
                DISK => reading.disk = value.parse().ok(),
                DISK_DUE => reading.disk_due = value.parse().unwrap_or_default(),
                _ => {
                    let pid = name.strip_prefix(SPENT).and_then(|pid| pid.parse().ok());
                    if let Some((pid, spent)) = pid.zip(value.parse().ok()) {
                        reading.spent.insert(pid, spent);
                    }
                }
            }
        }
        reading
    }

    /// Whether a sample taken at `at` can tell what the processor did since this reading.
    #[must_use]
    pub fn tells(&self, at: i64) -> bool {
        (1..=GAP).contains(&(at - self.at))
    }

    /// The processor time `processes` used since this reading, for the time that passed until `at`,
    /// in hundredths of a core. `None` when there are none, when one of them could not be read, and
    /// when this reading tells nothing of that moment.
    #[must_use]
    pub fn processor(&self, at: i64, processes: &[Process]) -> Option<u32> {
        if processes.is_empty() || !self.tells(at) {
            return None;
        }
        let passed = at - self.at;
        let used = processes
            .iter()
            .map(|process| self.used(process, passed))
            .sum::<Option<i64>>()?;
        u32::try_from(used * 1000 / passed).ok()
    }

    /// The processor time `process` used in the `passed` milliseconds since this reading.
    fn used(&self, process: &Process, passed: i64) -> Option<i64> {
        let spent = process.spent?;
        // One that started since, though an ended one may have had its id.
        if process.age.is_some_and(|age| age * 1000 < passed) {
            return Some(spent);
        }
        match self.spent.get(&process.pid) {
            Some(before) => Some((spent - before).max(0)),
            // It ran before and is the shift's only now: what it used until now is not.
            None => process.age.map(|_| 0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF_A_MINUTE: i64 = 30_000;

    fn sample(at: i64, memory: Option<u64>) -> Sample {
        Sample {
            at,
            figures: Figures {
                memory,
                processor: Some(150),
                disk: None,
                agents: Some(2),
            },
            inside_session: false,
        }
    }

    fn process(pid: u32, spent: i64, age: i64) -> Process {
        Process {
            pid,
            memory: Some(1_000),
            spent: Some(spent),
            age: Some(age),
        }
    }

    #[test]
    fn a_figure_that_could_not_be_read_stays_absent_in_the_record() {
        let taken = [sample(1, None), sample(2, Some(7))];
        let read = samples(&record(&taken));
        assert_eq!(read, taken);
        assert_eq!(highest(&read[..1]).and_then(|f| f.memory), None);
        assert_eq!(highest(&read).and_then(|f| f.disk), None);
        assert_eq!(highest(&[]), None);
    }

    #[test]
    fn a_line_cut_short_is_no_sample() {
        let taken = sample(1_797_000_000_000, Some(2_147_483_648));
        let whole = taken.line();
        let record = format!("{whole}{}", &whole[..whole.len() - 6]);
        assert_eq!(samples(&record).len(), 1);
        assert_eq!(newest(&record), Some(taken));
    }

    #[test]
    fn running_shifts_add_up_and_a_figure_one_of_them_lacks_is_no_sum() {
        let (one, other) = (sample(1, Some(5)).figures, sample(1, Some(9)).figures);
        let both = together(&[Some(one), Some(other)], true).expect("both tell");
        assert_eq!(both.memory, Some(14));
        assert!(both.memory_at_most);
        assert_eq!(both.processor, Some(300));
        assert_eq!(both.agents, Some(4));

        let unread =
            together(&[Some(one), Some(sample(1, None).figures)], true).expect("both tell");
        assert_eq!((unread.memory, unread.agents), (None, Some(4)));
        assert!(!unread.memory_at_most);
        let silent = together(&[Some(one), None], false).expect("one tells");
        assert_eq!((silent.memory, silent.agents), (None, None));
        assert_eq!(together(&[None], false), None);
        assert_eq!(together(&[], false), None);
    }

    #[test]
    fn a_long_run_keeps_its_peak_its_start_and_its_newest_sample() {
        let mut kept: Vec<Sample> = Vec::new();
        let last = 10_000_i64;
        for n in 0..=last {
            let memory = if n == 4_321 { 9_000 } else { 1_000 };
            kept.push(sample(n * HALF_A_MINUTE, Some(memory)));
            if let Some(fewer) = thinned(&kept) {
                kept = fewer;
            }
            assert!(kept.len() <= MOST_SAMPLES, "{} at {n}", kept.len());
        }
        assert_eq!(highest(&kept).and_then(|f| f.memory), Some(9_000));
        assert_eq!(kept.first().map(|s| s.at), Some(0));
        assert_eq!(kept.last().map(|s| s.at), Some(last * HALF_A_MINUTE));
        // The first half of the run does not shrink to a few samples.
        let middle = last / 2 * HALF_A_MINUTE;
        let early = kept.iter().filter(|s| s.at < middle).count();
        assert!(early * 5 > kept.len(), "{early} of {}", kept.len());
    }

    #[test]
    fn a_part_of_the_memory_is_never_told_as_the_whole() {
        let known = process(1, 0, 60);
        let hidden = Process {
            memory: None,
            ..known
        };
        assert_eq!(memory(&[known, known]), Some(2_000));
        assert_eq!(memory(&[known, hidden]), None);
        assert_eq!(memory(&[]), None);
    }

    #[test]
    fn the_processor_counts_what_was_used_between_two_samples() {
        let before = Reading {
            at: 1_000_000,
            spent: BTreeMap::from([(10, 50_000), (11, 90_000)]),
            ..Reading::default()
        };
        let at = before.at + HALF_A_MINUTE;
        // 30 seconds of one core by a process that ran before.
        let working = process(10, 53_000, 900);
        assert_eq!(before.processor(at, &[working]), Some(100));
        // One that started since counts whole, also when its id was an ended process's.
        let started = process(11, 1_500, 12);
        assert_eq!(before.processor(at, &[working, started]), Some(150));
        // One that ran for hours before it became the shift's brings none of that along.
        let joined = process(12, 720_000, 9_000);
        assert_eq!(before.processor(at, &[working, joined]), Some(100));
        // Nothing was watching: the time in between is not told as idle.
        assert_eq!(before.processor(at + GAP, &[working]), None);
        assert_eq!(Reading::default().processor(at, &[working]), None);
    }

    #[test]
    fn a_reading_comes_back_as_it_was_left() {
        let reading = Reading {
            at: 1_797_000_000_000,
            spent: BTreeMap::from([(10, 5), (4_000_000, 7)]),
            disk: Some(12),
            disk_due: 1_797_000_600_000,
        };
        assert_eq!(Reading::parse(&reading.text()), reading);
        assert_eq!(Reading::parse(""), Reading::default());
    }
}
