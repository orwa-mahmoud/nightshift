//! How a message names one agent, by its role and its item, and the shift log's lines about agents.

use std::sync::LazyLock;

use regex::Regex;

use crate::shift_records::{agent_name_parts, AgentRole};

/// How a record and a message name the shift's own agent.
pub const COORDINATOR: &str = "the Coordinator";

/// The verbs of the line that says an agent took its item up.
pub const STARTED: &str = "started";
pub const RESUMED: &str = "resumed";

/// What the line that says a shift's Coordinator was started without a conversation holds, up to
/// the id of the process.
pub const IN_BACKGROUND: &str = "started in the background (pid ";

/// A line as it is written now: the role, its number, the item, and what happened.
static LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(Builder|Reviewer|Judge)(?: ([0-9]+))? of item ([a-z0-9]+)(?: \(review ([0-9]+)\))? (.+)$",
    )
        .expect("compiles")
});
/// A line of an earlier layout that names the item after the verb.
static EARLIER_ON_ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^helper (\S+) (started on|resumed on|left|finished|committed) item ([^\s:]+)(.*)$")
        .expect("compiles")
});
/// Any other line of an earlier layout about an agent.
static EARLIER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^helper (\S+) (.+)$").expect("compiles"));
/// The role and item an agent's name ends with, in any layout's words.
static NAME_END: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"-((?:builder[0-9]*|review|judge[0-9]+|helper|attempt[0-9]+))-([a-z0-9]+)$")
        .expect("compiles")
});

impl AgentRole {
    /// The agent of `item` in this role: `Builder of item ab12`, `Judge 2 of item ab12`, and for an
    /// item reviewed again `Reviewer of item ab12 (review 2)`.
    #[must_use]
    pub fn of_item(self, item: &str) -> String {
        match self {
            Self::Builder => format!("Builder of item {item}"),
            Self::Review(1) => format!("Reviewer of item {item}"),
            Self::Review(n) => format!("Reviewer of item {item} (review {n})"),
            Self::Candidate(n) => format!("Builder {n} of item {item}"),
            Self::Judge(n) => format!("Judge {n} of item {item}"),
        }
    }
}

/// The agent whose records are called `name`, as a sentence opens with it: `Builder of item ab12`.
/// A name that says no role stands as it is.
#[must_use]
pub fn title(name: &str) -> String {
    agent_name_parts(name).map_or_else(|| name.to_owned(), |(_, role, item)| role.of_item(&item))
}

/// The agent whose records are called `name`, inside a sentence: `the Builder of item ab12`,
/// `Judge 2 of item ab12`.
#[must_use]
pub fn words(name: &str) -> String {
    match agent_name_parts(name) {
        Some((_, role, item)) if role.number().is_some() => role.of_item(&item),
        Some((_, role, item)) => format!("the {}", role.of_item(&item)),
        None => format!("the agent {name}"),
    }
}

/// The shift log's line that `said` happened to the agent whose records are called `name`.
#[must_use]
pub fn line(name: &str, said: &str) -> String {
    format!("{} {said}", title(name))
}

/// What one line of the shift log says about an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentLine {
    pub role: AgentRole,
    /// The item as the line names it, by its id or, in an earlier layout's line, its number.
    pub item: String,
    /// What happened, from its verb on.
    pub said: String,
}

impl AgentLine {
    /// The agent the shift log's `message` is about, and what it says; `None` for any other line.
    /// A line written before layout 4 names the agent by its records' name, and reads the same.
    #[must_use]
    pub fn parse(message: &str) -> Option<Self> {
        if let Some(c) = LINE.captures(message) {
            let number = c.get(2).and_then(|n| n.as_str().parse().ok());
            let role = match (&c[1], number) {
                ("Builder", None) => AgentRole::Builder,
                ("Builder", Some(n)) => AgentRole::Candidate(n),
                ("Reviewer", None) => {
                    AgentRole::Review(c.get(4).and_then(|n| n.as_str().parse().ok()).unwrap_or(1))
                }
                ("Judge", Some(n)) => AgentRole::Judge(n),
                _ => return None,
            };
            return Some(Self {
                role,
                item: c[3].to_owned(),
                said: c[5].to_owned(),
            });
        }
        if let Some(c) = EARLIER_ON_ITEM.captures(message) {
            let verb = c[2].trim_end_matches(" on");
            return Some(Self {
                role: named(&c[1]).map_or(AgentRole::Builder, |(role, _)| role),
                item: c[3].to_owned(),
                said: format!("{verb}{}", &c[4]),
            });
        }
        let c = EARLIER.captures(message)?;
        let (role, item) = named(&c[1])?;
        Some(Self {
            role,
            item,
            said: c[2].to_owned(),
        })
    }

    /// Whether the line is about the agent whose records are called `name`.
    #[must_use]
    pub fn is_about(&self, name: &str) -> bool {
        agent_name_parts(name).is_some_and(|(_, role, item)| role == self.role && item == self.item)
    }

    /// Whether the agent took its item up, for the first time or again.
    #[must_use]
    pub fn took_up(&self) -> bool {
        self.begins(&[STARTED, RESUMED])
    }

    /// Whether what happened opens with one of `verbs`.
    #[must_use]
    pub fn begins(&self, verbs: &[&str]) -> bool {
        verbs.iter().any(|verb| {
            self.said
                .strip_prefix(verb)
                .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
        })
    }
}

/// The role and the item the name of an agent's records ends with.
fn named(name: &str) -> Option<(AgentRole, String)> {
    let c = NAME_END.captures(name)?;
    let role = AgentRole::from_word(&c[1]).or_else(|| AgentRole::from_layout_3(&c[1]))?;
    Some((role, c[2].to_owned()))
}

#[cfg(test)]
mod tests {
    use super::{line, AgentLine};
    use crate::shift_records::{agent_name, AgentRole};

    #[test]
    fn a_line_about_an_agent_reads_back_as_that_agent_in_any_layouts_words() {
        for role in [
            AgentRole::Builder,
            AgentRole::Review(1),
            AgentRole::Review(2),
            AgentRole::Candidate(2),
            AgentRole::Judge(1),
        ] {
            let name = agent_name("night-watch", role, "ab12");
            let read = AgentLine::parse(&line(&name, "started (pid 1, worktree /w) · codex"))
                .expect("an agent's line");
            assert_eq!((read.role, read.item.as_str()), (role, "ab12"));
            assert!(read.is_about(&name) && read.took_up());
            assert!(!read.is_about(&agent_name("night-watch", role, "cd34")));
        }
        let earlier =
            AgentLine::parse("helper night-attempt2-ab12 resumed on item ab12 (pid 3)").unwrap();
        assert!(earlier.is_about("night-builder2-ab12") && earlier.took_up());
        let ended = AgentLine::parse("helper night-helper-ab12 clocked out: done").unwrap();
        assert!(ended.is_about("night-builder-ab12") && ended.begins(&["clocked out"]));
        assert_eq!(AgentLine::parse("shift started"), None);
    }
}
