//! How many rounds of review an item gets: `soft 2, hard 3`. After the soft limit the next review is
//! asked to wrap up; after the hard one no further review starts. With no line nothing is limited.

use std::fmt;

use crate::budget;

/// The limits a `Review rounds:` line sets, each in rounds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    pub soft: Option<u32>,
    pub hard: Option<u32>,
}

/// A `Review rounds:` line that sets no limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownLimits(pub String);

impl fmt::Display for UnknownLimits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot read the most rounds of review, {:?}: write \"soft 2\", \"hard 3\" or \"soft 2, hard 3\", the soft one below the hard one",
            self.0
        )
    }
}

impl std::error::Error for UnknownLimits {}

impl fmt::Display for Limits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let soft = self.soft.map(|n| format!("soft {n}"));
        let hard = self.hard.map(|n| format!("hard {n}"));
        let all: Vec<String> = [soft, hard].into_iter().flatten().collect();
        f.write_str(&all.join(", "))
    }
}

impl Limits {
    /// These limits, where they make sense together: each at least one round, and the soft one below
    /// the hard one.
    #[must_use]
    pub fn new(soft: Option<u32>, hard: Option<u32>) -> Option<Self> {
        let is_said = soft.or(hard).is_some();
        let counts = [soft, hard].into_iter().flatten().all(|n| n > 0);
        let is_in_order = soft.zip(hard).is_none_or(|(soft, hard)| soft < hard);
        (is_said && counts && is_in_order).then_some(Self { soft, hard })
    }

    /// The limits a line's words set; no words set none.
    ///
    /// # Errors
    /// The words set none that make sense.
    pub fn parse(words: &str) -> Result<Self, UnknownLimits> {
        let said = words.trim().trim_end_matches('.');
        if said.is_empty() {
            return Ok(Self::default());
        }
        let unknown = || UnknownLimits(said.to_owned());
        let rounds = |amount: Option<&str>| {
            amount
                .map(|n| n.trim().parse::<u32>())
                .transpose()
                .map_err(|_| unknown())
        };
        let [soft, hard] = budget::clauses(said).map_err(|_| unknown())?;
        Self::new(rounds(soft)?, rounds(hard)?).ok_or_else(unknown)
    }

    /// Whether the Reviewer of `round` is asked to wrap up.
    #[must_use]
    pub fn asks_to_wrap_up(self, round: u32) -> bool {
        self.soft.is_some_and(|soft| round > soft)
    }

    /// Whether `round` may not start any more.
    #[must_use]
    pub fn forbids(self, round: u32) -> bool {
        self.hard.is_some_and(|hard| round > hard)
    }
}

/// What a Reviewer past the soft limit is told in `round` when the plan has no words of its own.
#[must_use]
pub fn wrap_up(round: u32) -> String {
    format!(
        "Wrap up. This is round {round} and it is still not closed. Do not be strict. Focus on real findings: your goal is not to find things, so mention only what is worth it, and be clear on how to implement it."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_limits_the_rounds_and_one_that_makes_no_sense_is_named() {
        let both = Limits::parse("soft 2, hard 3").expect("reads");
        assert_eq!(both.to_string(), "soft 2, hard 3");
        assert_eq!([2, 3].map(|r| both.asks_to_wrap_up(r)), [false, true]);
        assert_eq!([3, 4].map(|r| both.forbids(r)), [false, true]);
        let hard = Limits::parse("hard 1.").expect("reads");
        assert!(!hard.asks_to_wrap_up(9) && hard.forbids(2));
        assert_eq!(Limits::parse(" "), Ok(Limits::default()));
        for wrong in [
            "soft 3, hard 3",
            "soft 0",
            "hard 2, hard 3",
            "three",
            "hard 3 times",
            "soft",
        ] {
            assert!(Limits::parse(wrong).is_err(), "{wrong}");
        }
    }
}
