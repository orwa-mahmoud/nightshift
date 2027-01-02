//! When a shift was worked and when it was paused, read from its usage records: the first mark is
//! its start, a pause with one of the reasons below is the shift leaving its work, and the first
//! tool call after it is the shift going on. A usage limit inside a session is no pause of the
//! shift. Where no record names the moment the work went on, the sessions open through the pause
//! say how long it lasted.

use crate::pauses::{Reading, Records};
use crate::session_spend::{self, Spend};

/// Why a shift left its work with items still to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseWhy {
    /// The owner stopped it.
    Owner,
    /// Its deadline passed.
    Deadline,
    /// It stood still for as long as the owner allows.
    Stalled,
    /// What is left was halted by its budget.
    Budget,
    /// Its session ended without anyone stopping it, and a later Start found it so.
    BrokeOff,
    /// Nothing worked on it: the computer slept, or the session sat still.
    Quiet,
}

impl PauseWhy {
    const ALL: [Self; 6] = [
        Self::Owner,
        Self::Deadline,
        Self::Stalled,
        Self::Budget,
        Self::BrokeOff,
        Self::Quiet,
    ];

    /// The reason as the pauses file records it, and as receipts repeat it.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::Owner => "owner stop-work",
            Self::Deadline => "the deadline passed",
            Self::Stalled => "no progress was made",
            Self::Budget => "what is left reached its budget",
            Self::BrokeOff => "the shift broke off here and Start resumed it",
            Self::Quiet => "nothing worked on it: the computer slept, or the session sat still",
        }
    }

    /// The reason as a page about the shift says it.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Owner => "stopped by the owner",
            Self::Deadline | Self::Stalled | Self::Budget | Self::Quiet => self.reason(),
            Self::BrokeOff => "the session ended before the work did",
        }
    }

    /// The contract's key for the reason.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Deadline => "deadline",
            Self::Stalled => "stalled",
            Self::Budget => "budget",
            Self::BrokeOff => "brokeOff",
            Self::Quiet => "quiet",
        }
    }

    /// The pause of the shift a recorded reason names; `None` for a gap inside a session.
    #[must_use]
    pub fn parse(reason: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.reason() == reason)
    }
}

/// One pause of the shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pause {
    /// Epoch seconds it began.
    pub from: i64,
    /// Epoch seconds the work went on; `None` while it has not.
    pub to: Option<i64>,
    pub why: PauseWhy,
    /// What the owner said as they stopped it.
    pub said: Option<String>,
    /// Whether the records say how long it lasted. One they do not ends at the first work recorded
    /// after it, which is later than the moment the work went on.
    pub measured: bool,
}

/// One session of a shift: when it ran, and how many of those seconds it says nothing worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stretch {
    pub from: i64,
    pub to: i64,
    pub paused: i64,
}

impl Stretch {
    /// The stretch of each session among the recorded `lines`.
    #[must_use]
    pub fn of_lines(lines: &[&str]) -> Vec<Self> {
        let sessions = lines.iter().filter_map(|line| session_spend::parse(line));
        sessions.filter_map(|session| Self::of(&session)).collect()
    }

    /// The stretch of a session; `None` for one that leaves out when it ran or how long it was
    /// paused.
    #[must_use]
    pub fn of(session: &Spend) -> Option<Self> {
        let whole = |count: Option<u64>| count.and_then(|n| i64::try_from(n).ok());
        Some(Self {
            from: whole(session.started_at)?,
            to: whole(session.ended_at)?,
            paused: whole(session.paused_seconds)?,
        })
    }
}

