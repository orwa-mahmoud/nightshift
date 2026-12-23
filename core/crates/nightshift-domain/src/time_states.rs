//! Where the time went. Every stretch of a worker's time is one state; the records claim stretches,
//! and where claims overlap the stronger wins: owner stop, then usage limit, then interrupted,
//! then blocked, then working. Time no record explains is "no activity recorded", never guessed.
//! Shift elapsed time (the wall clock) and accumulated worker time (the sum over workers) are
//! totalled separately, and no stretch is counted twice in either.

use std::collections::BTreeMap;

/// The state of one stretch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    Working,
    UsageLimit,
    OwnerStop,
    /// The shift left its work with items still to do, and nobody stopped it.
    Paused,
    Interrupted,
    Blocked,
    NoActivity,
}

impl State {
    /// Every state, in the order a legend lists them.
    pub const ALL: [Self; 7] = [
        Self::Working,
        Self::UsageLimit,
        Self::OwnerStop,
        Self::Paused,
        Self::Interrupted,
        Self::Blocked,
        Self::NoActivity,
    ];

    /// How strongly the state wins an overlap.
    #[must_use]
    pub fn rank(self) -> u8 {
        match self {
            Self::OwnerStop | Self::Paused => 5,
            Self::UsageLimit => 4,
            Self::Interrupted => 3,
            Self::Blocked => 2,
            Self::Working => 1,
            Self::NoActivity => 0,
        }
    }

    /// The state's name as receipts and the legend write it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::UsageLimit => "usage limit",
            Self::OwnerStop => "owner stop",
            Self::Paused => "paused",
            Self::Interrupted => "interrupted",
            Self::Blocked => "blocked",
            Self::NoActivity => "no activity recorded",
        }
    }
}

/// A stretch a record establishes: from, to (UNIX seconds), its state and why. An empty worker
/// claims the time of every worker (an owner stop halts them all); a host name claims every worker
/// on that host (`cursor` for `cursor/grok`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    pub from: i64,
    pub to: i64,
    pub state: State,
    pub worker: String,
    pub reason: String,
}

/// One drawn stretch of a worker's time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    pub from: i64,
    pub to: i64,
    pub state: State,
    pub reason: String,
}

/// Whether a claim naming `claimed` covers the lane of `worker`.
fn concerns(claimed: &str, worker: &str) -> bool {
    claimed.is_empty()
        || claimed == worker
        || worker
            .strip_prefix(claimed)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// The reason a stretch nothing explains carries.
pub const UNEXPLAINED: &str = "no record explains this time";

/// The stretches of `worker` from `start` to `end`, each moment in the strongest state a claim
/// gives it, or no activity recorded where no claim covers it; neighbours of one state and reason
/// are joined.
#[must_use]
pub fn lane(claims: &[Claim], worker: &str, start: i64, end: i64) -> Vec<Stretch> {
    if end <= start {
        return Vec::new();
    }
    let mine: Vec<&Claim> = claims
        .iter()
        .filter(|c| c.to > c.from && concerns(&c.worker, worker))
        .filter(|c| c.to > start && c.from < end)
        .collect();
    let mut cuts: Vec<i64> = vec![start, end];
    for c in &mine {
        cuts.push(c.from.clamp(start, end));
        cuts.push(c.to.clamp(start, end));
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<Stretch> = Vec::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let winner = mine
            .iter()
            .filter(|c| c.from <= from && c.to >= to)
            .max_by(|a, b| {
                a.state
                    .rank()
                    .cmp(&b.state.rank())
                    .then(b.from.cmp(&a.from))
            });
        let (state, reason) = winner.map_or((State::NoActivity, UNEXPLAINED.to_owned()), |c| {
            (c.state, c.reason.clone())
        });
        match out.last_mut() {
            Some(last) if last.state == state && last.reason == reason && last.to == from => {
                last.to = to;
            }
            _ => out.push(Stretch {
                from,
                to,
                state,
                reason,
            }),
        }
    }
    out
}

/// One session: who worked it, on which host and model, and from when to when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// The shift or the agent, so two agents of one model are two; empty when the record names none.
    pub worker: String,
    /// `host/model`.
    pub host: String,
    pub from: i64,
    pub to: i64,
}

/// One lane per worker and the host it worked on, over every item it worked: each session claims its
/// worker's time working, and the shift's `claims` lay their states over it. Totals read from these
/// lanes count a worker's moment once, however many items its sessions touched. Sessions whose
/// record names no worker are told apart by their host.
#[must_use]
pub fn worker_lanes(claims: &[Claim], sessions: &[Session]) -> Vec<Vec<Stretch>> {
    let mut workers: BTreeMap<&str, Vec<&Session>> = BTreeMap::new();
    for s in sessions {
        let who = if s.worker.is_empty() {
            &s.host
        } else {
            &s.worker
        };
        workers.entry(who).or_default().push(s);
    }
    let mut lanes = Vec::new();
    for mut own in workers.into_values() {
        own.sort_by_key(|s| (s.from, s.to));
        for on_host in own.chunk_by(|a, b| a.host == b.host) {
            let spans: Vec<(i64, i64)> = on_host.iter().map(|s| (s.from, s.to)).collect();
            let host = &on_host[0].host;
            lanes.push(session_lane(claims, host, &spans, State::Working.label()));
        }
    }
    lanes
}

/// One worker's lane over its sessions' `spans`, from the first start to the last end: each span
/// claims the time working, said as `reason`, and the shift's `claims` lay their states over it.
#[must_use]
pub fn session_lane(
    claims: &[Claim],
    worker: &str,
    spans: &[(i64, i64)],
    reason: &str,
) -> Vec<Stretch> {
    let start = spans.iter().map(|s| s.0).min().unwrap_or(0);
    let end = spans.iter().map(|s| s.1).max().unwrap_or(0);
    let mut all = claims.to_vec();
    all.extend(spans.iter().map(|&(from, to)| Claim {
        from,
        to,
        state: State::Working,
        worker: String::new(),
        reason: reason.to_owned(),
    }));
    lane(&all, worker, start, end)
}

