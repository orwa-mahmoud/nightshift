//! Why a helper left an item before it was done, as one line of the shift log says it, and the line
//! that says which agent took an item up. Both stay in the run's records when the next helper takes
//! the same item, so everyone who held it can be told, live and afterwards.

use std::sync::LazyLock;

use regex::Regex;

use crate::trial::{self, Answer};
use crate::worker_seats::{self, Seat};

/// Why a helper left.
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

/// One helper leaving one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub helper: String,
    pub item: String,
    pub why: Why,
    /// The agent's own words about it, when it said some.
    pub said: Option<String>,
}

static LEFT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^helper (\S+) left item (\S+): ([a-z ]+)(?: · “(.*)”)?$").expect("compiles")
});
static TOOK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^helper \S+ (?:started|resumed) on item \S+ .*\) · (.+)$").expect("compiles")
});

/// The agent named at the end of the line of a helper taking an item up.
#[must_use]
pub fn took(message: &str) -> Option<Seat> {
    let words = &TOOK.captures(message)?[1];
    worker_seats::parse(words, &|_| true, &|_| true)
}

impl Left {
    /// Its line in the shift log.
    #[must_use]
    pub fn line(&self) -> String {
        let said = self
            .said
            .as_ref()
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|s| !s.is_empty())
            .map_or_default(|s| format!(" · “{s}”"));
        format!(
            "helper {} left item {}: {}{said}",
            self.helper,
            self.item,
            self.why.words()
        )
    }

    /// The helper leaving that a shift log's `message` tells.
    #[must_use]
    pub fn parse(message: &str) -> Option<Self> {
        let c = LEFT.captures(message)?;
        Some(Self {
            helper: c[1].to_owned(),
            item: c[2].to_owned(),
            why: Why::ALL.into_iter().find(|w| w.words() == &c[3])?,
            said: c.get(4).map(|m| m.as_str().to_owned()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{took, Left, Why};
    use crate::worker_seats::{render, Seat};

    #[test]
    fn a_line_reads_back_what_it_says() {
        for why in Why::ALL {
            let left = Left {
                helper: "night-helper-aa11".into(),
                item: "aa11".into(),
                why,
                said: (why != Why::TakenOff).then(|| "resets at 3pm · “soon”".into()),
            };
            assert_eq!(Left::parse(&left.line()), Some(left));
        }
        assert_eq!(Left::parse("helper x clocked out: helper stopped"), None);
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
        let line = "helper n-helper-aa11 started on item aa11 (pid 1, worktree /w/a b)";
        assert_eq!(took(line), None);
        let seat = took(&format!("{line} · cursor model grok-4.7"));
        assert!(
            matches!(&seat, Some(s @ Seat::Host { .. }) if render(s) == "cursor model grok-4.7")
        );
    }
}