/// When the work went on after the pause at `from`, and whether the records say so. A pause no
/// resume ends lasted as long as the sessions open through it say they were paused, each for no
/// more than the time it shares with the pause and once only; `sessions` keeps what is left of
/// theirs.
fn went_on(records: &Records, sessions: &mut [Stretch], from: i64) -> (Option<i64>, bool) {
    let to = records.resumed_at(from);
    let Some(seen) = to.filter(|_| !records.names_resume(from)) else {
        return (to, true);
    };
    let until = records.next_pause(from).map_or(seen, |next| next.min(seen));
    let mut stood = 0;
    let mut told = false;
    for session in sessions.iter_mut() {
        let shared = session.to.min(until) - session.from.max(from);
        if shared <= 0 {
            continue;
        }
        let paused = session.paused.min(shared);
        session.paused -= paused;
        stood += paused;
        told = true;
    }
    if told {
        (Some(from + stood.min(until - from)), true)
    } else {
        (to, false)
    }
}

/// A shift's start, its pauses in order, and its end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    pub started: Option<i64>,
    pub pauses: Vec<Pause>,
    /// Epoch seconds it finished; `None` for one that has not.
    pub finished: Option<i64>,
}

/// A line of the pauses file: its epoch, reason and what was said.
fn pause_line(line: &str) -> Option<(i64, PauseWhy, Option<String>)> {
    let mut cells = line.split('\t');
    let at = cells.next()?.parse().ok()?;
    let why = PauseWhy::parse(cells.next()?)?;
    let said = cells.next().filter(|s| !s.is_empty()).map(str::to_owned);
    Some((at, why, said))
}

/// The marks made as an agent closes an item or takes up another. The others are made around the
/// work: as Start arms or resumes the shift, and as the shift leaves its work.
const MARKS_OF_WORK: [&str; 2] = ["tick", "switch"];

/// The last moment the marks and resumes files' text saw an agent at work; `None` when it saw none.
#[must_use]
pub fn last_recorded_work(marks: &str, resumes: &str) -> Option<i64> {
    let at = |line: &str| line.split('\t').next()?.parse::<i64>().ok();
    let of_work = |line: &&str| {
        line.split('\t')
            .nth(3)
            .is_some_and(|kind| MARKS_OF_WORK.contains(&kind))
    };
    marks
        .lines()
        .filter(of_work)
        .chain(resumes.lines())
        .filter_map(at)
        .max()
}

impl History {
    /// Reads the marks, resumes and pauses files' text. `started` stands for a shift whose marks
    /// were not kept, and `finished` is the end of one that is done.
    #[must_use]
    pub fn read(
        marks: &str,
        resumes: &str,
        pauses: &str,
        ends: (Option<i64>, Option<i64>),
    ) -> Self {
        Self::read_beside(marks, resumes, pauses, ends, &[])
    }

    /// [`Self::read`], beside the shift's own `sessions`, which measure a pause that no record of a
    /// resume ends.
    #[must_use]
    pub fn read_beside(
        marks: &str,
        resumes: &str,
        pauses: &str,
        (started, finished): (Option<i64>, Option<i64>),
        sessions: &[Stretch],
    ) -> Self {
        let mut sessions = sessions.to_vec();
        let records = Records::read(
            marks,
            resumes,
            pauses,
            Reading {
                partial_last: true,
                unnamed: None,
            },
        );
        let mut all: Vec<(i64, PauseWhy, Option<String>)> =
            pauses.lines().filter_map(pause_line).collect();
        all.sort_by_key(|(at, _, _)| *at);
        let mut out: Vec<Pause> = Vec::new();
        for (from, why, said) in all {
            let (to, measured) = went_on(&records, &mut sessions, from);
            // A second stop of a shift nobody resumed is the same pause.
            if out.last().is_some_and(|p| p.to.is_none_or(|to| to >= from)) {
                if let Some(last) = out.last_mut() {
                    last.to = to;
                    last.measured = measured;
                }
                continue;
            }
            out.push(Pause {
                from,
                to,
                why,
                said,
                measured,
            });
        }
        Self {
            started: records.first_mark().or(started),
            pauses: out,
            finished,
        }
    }

    /// The pause that has not ended.
    #[must_use]
    pub fn open(&self) -> Option<&Pause> {
        self.pauses.last().filter(|p| p.to.is_none())
    }