/// Seconds per state.
pub type Totals = BTreeMap<State, i64>;

/// Shift elapsed time per state: each moment some worker's lane covers counts once, in the
/// strongest state any lane has then.
#[must_use]
pub fn elapsed(lanes: &[Vec<Stretch>]) -> Totals {
    let mut cuts: Vec<i64> = lanes
        .iter()
        .flatten()
        .flat_map(|s| [s.from, s.to])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Totals::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let strongest = lanes
            .iter()
            .flatten()
            .filter(|s| s.from <= from && s.to >= to)
            .map(|s| s.state)
            .max_by_key(|s| s.rank());
        if let Some(state) = strongest {
            *out.entry(state).or_default() += to - from;
        }
    }
    out
}

/// Accumulated worker time per state: every lane's stretches summed. Time no record explains is
/// nobody's: it counts once, and only while no worker was in any other state.
#[must_use]
pub fn accumulated(lanes: &[Vec<Stretch>]) -> Totals {
    let mut out = Totals::new();
    for s in lanes
        .iter()
        .flatten()
        .filter(|s| s.state != State::NoActivity)
    {
        *out.entry(s.state).or_default() += s.to - s.from;
    }
    if let Some(unexplained) = elapsed(lanes).get(&State::NoActivity) {
        out.insert(State::NoActivity, *unexplained);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{accumulated, elapsed, lane, worker_lanes, Claim, Session, State, UNEXPLAINED};

    fn claim(from: i64, to: i64, state: State, worker: &str) -> Claim {
        Claim {
            from,
            to,
            state,
            worker: worker.into(),
            reason: state.label().into(),
        }
    }

    #[test]
    fn the_stronger_state_wins_an_overlap() {
        let claims = [
            claim(0, 100, State::Working, "a"),
            claim(20, 60, State::UsageLimit, "a"),
            claim(30, 40, State::Interrupted, "a"),
            claim(50, 80, State::OwnerStop, ""),
        ];
        let got: Vec<(i64, i64, State)> = lane(&claims, "a", 0, 120)
            .into_iter()
            .map(|s| (s.from, s.to, s.state))
            .collect();
        assert_eq!(
            got,
            [
                (0, 20, State::Working),
                (20, 50, State::UsageLimit),
                (50, 80, State::OwnerStop),
                (80, 100, State::Working),
                (100, 120, State::NoActivity),
            ]
        );
    }

    #[test]
    fn time_no_record_explains_is_never_guessed() {
        let s = lane(&[claim(10, 20, State::Working, "a")], "a", 0, 30);
        assert_eq!(s[0].state, State::NoActivity);
        assert_eq!(s[0].reason, UNEXPLAINED);
        assert_eq!(s.len(), 3);
    }

    fn session(worker: &str, host: &str, from: i64, to: i64) -> Session {
        Session {
            worker: worker.into(),
            host: host.into(),
            from,
            to,
        }
    }

    #[test]
    fn agents_of_one_model_side_by_side_each_count() {
        let sessions = [
            session("night", "claude/opus", 0, 10),
            session("night", "claude/opus", 80, 100),
            session("night-builder-a", "claude/opus", 10, 90),
            session("night-builder-b", "claude/opus", 10, 70),
        ];
        let lanes = worker_lanes(&[], &sessions);
        assert_eq!(accumulated(&lanes)[&State::Working], 10 + 20 + 80 + 60);
        assert_eq!(elapsed(&lanes)[&State::Working], 100);
        // The first waited for the other two, which nobody has to explain.
        assert_eq!(accumulated(&lanes).get(&State::NoActivity), None);
    }

    #[test]
    fn a_limit_of_one_host_does_not_hold_the_worker_that_moved_to_another() {
        let claims = [claim(10, 60, State::UsageLimit, "claude")];
        let sessions = [
            session("night", "claude/opus", 0, 20),
            session("night", "codex/gpt", 20, 60),
        ];
        let lanes = worker_lanes(&claims, &sessions);
        assert_eq!(accumulated(&lanes)[&State::Working], 10 + 40);
        assert_eq!(accumulated(&lanes)[&State::UsageLimit], 10);
    }

    #[test]
    fn a_worker_on_two_items_counts_a_pause_once() {
        let claims = [claim(10, 20, State::UsageLimit, "")];
        let sessions = [session("a", "h", 0, 15), session("a", "h", 15, 30)];
        let lanes = worker_lanes(&claims, &sessions);
        assert_eq!(lanes.len(), 1);
        assert_eq!(accumulated(&lanes)[&State::UsageLimit], 10);
        assert_eq!(accumulated(&lanes)[&State::Working], 20);
    }

    #[test]
    fn elapsed_counts_a_moment_once_and_accumulated_per_worker() {
        let claims = [
            claim(0, 10, State::Working, "a"),
            claim(0, 10, State::Working, "b"),
            claim(0, 10, State::Working, "c"),
            claim(0, 10, State::Blocked, "d"),
        ];
        let lanes: Vec<_> = ["a", "b", "c", "d"]
            .iter()
            .map(|w| lane(&claims, w, 0, 10))
            .collect();
        assert_eq!(accumulated(&lanes)[&State::Working], 30);
        assert_eq!(accumulated(&lanes)[&State::Blocked], 10);
        assert_eq!(elapsed(&lanes).values().sum::<i64>(), 10);
    }
}
