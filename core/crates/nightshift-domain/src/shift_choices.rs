//! How one shift works, as its plan says it: when its checks run, what happens to a question only the
//! owner can answer, and how long it may last. Each is a line under the contract's `## Shift`, so a
//! plan starts the same way from the app, a conversation and a terminal.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::ask::OnTimeout;
use crate::events::{Event, Kind};
use crate::observed::{Observation, Outcome};
use crate::plan_edit::{self, Edit};

/// The heading the lines stand under.
pub const HEADING: &str = "Shift";
/// What a plan written earlier calls that heading; read, and replaced when the section is written
/// again.
pub(crate) const EARLIER_HEADING: &str = "Run";
const CHECKS: &str = "Checks";
const QUESTIONS: &str = "Questions";
const LENGTH: &str = "Length";

static COUNT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+)\s*(item|minute|hour)").expect("compiles"));

/// When a shift's checks, the commands its gates name, run. The end of the shift is checked too with
/// every choice but never.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checks {
    Never,
    End,
    EachItem,
    Items(u64),
    Minutes(u64),
}

impl fmt::Display for Checks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Never => f.write_str("never"),
            Self::End => f.write_str("once, at the end"),
            Self::EachItem => f.write_str("after each item"),
            Self::Items(n) => write!(f, "after every {n} items"),
            Self::Minutes(n) => write!(f, "every {n} minutes"),
        }
    }
}

impl Checks {
    /// The choice `said` words name, in any case.
    #[must_use]
    pub fn parse(said: &str) -> Option<Self> {
        let said = said.trim().trim_end_matches('.').to_lowercase();
        if let Some(found) = COUNT.captures(&said) {
            let n: u64 = found[1].parse().ok().filter(|n| *n > 0)?;
            return Some(match &found[2] {
                "item" if n == 1 => Self::EachItem,
                "item" => Self::Items(n),
                "minute" => Self::Minutes(n),
                _ => Self::Minutes(n * 60),
            });
        }
        if said.contains("never") || said == "none" {
            Some(Self::Never)
        } else if said.contains("each") || said.contains("every item") {
            Some(Self::EachItem)
        } else if said.contains("end") {
            Some(Self::End)
        } else {
            None
        }
    }

    /// The rules' words for it: the profile, and what `verificationEvery` says with `custom`.
    #[must_use]
    pub fn rules(self) -> (&'static str, String) {
        match self {
            Self::Never => ("fast", String::new()),
            Self::End => ("balanced", String::new()),
            Self::EachItem => ("strict", String::new()),
            Self::Items(n) => ("custom", format!("{n} items")),
            Self::Minutes(n) => ("custom", format!("{n} minutes")),
        }
    }

    /// The choice the rules make; `None` for `custom` with nothing said, which is the punch list's
    /// own to name.
    #[must_use]
    pub fn of_rules(profile: &str, every: &str) -> Option<Self> {
        match profile {
            "fast" => Some(Self::Never),
            "balanced" => Some(Self::End),
            "strict" => Some(Self::EachItem),
            "custom" => Self::parse(every),
            _ => None,
        }
    }

    /// The choice by its kind and count, as the app's contract shapes it.
    #[must_use]
    pub fn to_json(self) -> Value {
        let (kind, count) = match self {
            Self::Never => ("never", None),
            Self::End => ("end", None),
            Self::EachItem => ("item", None),
            Self::Items(n) => ("items", Some(n)),
            Self::Minutes(n) => ("minutes", Some(n)),
        };
        json!({ "kind": kind, "count": count })
    }

    /// # Errors
    /// It is not one, in words a person reads.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let count = || {
            v["count"]
                .as_u64()
                .filter(|n| *n > 0)
                .ok_or("a whole number from 1 says how many items or minutes")
        };
        Ok(match v["kind"].as_str() {
            Some("never") => Self::Never,
            Some("end") => Self::End,
            Some("item") => Self::EachItem,
            Some("items") => Self::Items(count()?),
            Some("minutes") => Self::Minutes(count()?),
            _ => return Err("checks run never, at the end, after each item, or after every so many items or minutes".into()),
        })
    }
}

/// What happens to a question only the owner can answer: the default ships, or the shift asks and
/// waits first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Questions {
    Default,
    Ask { minutes: u64, then: OnTimeout },
}

impl fmt::Display for Questions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default => f.write_str("use the default and go on"),
            Self::Ask { minutes, then } => {
                let then = match then {
                    OnTimeout::Default => "use the default",
                    OnTimeout::Defer => "leave it open and go on",
                    OnTimeout::Wait => "keep waiting",
                };
                write!(f, "ask, wait {minutes} minutes, then {then}")
            }
        }
    }
}

