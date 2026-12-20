//! Why an agent left an item before it was done, as one line of the shift log says it, and the line
//! that says which agent took an item up. Both stay in the shift's records when the next agent takes
//! the same item, so everyone who held it can be told, live and afterwards.

use std::sync::LazyLock;

use regex::Regex;

use crate::agent_line::{self, AgentLine};
use crate::assignment::Assignment;
use crate::trial::{self, Answer};

/// Why an agent left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    OutOfUsage,
    SignedOut,
    Crashed,
    Stuck,
    /// The person took it off.
    TakenOff,
}

impl Why {
    pub const ALL: [Self; 5] = [
        Self::OutOfUsage,
        Self::SignedOut,
        Self::Crashed,
        Self::Stuck,
        Self::TakenOff,
    ];

    /// The contract's key for it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::OutOfUsage => "outOfUsage",
            Self::SignedOut => "signedOut",
            Self::Crashed => "crashed",
            Self::Stuck => "stuck",
            Self::TakenOff => "takenOff",
        }
    }

    /// Its words in the shift log.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::OutOfUsage => "out of usage",
            Self::SignedOut => "signed out",
            Self::Crashed => "crashed",
            Self::Stuck => "stuck",
            Self::TakenOff => "taken off by the owner",
        }
    }

    /// The reason a worker that failed left for, from its exit status and the last thing it said. A
    /// process that was killed crashed, whatever it was writing about.
    #[must_use]
    pub fn of_exit(exit: i32, last_words: &str) -> Self {
        if exit > 128 {
            return Self::Crashed;
        }
        match trial::read(last_words, Some(exit.max(1))) {
            Answer::OutOfUsage => Self::OutOfUsage,
            Answer::SignedOut => Self::SignedOut,
            Answer::Ready | Answer::Silent | Answer::Failed => Self::Crashed,
        }
    }
}

/// One agent leaving its item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub why: Why,
    /// The agent's own words about it, when it said some.
    pub said: Option<String>,
}

static LEFT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^left: ([a-z ]+)(?: · “(.*)”)?$").expect("compiles"));
static TOOK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\) · (.+)$").expect("compiles"));

/// The agent named at the end of the line of an agent taking an item up, with the character and
/// the skills it took it up with when the line says them.
#[must_use]
pub fn took(line: &AgentLine) -> Option<Assignment> {
    if !line.took_up() {
        return None;
    }
    let words = &TOOK.captures(&line.said)?[1];
    Assignment::read(words, &|_| true, &|_| true)
        .ok()
        .filter(|a| a.seat.is_some())
}

impl Left {
    /// Its line in the shift log, for the agent whose records are called `agent`.
    #[must_use]
    pub fn line(&self, agent: &str) -> String {
        let said = self
            .said
            .as_ref()
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|s| !s.is_empty())
            .map_or_default(|s| format!(" · “{s}”"));
        agent_line::line(agent, &format!("left: {}{said}", self.why.words()))
    }

    /// Why the agent of a shift log's line left its item, when the line says it did.
    #[must_use]
    pub fn of_line(line: &AgentLine) -> Option<Self> {
        let c = LEFT.captures(&line.said)?;
        Some(Self {
            why: Why::ALL.into_iter().find(|w| w.words() == &c[1])?,
            said: c.get(2).map(|m| m.as_str().to_owned()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{took, Left, Why};
    use crate::agent_line::AgentLine;

    fn read(message: &str) -> AgentLine {
        AgentLine::parse(message).expect("an agent's line")
    }

    #[test]
    fn a_line_reads_back_what_it_says() {
        for why in Why::ALL {
            let left = Left {
                why,
                said: (why != Why::TakenOff).then(|| "resets at 3pm · “soon”".into()),
            };
            let line = read(&left.line("night-builder-aa11"));
            assert!(line.is_about("night-builder-aa11"));
            assert_eq!(Left::of_line(&line), Some(left));
        }
        let earlier = read("helper night-helper-aa11 left item aa11: signed out · “expired”");
        assert_eq!(
            Left::of_line(&earlier).map(|l| (l.why, l.said)),
            Some((Why::SignedOut, Some("expired".into())))
        );
        let ended = read("Builder of item aa11 clocked out: agent stopped");
        assert_eq!(Left::of_line(&ended), None);
    }

    #[test]
    fn a_killed_worker_crashed_whatever_it_was_writing_about() {
        assert_eq!(Why::of_exit(137, "the login page is ready"), Why::Crashed);
        assert_eq!(
            Why::of_exit(1, "Failed to authenticate: OAuth session expired"),
            Why::SignedOut
        );
        assert_eq!(
            Why::of_exit(1, "You've hit your usage limit · resets 3pm"),
            Why::OutOfUsage
        );
        assert_eq!(Why::of_exit(0, "the stream broke"), Why::Crashed);
    }

    #[test]
    fn the_agent_that_took_an_item_is_read_from_its_line_and_an_older_line_names_none() {
        let line = "Builder of item aa11 started (pid 1, worktree /w/a b)";
        assert_eq!(took(&read(line)), None);
        let seat = took(&read(&format!("{line} · cursor model grok-4.7")));
        assert!(seat.is_some_and(|s| s.to_string() == "cursor model grok-4.7"));
    }
}
