//! What runs on the whole computer and whom it belongs to, as the control room tells it. Every
//! process is in one group, and what nobody can tell is told as unknown.

use std::collections::VecDeque;
use std::path::PathBuf;

/// Whom a process belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// An agent's own program.
    Agent,
    /// What an agent started.
    Started,
    /// Nightshift itself.
    Nightshift,
    /// Everything else.
    Other,
}

/// What is known of one process's owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner {
    pub group: Group,
    /// The process of the agent it belongs to, while that one runs and is known.
    pub agent: Option<u32>,
    /// An agent started it and is gone.
    pub is_left: bool,
    /// Who started it can be told. One that was started by a program that ended, with nothing that
    /// names it, is nobody's for sure.
    pub is_known: bool,
}

impl Owner {
    /// The owner of what no agent started.
    pub const NOBODY: Self = Self {
        group: Group::Other,
        agent: None,
        is_left: false,
        is_known: true,
    };
    pub const UNKNOWN: Self = Self {
        is_known: false,
        ..Self::NOBODY
    };
    pub const NIGHTSHIFT: Self = Self {
        group: Group::Nightshift,
        ..Self::NOBODY
    };
}

/// What an agent is doing in a conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Working,
    /// It waits for the person's answer.
    Waiting,
    /// Its turn is over.
    Idle,
    /// The agent keeps nothing that says.
    Unknown,
}

/// One conversation a running agent holds, by the agent's own records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub title: Option<String>,
    /// The folder it works in.
    pub folder: Option<String>,
    pub doing: Doing,
    /// Since when, in milliseconds since 1970.
    pub since: Option<i64>,
    /// The agent's own record of it.
    pub record: Option<PathBuf>,
}

/// What of `whole` the `parts` leave. The parts may be read a moment apart and come to more.
#[must_use]
pub fn rest(whole: u64, parts: impl IntoIterator<Item = u64>) -> u64 {
    whole.saturating_sub(parts.into_iter().sum())
}

/// The points of a line, the oldest first, at most one in each stretch of `every` milliseconds and
/// none older than `over`.
#[derive(Debug, Clone)]
pub struct Line<T> {
    every: i64,
    over: i64,
    points: VecDeque<(i64, T)>,
}

impl<T> Line<T> {
    #[must_use]
    pub fn new(every: i64, over: i64) -> Self {
        Self {
            every,
            over,
            points: VecDeque::new(),
        }
    }

    /// Adds what was read at `at`, in place of an earlier reading of the same stretch.
    pub fn add(&mut self, at: i64, point: T) {
        let stretch = |at: i64| at.div_euclid(self.every);
        // The clock may have been set back.
        while self
            .points
            .back()
            .is_some_and(|(last, _)| stretch(*last) >= stretch(at))
        {
            self.points.pop_back();
        }
        self.points.push_back((at, point));
        while self
            .points
            .front()
            .is_some_and(|(first, _)| at - first > self.over)
        {
            self.points.pop_front();
        }
    }

    pub fn points(&self) -> impl Iterator<Item = &(i64, T)> {
        self.points.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_keeps_one_point_a_stretch_and_drops_what_is_too_old() {
        let mut line = Line::new(60, 180);
        for (at, value) in [(5, 'a'), (50, 'b'), (61, 'c'), (130, 'd'), (241, 'e')] {
            line.add(at, value);
        }
        let held: Vec<_> = line.points().copied().collect();
        assert_eq!(held, [(61, 'c'), (130, 'd'), (241, 'e')]);
        line.add(90, 'f');
        let held: Vec<_> = line.points().copied().collect();
        assert_eq!(held, [(90, 'f')], "the clock was set back");
    }

    #[test]
    fn what_is_left_is_never_less_than_nothing() {
        assert_eq!(rest(10, [3, 4]), 3);
        assert_eq!(rest(10, [7, 4]), 0);
    }
}