impl Questions {
    #[must_use]
    pub fn parse(said: &str) -> Option<Self> {
        let said = said.trim().to_lowercase();
        if !said.contains("ask") {
            return said.contains("default").then_some(Self::Default);
        }
        let found = COUNT.captures(&said)?;
        let n: u64 = found[1].parse().ok().filter(|n| *n > 0)?;
        let then = said.rsplit_once("then").map_or("", |(_, t)| t);
        Some(Self::Ask {
            minutes: if &found[2] == "hour" { n * 60 } else { n },
            then: if then.contains("open") {
                OnTimeout::Defer
            } else if then.contains("wait") {
                OnTimeout::Wait
            } else {
                OnTimeout::Default
            },
        })
    }

    #[must_use]
    pub fn to_json(self) -> Value {
        match self {
            Self::Default => json!({ "ask": false, "minutes": null, "onTimeout": "default" }),
            Self::Ask { minutes, then } => {
                json!({ "ask": true, "minutes": minutes, "onTimeout": then.word() })
            }
        }
    }

    /// # Errors
    /// It is not one, in words a person reads.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        match v["ask"].as_bool() {
            Some(false) => Ok(Self::Default),
            Some(true) => Ok(Self::Ask {
                minutes: v["minutes"]
                    .as_u64()
                    .filter(|n| *n > 0)
                    .ok_or("asking needs how many minutes to wait, from 1")?,
                then: v["onTimeout"]
                    .as_str()
                    .and_then(OnTimeout::parse)
                    .ok_or("after the wait it is default, defer or wait")?,
            }),
            None => Err("ask must be true or false".into()),
        }
    }
}

/// What a plan says about its shift; a line it does not have is the project's to say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub checks: Option<Checks>,
    pub questions: Option<Questions>,
    /// Whole hours; 0 is no limit.
    pub hours: Option<u64>,
}

/// What the line `name` of a section says.
pub(crate) fn said<'a>(section: &'a str, name: &str) -> Option<&'a str> {
    section.lines().find_map(|line| {
        let (key, value) = line.trim().trim_start_matches("- ").split_once(':')?;
        key.trim()
            .trim_matches('*')
            .eq_ignore_ascii_case(name)
            .then(|| value.trim().trim_matches('*').trim())
    })
}

/// The section `now` with each named line saying its words: one it has is replaced in place, a new
/// one goes last, empty words take it off, and `None` leaves it as it is.
pub(crate) fn with_lines(now: &str, named: &[(&str, Option<String>)]) -> String {
    let mut lines: Vec<String> = now.lines().map(str::to_owned).collect();
    for (name, words) in named {
        let Some(words) = words else { continue };
        let at = lines.iter().position(|l| said(l, name).is_some());
        match (at, words.is_empty()) {
            (Some(at), true) => drop(lines.remove(at)),
            (Some(at), false) => lines[at] = format!("- {name}: {words}"),
            (None, true) => {}
            (None, false) => lines.push(format!("- {name}: {words}")),
        }
    }
    lines.join("\n")
}

