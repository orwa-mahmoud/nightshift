//! Which of the warnings about a plan its person wants: that it has no gates, and that an item
//! names no evidence. The person says it for all their projects, and a project may say it for
//! itself, which wins.

use crate::plan_edit::Lack;

/// The settings block a project says it in.
pub const BLOCK: &str = "planWarnings";
/// Warn when a plan has no gates, as the project's rules and the person's settings both name it.
pub const NO_GATES: &str = "noGates";
/// Warn when an item has no evidence.
pub const NO_EVIDENCE: &str = "noEvidence";

/// What a project says about one warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectSays {
    /// Each person's own choice counts.
    #[default]
    Person,
    On,
    Off,
}

impl ProjectSays {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        [Self::Person, Self::On, Self::Off]
            .into_iter()
            .find(|says| says.word() == word)
    }

    /// Whether the warning is wanted, where the person's own choice is `person`.
    #[must_use]
    pub fn over(self, person: bool) -> bool {
        match self {
            Self::Person => person,
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// The warnings that are wanted; none unless someone turned it on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wanted {
    pub no_gates: bool,
    pub no_evidence: bool,
}

impl Wanted {
    /// Whether `lack` is said. One that makes the work go wrong always is.
    #[must_use]
    pub fn says(self, lack: &Lack) -> bool {
        match lack {
            Lack::Gates => self.no_gates,
            Lack::Evidence(_) => self.no_evidence,
            Lack::Missing { .. } | Lack::Later { .. } => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_projects_choice_wins_over_the_persons() {
        for person in [true, false] {
            assert_eq!(ProjectSays::Person.over(person), person);
            assert!(ProjectSays::On.over(person));
            assert!(!ProjectSays::Off.over(person));
        }
    }

    #[test]
    fn only_the_warnings_about_gates_and_evidence_are_a_choice() {
        let waits = Lack::Missing {
            place: 1,
            waits_for: 9,
        };
        let none = Wanted::default();
        assert!(none.says(&waits));
        assert!(!none.says(&Lack::Gates));
        assert!(!none.says(&Lack::Evidence(vec![1])));
        let gates = Wanted {
            no_gates: true,
            no_evidence: false,
        };
        assert!(gates.says(&Lack::Gates));
        assert!(!gates.says(&Lack::Evidence(vec![1])));
    }
}
