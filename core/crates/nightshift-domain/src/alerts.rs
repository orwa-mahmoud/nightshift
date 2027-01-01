//! What the person is told of their computer by itself: which figures pass the limits they set, and
//! when an alert they put aside comes back.

use std::collections::BTreeMap;

/// What is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    LowDisk,
    LargeConversation,
    UnusedConversations,
    AllSessions,
    LeftProcess,
    IdleAgent,
}

impl Kind {
    pub const ALL: [Self; 6] = [
        Self::LowDisk,
        Self::LargeConversation,
        Self::UnusedConversations,
        Self::AllSessions,
        Self::LeftProcess,
        Self::IdleAgent,
    ];

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::LowDisk => "lowDisk",
            Self::LargeConversation => "largeConversation",
            Self::UnusedConversations => "unusedConversations",
            Self::AllSessions => "allSessions",
            Self::LeftProcess => "leftProcess",
            Self::IdleAgent => "idleAgent",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// Whether `amount` is at `limit` or past it: room that is free falls to it, all else grows to it.
    fn passes(self, amount: u64, limit: u64) -> bool {
        match self {
            Self::LowDisk => amount <= limit,
            _ => amount >= limit,
        }
    }

    /// Whether `amount` is clearly worse than `before`: a quarter more, or a quarter less of free room.
    fn is_worse(self, amount: u64, before: u64) -> bool {
        match self {
            Self::LowDisk => amount <= before - before / 4,
            _ => amount >= before.saturating_add((before / 4).max(1)),
        }
    }
}

/// How much it asks of the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Notice,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub notice: u64,
    pub warning: u64,
}

impl Limits {
    /// Whether the notice of `kind` comes before its warning, or with it.
    #[must_use]
    pub fn stand(self, kind: Kind) -> bool {
        match kind {
            Kind::LowDisk => self.notice >= self.warning,
            _ => self.notice <= self.warning,
        }
    }
}

/// What the person set for one kind.
#[derive(Debug, Clone)]
pub struct Rule {
    /// The most it says; `None` when it is off.
    pub most: Option<Level>,
    pub limits: Limits,
    /// The days or hours before something counts, for the kinds that wait.
    pub after: Option<u64>,
    pub agents: BTreeMap<String, Limits>,
}

/// One thing that may be told of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub kind: Kind,
    /// What tells it from the others of its kind, and is the same at the next look.
    pub id: String,
    pub agent: Option<String>,
    /// In bytes.
    pub amount: u64,
    /// How many things it stands for.
    pub count: usize,
}

impl Rule {
    /// What is to be said of `subject`; `None` when it is within its limits or the kind is off.
    #[must_use]
    pub fn level(&self, subject: &Subject) -> Option<Level> {
        let most = self.most?;
        let own = subject
            .agent
            .as_ref()
            .and_then(|agent| self.agents.get(agent));
        let limits = own.copied().unwrap_or(self.limits);
        let passes = |limit| subject.kind.passes(subject.amount, limit);
        if passes(limits.warning) {
            Some(most)
        } else {
            passes(limits.notice).then_some(Level::Notice)
        }
    }
}

/// How a thing stood when the person put it aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aside {
    pub amount: u64,
    pub level: Level,
    /// Epoch milliseconds.
    pub until: i64,
}

impl Aside {
    /// Whether `subject` stays aside at `at`: until the time the person chose, unless it is clearly worse.
    #[must_use]
    pub fn holds(&self, subject: &Subject, level: Level, at: i64) -> bool {
        at < self.until
            && level <= self.level
            && !subject.kind.is_worse(subject.amount, self.amount)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> Rule {
        Rule {
            most: Some(Level::Warning),
            limits: Limits {
                notice: 500,
                warning: 1000,
            },
            after: None,
            agents: BTreeMap::from([(
                "codex".to_owned(),
                Limits {
                    notice: 50,
                    warning: 100,
                },
            )]),
        }
    }

    fn subject(kind: Kind, agent: &str, amount: u64) -> Subject {
        Subject {
            kind,
            id: "one".to_owned(),
            agent: Some(agent.to_owned()),
            amount,
            count: 1,
        }
    }

    #[test]
    fn a_figure_is_told_from_its_limit_on_and_by_the_agents_own_when_it_has_one() {
        let told = |agent, amount| rule().level(&subject(Kind::LargeConversation, agent, amount));
        assert_eq!(told("claude", 499), None);
        assert_eq!(told("claude", 500), Some(Level::Notice));
        assert_eq!(told("claude", 1000), Some(Level::Warning));
        assert_eq!(told("codex", 100), Some(Level::Warning));
        let quiet = Rule {
            most: Some(Level::Notice),
            ..rule()
        };
        let large = subject(Kind::LargeConversation, "claude", 9000);
        assert_eq!(quiet.level(&large), Some(Level::Notice));
        assert_eq!(
            Rule {
                most: None,
                ..rule()
            }
            .level(&large),
            None
        );
    }

    #[test]
    fn free_room_is_told_when_it_falls() {
        let limits = Limits {
            notice: 1000,
            warning: 500,
        };
        assert!(limits.stand(Kind::LowDisk) && !limits.stand(Kind::AllSessions));
        let rule = Rule { limits, ..rule() };
        let told = |amount| rule.level(&subject(Kind::LowDisk, "", amount));
        assert_eq!(told(1001), None);
        assert_eq!(told(900), Some(Level::Notice));
        assert_eq!(told(500), Some(Level::Warning));
    }

    #[test]
    fn what_was_put_aside_comes_back_when_it_is_clearly_worse_or_its_time_is_over() {
        let aside = Aside {
            amount: 600,
            level: Level::Notice,
            until: 100,
        };
        let holds = |amount, level, at| {
            aside.holds(
                &subject(Kind::LargeConversation, "claude", amount),
                level,
                at,
            )
        };
        assert!(holds(700, Level::Notice, 99));
        assert!(!holds(750, Level::Notice, 99), "a quarter more");
        assert!(!holds(700, Level::Warning, 99), "a warning now");
        assert!(!holds(600, Level::Notice, 100), "its time is over");
    }
}