    /// Whether the records say how long every pause lasted: only then is the paused time of
    /// [`Self::seconds`] the shift's own, and not more than it.
    #[must_use]
    pub fn is_measured(&self) -> bool {
        self.pauses.iter().all(|p| p.measured)
    }

    /// Seconds from the start to the end, to the open pause, or to `now` while it works, and how
    /// many of them the shift was paused. `None` for a shift that never started.
    #[must_use]
    pub fn seconds(&self, now: i64) -> Option<(i64, i64)> {
        let from = self.started?;
        let end = self
            .open()
            .map(|p| p.from)
            .or(self.finished)
            .unwrap_or(now)
            .max(from);
        let paused = self
            .pauses
            .iter()
            .filter_map(|p| Some((p.from.max(from), p.to?.min(end))))
            .map(|(a, b)| (b - a).max(0))
            .sum();
        Some((end - from, paused))
    }
}

#[cfg(test)]
mod tests {
    use super::{last_recorded_work, History, PauseWhy, Stretch};

    const MARKS: &str = "100\tarm\t\t\t\n200\t1. One\t\ttick\t\n300\t2. Two\t\tpause\t\n900\t\t\tresume\t\n1500\t2. Two\t\tpause\t\n9000\t\t\tresume\t\n";

    #[test]
    fn two_pauses_end_at_the_first_work_after_them() {
        // Stopped twice at 300 and 350; Start at 900 and 9000, the first tool calls after.
        let pauses = "250\tusage limit\n300\towner stop-work\tlunch\n350\towner stop-work\n1500\tthe deadline passed\n";
        let h = History::read(MARKS, "260\n910\n9040\n", pauses, (None, Some(9100)));
        let spans: Vec<_> = h.pauses.iter().map(|p| (p.from, p.to, p.why)).collect();
        assert_eq!(
            spans,
            [
                (300, Some(910), PauseWhy::Owner),
                (1500, Some(9040), PauseWhy::Deadline)
            ]
        );
        assert_eq!(h.pauses[0].said.as_deref(), Some("lunch"));
        assert_eq!(h.seconds(1_000_000), Some((9000, 610 + 7540)));
    }

    #[test]
    fn a_shift_still_paused_counts_up_to_where_it_stopped() {
        let h = History::read(
            MARKS,
            "910\n",
            "300\towner stop-work\n9500\towner stop-work\n",
            (None, None),
        );
        assert_eq!(h.open().map(|p| p.from), Some(9500));
        assert_eq!(h.seconds(1_000_000), Some((9400, 610)));
    }

    #[test]
    fn a_pause_no_resume_ends_lasts_as_long_as_its_sessions_were_paused() {
        // Stopped at 300 and gone on at 700; the only record after it is the tick at 5000 that
        // closed the work, and the session that did that work says it was paused for 400 seconds.
        let marks = "100\tarm\t\t\t\n200\t1. One\t\ttick\t\n310\t2. Two\t\tpause\t\n5000\t2. Two\t\ttick\t\n";
        let pauses = "300\towner stop-work\n";
        let ends = (None, Some(5000));
        let session = |from, to, paused| Stretch { from, to, paused };
        let sessions = [session(200, 310, 10), session(310, 5000, 390)];
        let told = History::read_beside(marks, "", pauses, ends, &sessions);
        assert_eq!(told.pauses[0].to, Some(700));
        assert!(told.is_measured());
        assert_eq!(told.seconds(9000), Some((4900, 400)));
        let untold = History::read(marks, "", pauses, ends);
        assert_eq!(untold.pauses[0].to, Some(5000));
        assert!(!untold.is_measured());
    }

    #[test]
    fn starting_or_stopping_a_shift_is_not_work_on_it() {
        assert_eq!(last_recorded_work(MARKS, ""), Some(200));
        assert_eq!(last_recorded_work(MARKS, "910\n"), Some(910));
        assert_eq!(last_recorded_work("100\tarm\t\t\t\n", ""), None);
    }

    #[test]
    fn a_shift_that_never_started_has_no_time() {
        assert_eq!(History::read("", "", "", (None, None)).seconds(5), None);
    }
}
