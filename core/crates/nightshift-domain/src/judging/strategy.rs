//! How a competition is decided: the strategies an item can name, what each asks of its Judges, and
//! the line that names one.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;

pub(crate) static JUDGING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[-*]\s+\**judging\**\s*:\**\s*(.*)$").expect("compiles"));

/// How a competition's winner is found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Strategy {
    /// The Coordinator compares the evidence. A Judge's ballot is a recommendation.
    #[default]
    Coordinator,
    /// The candidate chosen by more than half of the configured Judges.
    Majority,
    /// Every Judge ranks every candidate; instant runoff finds the winner.
    Ranked,
}

/// A `Judging:` line that names no strategy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownStrategy(pub String);

impl fmt::Display for UnknownStrategy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot read the judging strategy {:?}: write \"{}\", \"{}\" or \"{}\"",
            self.0,
            Strategy::Coordinator.words(),
            Strategy::Majority.words(),
            Strategy::Ranked.words()
        )
    }
}

impl std::error::Error for UnknownStrategy {}

/// Why an item's way of finding the winner cannot work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unworkable {
    Unknown(UnknownStrategy),
    /// A vote with nobody to cast one.
    NoJudges(Strategy),
    /// A vote with the Coordinator among its Judges.
    CoordinatorVotes(Strategy),
}

impl Unworkable {
    /// The contract's key for it.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::Unknown(_) => "unknown",
            Self::NoJudges(_) => "noJudges",
            Self::CoordinatorVotes(_) => "coordinatorVotes",
        }
    }
}

impl fmt::Display for Unworkable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(words) => words.fmt(f),
            Self::NoJudges(strategy) => write!(
                f,
                "{} needs Judges: name one agent or more",
                strategy.words()
            ),
            Self::CoordinatorVotes(strategy) => write!(
                f,
                "the Coordinator casts no ballot in {}: leave it out, it decides what the vote does not",
                strategy.words()
            ),
        }
    }
}

impl std::error::Error for Unworkable {}

impl Strategy {
    /// The strategy as an item's line writes it.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Coordinator => "coordinator decides",
            Self::Majority => "majority vote",
            Self::Ranked => "ranked voting",
        }
    }

    /// The strategy as a record and the app name it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Coordinator => "coordinator",
            Self::Majority => "majority",
            Self::Ranked => "ranked",
        }
    }

    /// The strategy its key names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Coordinator, Self::Majority, Self::Ranked]
            .into_iter()
            .find(|s| s.key() == key)
    }

    /// The strategy a person's words name; no words name the default.
    ///
    /// # Errors
    /// The words name no strategy.
    pub fn parse(words: &str) -> Result<Self, UnknownStrategy> {
        let words = words.trim().trim_end_matches('.');
        match words.to_ascii_lowercase().as_str() {
            "" | "coordinator" | "coordinator decides" | "the coordinator decides" => {
                Ok(Self::Coordinator)
            }
            "majority" | "majority vote" => Ok(Self::Majority),
            "ranked" | "ranked vote" | "ranked voting" => Ok(Self::Ranked),
            _ => Err(UnknownStrategy(words.to_owned())),
        }
    }

    /// Whether the Judges' ballots find the winner.
    #[must_use]
    pub fn is_vote(self) -> bool {
        self != Self::Coordinator
    }

    /// What a Judge gives, as a sentence names it.
    #[must_use]
    pub fn gives(self) -> &'static str {
        if self.is_vote() {
            "vote"
        } else {
            "recommendation"
        }
    }

    /// Who gives the verdict a vote finds, as a verdict names them.
    #[must_use]
    pub fn verdict_by(self) -> &'static str {
        match self {
            Self::Coordinator => "the coordinator",
            Self::Majority => "a majority vote",
            Self::Ranked => "a ranked vote",
        }
    }

    /// The line under an item that names the strategy, without its indent. An item with no such
    /// line has the default.
    #[must_use]
    pub fn line(self) -> String {
        format!("- Judging: {}", self.words())
    }
}

/// The strategy an item names, from the lines under its own line: its first `Judging:` line, or
/// the default with none.
///
/// # Errors
/// The line names no strategy.
pub fn in_body(body: &[&str]) -> Result<Strategy, UnknownStrategy> {
    body.iter()
        .find_map(|line| JUDGING.captures(line.trim()))
        .map_or(Ok(Strategy::default()), |found| Strategy::parse(&found[1]))
}