/// The section `now` with its line `old` named `new`, its words kept.
pub(crate) fn renamed(now: &str, old: &str, new: &str) -> String {
    now.lines()
        .map(|l| said(l, old).map_or_else(|| l.to_owned(), |words| format!("- {new}: {words}")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn hours_words(hours: u64) -> String {
    match hours {
        0 => "no limit".to_owned(),
        1 => "1 hour".to_owned(),
        n => format!("{n} hours"),
    }
}

impl Choices {
    /// What the punch list or plan `text` says.
    #[must_use]
    pub fn of(text: &str) -> Self {
        let section = plan_edit::section_text(text, HEADING).unwrap_or_default();
        Self {
            checks: said(&section, CHECKS).and_then(Checks::parse),
            questions: said(&section, QUESTIONS).and_then(Questions::parse),
            hours: said(&section, LENGTH).and_then(|w| {
                COUNT
                    .captures(&w.to_lowercase())
                    .filter(|c| &c[2] == "hour")
                    .and_then(|c| c[1].parse().ok())
                    .or_else(|| w.to_lowercase().contains("no limit").then_some(0))
            }),
        }
    }

    /// The section with `self` written in it: a choice it makes replaces its line, the others stay.
    fn section(&self, now: &str) -> String {
        with_lines(
            now,
            &[
                (CHECKS, self.checks.map(|c| c.to_string())),
                (QUESTIONS, self.questions.map(|q| q.to_string())),
                (LENGTH, self.hours.map(hours_words)),
            ],
        )
    }

    /// The edit that writes these choices into the plan `text`.
    #[must_use]
    pub fn edit(&self, text: &str) -> Edit {
        let now = plan_edit::section_text(text, HEADING).unwrap_or_default();
        Edit::Section {
            heading: HEADING.to_owned(),
            text: self.section(&now),
        }
    }

    /// The rules of the shift's own these choices make, over `rules`.
    pub fn into_rules(&self, rules: &mut Map<String, Value>) {
        let mut block = |name: &str, fields: Value| {
            let held = rules
                .entry(name)
                .or_insert_with(|| Value::Object(Map::new()));
            if let (Some(held), Value::Object(fields)) = (held.as_object_mut(), fields) {
                held.extend(fields);
            }
        };
        if let Some(checks) = self.checks {
            let (profile, every) = checks.rules();
            block(
                "shift",
                json!({ "verificationProfile": profile, "verificationEvery": every }),
            );
        }
        match self.questions {
            Some(Questions::Default) => block("askOwner", json!({ "mode": "default" })),
            Some(Questions::Ask { minutes, then }) => block(
                "askOwner",
                json!({ "mode": "ask", "waitMinutes": minutes, "onTimeout": then.word() }),
            ),
            None => {}
        }
    }
}

/// The field of a command's event that names the gates it ran, as the punch list names them.
pub const RAN_GATES: &str = "gates";

/// One time a gate's command ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub at: i64,
    /// The gate, as the punch list names it.
    pub gate: String,
    pub outcome: Outcome,
    pub exit: Option<i64>,
    /// The item in hand, by its label.
    pub item: String,
}

/// Every time one of `gates` ran as a command an agent typed, oldest first.
#[must_use]
pub fn gate_runs(events: &[Event], gates: &[String]) -> Vec<Ran> {
    let mut out: Vec<Ran> = events
        .iter()
        .filter(|e| e.kind == Kind::Command)
        .filter_map(|e| Observation::of(e).map(|seen| (e, seen)))
        .flat_map(|(e, seen)| {
            gates
                .iter()
                .filter(|gate| {
                    seen.shown.contains(gate.as_str())
                        || e.data
                            .get(RAN_GATES)
                            .and_then(Value::as_array)
                            .is_some_and(|ran| ran.iter().any(|r| r == gate.as_str()))
                })
                .map(|gate| Ran {
                    at: e.at,
                    gate: gate.clone(),
                    outcome: seen.outcome,
                    exit: seen.exit,
                    item: e.item.clone(),
                })
                .collect::<Vec<_>>()
        })
        .collect();
    out.sort_by_key(|r| r.at);
    out
}

/// Where a shift's checks stand between two times they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    /// When they last ran; `None` when they have not yet.
    pub last: Option<i64>,
    /// How many items were done since; every done item before the first time.
    pub items_since: u64,
    pub due: bool,
}

/// Where `checks` stand at `now`, in a shift that began at `started`. An item counts as done since
/// the checks ran when it is ticked and was worked after them; the one in hand as they ran is the
/// one they checked.
#[must_use]
pub fn standing(
    checks: Checks,
    events: &[Event],
    gates: &[String],
    ticked: &[String],
    started: i64,
    now: i64,
) -> Standing {
    let last = gate_runs(events, gates).pop();
    let since = match &last {
        None => ticked.len(),
        Some(ran) => ticked
            .iter()
            .filter(|label| {
                **label != ran.item && events.iter().any(|e| e.at > ran.at && e.item == **label)
            })
            .count(),
    };
    let items_since = u64::try_from(since).unwrap_or(u64::MAX);
    let last = last.map(|r| r.at);
    let due = match checks {
        Checks::Items(n) => items_since >= n,
        Checks::Minutes(n) => {
            now - last.unwrap_or(started) >= i64::try_from(n * 60).unwrap_or(i64::MAX)
        }
        _ => false,
    };
    Standing {
        last,
        items_since,
        due,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_reads_back_from_its_own_words_and_its_json() {
        for checks in [
            Checks::Never,
            Checks::End,
            Checks::EachItem,
            Checks::Items(3),
            Checks::Minutes(45),
        ] {
            assert_eq!(Checks::parse(&checks.to_string()), Some(checks));
            assert_eq!(Checks::from_json(&checks.to_json()), Ok(checks));
            let (profile, every) = checks.rules();
            assert_eq!(Checks::of_rules(profile, &every), Some(checks));
        }
        assert_eq!(Checks::of_rules("custom", ""), None);
        assert_eq!(Checks::parse("Every 2 hours."), Some(Checks::Minutes(120)));
        assert!(Checks::from_json(&json!({ "kind": "items", "count": 0 })).is_err());
        for questions in [
            Questions::Default,
            Questions::Ask {
                minutes: 10,
                then: OnTimeout::Default,
            },
            Questions::Ask {
                minutes: 5,
                then: OnTimeout::Defer,
            },
            Questions::Ask {
                minutes: 90,
                then: OnTimeout::Wait,
            },
        ] {
            assert_eq!(Questions::parse(&questions.to_string()), Some(questions));
            assert_eq!(Questions::from_json(&questions.to_json()), Ok(questions));
        }
    }

    #[test]
    fn a_choice_is_written_over_its_own_line_and_the_rest_of_the_section_stays() {
        let plan = "# Punch List — Harbour\n\n## Gates\n\n- `npm test`\n\n## Items\n";
        assert_eq!(Choices::of(plan), Choices::default());
        let first = Choices {
            checks: Some(Checks::Items(2)),
            hours: Some(5),
            ..Choices::default()
        };
        let one = plan_edit::apply(plan, &first.edit(plan)).unwrap();
        assert_eq!(Choices::of(&one), first);
        let noted = one.replace(
            "- Length: 5 hours",
            "- Length: 5 hours\n- Mina watches the first hour.",
        );
        let second = Choices {
            checks: Some(Checks::End),
            questions: Some(Questions::Default),
            hours: Some(0),
        };
        let two = plan_edit::apply(&noted, &second.edit(&noted)).unwrap();
        assert_eq!(Choices::of(&two), second);
        assert!(
            two.contains("Mina watches the first hour.") && two.matches("Checks:").count() == 1
        );
    }

    #[test]
    fn the_rules_take_the_choices_and_keep_what_else_they_hold() {
        let mut rules = json!({ "shift": { "isolation": "worktree" } })
            .as_object()
            .unwrap()
            .clone();
        Choices {
            checks: Some(Checks::Minutes(30)),
            questions: Some(Questions::Ask {
                minutes: 10,
                then: OnTimeout::Wait,
            }),
            hours: Some(2),
        }
        .into_rules(&mut rules);
        assert_eq!(
            Value::Object(rules),
            json!({
                "shift": { "isolation": "worktree", "verificationProfile": "custom", "verificationEvery": "30 minutes" },
                "askOwner": { "mode": "ask", "waitMinutes": 10, "onTimeout": "wait" },
            })
        );
    }

    #[test]
    fn checks_are_due_by_the_items_done_or_the_minutes_passed_since_they_ran() {
        let event = |at: i64, item: &str, shown: &str| {
            Event {
            id: at.to_string(),
            at,
            kind: Kind::Command,
            worker: String::new(),
            item: item.into(),
            reason: String::new(),
            data: json!({ "shown": shown, "outcome": "passed", "exit": 0, "gates": if shown.starts_with("cd ") { vec!["npm test"] } else { vec![] } })
                .as_object()
                .unwrap()
                .clone(),
        }
        };
        let gates = ["npm test".to_owned()];
        let names = |all: &[&str]| all.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let mut log = vec![event(10, "1. Lamp", "ls"), event(20, "2. Bell", "ls")];
        let stand = |log: &[Event], ticked: &[&str], checks, now| {
            standing(checks, log, &gates, &names(ticked), 0, now)
        };
        assert!(!stand(&log, &["1. Lamp"], Checks::Items(2), 25).due);
        assert!(stand(&log, &["1. Lamp", "2. Bell"], Checks::Items(2), 25).due);
        // They run with the third item in hand, so it is checked and the count starts again.
        log.extend([
            event(30, "3. Buoy", "cd app (+3 lines)"),
            event(40, "3. Buoy", "git commit"),
            event(50, "4. Rope", "ls"),
        ]);
        let after = stand(
            &log,
            &["1. Lamp", "2. Bell", "3. Buoy", "4. Rope"],
            Checks::Items(2),
            60,
        );
        assert_eq!(
            after,
            Standing {
                last: Some(30),
                items_since: 1,
                due: false
            }
        );
        assert!(!stand(&log, &[], Checks::Minutes(1), 89).due);
        assert!(stand(&log, &[], Checks::Minutes(1), 90).due);
        assert!(!stand(&log, &[], Checks::EachItem, 900).due);
    }
}
