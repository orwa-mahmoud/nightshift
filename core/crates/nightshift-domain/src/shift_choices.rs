//! How one shift works: when its checks run, what happens to a question only the owner can answer,
//! how long it may last, whether the agent commits its work and pushes it, and whether it fixes every
//! bug it finds. They are kept in rules, the project's, a plan's or a shift's own, so a plan starts the same way from the app, a
//! conversation and a terminal.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::ask::{Mode, OnTimeout};
use crate::commit_policy::Commits;
use crate::events::{Event, Kind};
use crate::observed::{Observation, Outcome};
use crate::plan_edit::{self, Edit, ShiftLine};
use crate::team::{at_once, builders_said, BUILDERS};

/// The heading the lines stand under.
pub const HEADING: &str = "Shift";
/// What a plan written earlier calls that heading; read, and replaced when the section is written
/// again.
pub(crate) const EARLIER_HEADING: &str = "Run";
const CHECKS: &str = "Checks";
const QUESTIONS: &str = "Questions";
const LENGTH: &str = "Length";
/// The lines a plan written earlier says these settings in, by their names.
pub(crate) const LINES: [&str; 3] = [CHECKS, QUESTIONS, LENGTH];
const COMMIT: &str = "Commit";
const PUSH: &str = "Push";
const BUGS: &str = "Bugs";
/// The rules' key, in the `shift` block, of whether the agent commits its work.
pub const COMMIT_RULE: &str = "commit";
/// The rules' key, in the `shift` block, of whether the agent pushes what it commits.
pub const PUSH_RULE: &str = "push";
/// The rules' key, in the `shift` block, of whether the agent fixes every bug it finds on the way.
pub const BUGS_RULE: &str = "fixBugs";
/// Whether the agent commits its work when no rule says.
pub const DEFAULT_COMMIT: bool = true;
/// Whether the agent pushes what it commits when no rule says.
pub const DEFAULT_PUSH: bool = false;
/// Whether the agent fixes every bug it finds on the way when no rule says.
pub const DEFAULT_BUGS: bool = true;
/// The minutes a shift waits for the owner's answer when no rule says.
pub const DEFAULT_WAIT_MINUTES: u64 = 10;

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
    /// The choice the rules' `askOwner` block makes: its mode, the minutes it waits and what
    /// happens after them, each left out read as its default.
    #[must_use]
    pub fn of_rules(mode: Mode, minutes: Option<u64>, then: Option<OnTimeout>) -> Self {
        match mode {
            Mode::Default => Self::Default,
            Mode::Ask => Self::Ask {
                minutes: minutes.filter(|m| *m > 0).unwrap_or(DEFAULT_WAIT_MINUTES),
                then: then.unwrap_or_default(),
            },
        }
    }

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

/// Whether the agent commits its work, in the words it is told.
#[must_use]
pub fn commit_words(commit: bool) -> &'static str {
    if commit {
        "commit your work, as many commits as you judge unless the contract says"
    } else {
        "leave your changes uncommitted for the person to review"
    }
}

/// Whether the agent pushes what it commits, in the words it is told.
#[must_use]
pub fn push_words(push: bool) -> &'static str {
    if push {
        "push your commits to the branch's remote as you make them, without force"
    } else {
        "do not push, except where an item says to"
    }
}

/// Whether the agent fixes every bug it finds on the way, in the words it is told.
#[must_use]
pub fn bugs_words(fix: bool) -> &'static str {
    if fix {
        "fix every bug you find on the way, and record it in the snag log with its fix"
    } else {
        "fix a bug only in this shift's own work; any other goes in the snag log, open, and its code stays as it is, whatever the contract says"
    }
}

/// The bugs choice `said` names: `fix`, or `note` (record what is outside the shift's own work), in
/// any case.
#[must_use]
pub fn bugs_said(said: &str) -> Option<bool> {
    let said = said.trim().to_lowercase();
    if said.contains("note") || said.contains("own work") || said == "false" {
        Some(false)
    } else {
        (said.contains("fix") || said == "true").then_some(true)
    }
}

/// The commit choice `said` names: `commit`, or `leave` (uncommitted), in any case.
#[must_use]
pub fn commit_said(said: &str) -> Option<bool> {
    let said = said.trim().to_lowercase();
    if said.contains("leave") || said.contains("uncommitted") || said == "false" {
        Some(false)
    } else {
        (said.contains("commit") || said == "true").then_some(true)
    }
}

/// The push choice `said` names: `push`, or `do not push`, in any case.
#[must_use]
pub fn push_said(said: &str) -> Option<bool> {
    let said = said.trim().to_lowercase();
    if said.contains("not") || said.contains("never") || said == "no" || said == "false" {
        Some(false)
    } else {
        (said.contains("push") || said == "yes" || said == "true").then_some(true)
    }
}

/// What a plan says about its shift; a line it does not have is the project's to say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Choices {
    pub checks: Option<Checks>,
    pub questions: Option<Questions>,
    /// Whole hours; 0 is no limit.
    pub hours: Option<u64>,
    /// Whether the agent commits its work.
    pub commit: Option<bool>,
    /// Whether the agent pushes what it commits.
    pub push: Option<bool>,
    /// Whether the agent fixes every bug it finds on the way.
    pub bugs: Option<bool>,
}

/// The lines of a plan's shift section that say something nobody can read, each by its word and
/// what it says, so the project's own choice would stand without a word.
#[must_use]
pub fn unread(text: &str) -> Vec<(&'static str, String)> {
    let section = plan_edit::section_text(text, HEADING).unwrap_or_default();
    let now = Choices::of(text);
    [
        (CHECKS, now.checks.is_none()),
        (QUESTIONS, now.questions.is_none()),
        (LENGTH, now.hours.is_none()),
        (crate::commit_policy::LINE, Commits::said(text).is_none()),
        (
            BUILDERS,
            builders_said(&section).is_some_and(|w| at_once(w).is_none()),
        ),
    ]
    .into_iter()
    .filter(|(_, is_silent)| *is_silent)
    .filter_map(|(name, _)| {
        let words = if name == BUILDERS {
            builders_said(&section)
        } else {
            said(&section, name)
        }?;
        (!words.is_empty()).then(|| (name, words.to_owned()))
    })
    .collect()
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

/// The whole hours a length says, `5 hours` or `no limit` (0), in any case.
#[must_use]
pub fn length_hours(said: &str) -> Option<u64> {
    let said = said.to_lowercase();
    COUNT
        .captures(&said)
        .filter(|c| &c[2] == "hour")
        .and_then(|c| c[1].parse().ok())
        .or_else(|| said.contains("no limit").then_some(0))
}

/// A length in the words [`length_hours`] reads back.
#[must_use]
pub fn length_words(hours: u64) -> String {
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
            hours: said(&section, LENGTH).and_then(length_hours),
            commit: None,
            push: None,
            bugs: None,
        }
    }

    /// The edit that takes the lines these choices are said on off a plan written before they
    /// were kept beside it: the plan holds only its contract's own words, and the rest of its
    /// section about the shift stays.
    #[must_use]
    pub fn lines_off() -> Edit {
        Edit::Shift {
            set: LINES
                .into_iter()
                .map(|name| ShiftLine {
                    name,
                    earlier: None,
                    words: String::new(),
                })
                .collect(),
        }
    }

    /// What a rules file says of them: only what it holds, a choice it leaves out is `None`.
    #[must_use]
    pub fn from_rules(rules: &Map<String, Value>) -> Self {
        let field = |block: &str, key: &str| rules.get(block).and_then(|b| b.get(key));
        let word = |block: &str, key: &str| field(block, key).and_then(Value::as_str);
        let checks = word("shift", "verificationProfile").and_then(|profile| {
            Checks::of_rules(
                profile,
                word("shift", "verificationEvery").unwrap_or_default(),
            )
        });
        let questions = word("askOwner", "mode").and_then(|mode| match Mode::parse(mode)? {
            Mode::Default => Some(Questions::Default),
            Mode::Ask => Some(Questions::of_rules(
                Mode::Ask,
                field("askOwner", "waitMinutes").and_then(Value::as_u64),
                word("askOwner", "onTimeout").and_then(OnTimeout::parse),
            )),
        });
        Self {
            checks,
            questions,
            hours: field("shift", "hours").and_then(Value::as_u64),
            commit: field("shift", COMMIT_RULE).and_then(Value::as_bool),
            push: field("shift", PUSH_RULE).and_then(Value::as_bool),
            bugs: field("shift", BUGS_RULE).and_then(Value::as_bool),
        }
    }

    /// These choices, each one they leave out taken from `earlier`.
    #[must_use]
    pub fn or(self, earlier: Self) -> Self {
        Self {
            checks: self.checks.or(earlier.checks),
            questions: self.questions.or(earlier.questions),
            hours: self.hours.or(earlier.hours),
            commit: self.commit.or(earlier.commit),
            push: self.push.or(earlier.push),
            bugs: self.bugs.or(earlier.bugs),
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
        if let Some(commit) = self.commit {
            block("shift", json!({ COMMIT_RULE: commit }));
        }
        if let Some(push) = self.push {
            block("shift", json!({ PUSH_RULE: push }));
        }
        if let Some(bugs) = self.bugs {
            block("shift", json!({ BUGS_RULE: bugs }));
        }
        match self.hours {
            Some(0) => {
                if let Some(shift) = rules.get_mut("shift").and_then(Value::as_object_mut) {
                    shift.remove("hours");
                }
            }
            Some(hours) => block("shift", json!({ "hours": hours })),
            None => {}
        }
    }
}

/// One of the choices, by what it decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Checks,
    Questions,
    Length,
    Commit,
    Push,
    Bugs,
}

impl Setting {
    pub const ALL: [Self; 6] = [
        Self::Questions,
        Self::Checks,
        Self::Length,
        Self::Commit,
        Self::Push,
        Self::Bugs,
    ];

    /// Its name, as a line and a person say it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Checks => CHECKS,
            Self::Questions => QUESTIONS,
            Self::Length => LENGTH,
            Self::Commit => COMMIT,
            Self::Push => PUSH,
            Self::Bugs => BUGS,
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|s| s.name().eq_ignore_ascii_case(word.trim()))
    }

    /// `rules` without this choice, so the next file or the built-in answers for it again.
    pub fn take_off(self, rules: &mut Map<String, Value>) {
        let keys: &[(&str, &str)] = match self {
            Self::Checks => &[
                ("shift", "verificationProfile"),
                ("shift", "verificationEvery"),
            ],
            Self::Questions => &[
                ("askOwner", "mode"),
                ("askOwner", "waitMinutes"),
                ("askOwner", "onTimeout"),
            ],
            Self::Length => &[("shift", "hours")],
            Self::Commit => &[("shift", COMMIT_RULE)],
            Self::Push => &[("shift", PUSH_RULE)],
            Self::Bugs => &[("shift", BUGS_RULE)],
        };
        for (block, key) in keys {
            if let Some(held) = rules.get_mut(*block).and_then(Value::as_object_mut) {
                held.remove(*key);
                if held.is_empty() {
                    rules.remove(*block);
                }
            }
        }
    }
}

/// The settings a shift works under now, as it is told them: what happens to a question only the
/// owner can answer, when its checks run, when it ends, whether its work is committed and pushed, and
/// which bugs it fixes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InForce {
    pub questions: Questions,
    /// `None` when the punch list says it in words of its own.
    pub checks: Option<Checks>,
    /// When the shift ends, as a message names the moment; `None` for no limit.
    pub until: Option<String>,
    /// Whether the agent commits its work.
    pub commit: bool,
    /// Whether the agent pushes what it commits.
    pub push: bool,
    /// Whether the agent fixes every bug it finds on the way.
    pub bugs: bool,
}

impl InForce {
    /// One line a setting, `Name: words`, in the order a person reads them.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        Setting::ALL
            .into_iter()
            .map(|setting| format!("{}: {}", setting.name(), self.words(setting)))
            .collect()
    }

    /// What `setting` is now, in words.
    #[must_use]
    pub fn words(&self, setting: Setting) -> String {
        match setting {
            Setting::Questions => self.questions.to_string(),
            Setting::Checks => self.checks.map_or_else(
                || "as the punch list says in its own words".to_owned(),
                |c| c.to_string(),
            ),
            Setting::Length => self.until.as_ref().map_or_else(
                || "no limit, the shift ends when every item is done".to_owned(),
                |at| format!("until {at}, then start nothing new"),
            ),
            Setting::Commit => commit_words(self.commit).to_owned(),
            Setting::Push => push_words(self.push).to_owned(),
            Setting::Bugs => bugs_words(self.bugs).to_owned(),
        }
    }

    /// The block an agent is given: a heading line, then a line for each setting.
    #[must_use]
    pub fn block(&self) -> String {
        let mut out = "settings in force:\n".to_owned();
        for line in self.lines() {
            out.push_str("- ");
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    /// The settings that differ from the `told` lines, as [`Self::lines`] said them, each with
    /// what it was: empty when none does. A setting the lines do not name counts as changed.
    #[must_use]
    pub fn changes(&self, told: &[String]) -> Vec<String> {
        Setting::ALL
            .into_iter()
            .filter_map(|setting| {
                let now = self.words(setting);
                let was = told.iter().find_map(|line| {
                    line.strip_prefix(setting.name())?
                        .strip_prefix(": ")
                        .map(str::to_owned)
                });
                match was {
                    Some(was) if was == now => None,
                    Some(was) => Some(format!("{}: {now} (was {was})", setting.name())),
                    None => Some(format!("{}: {now}", setting.name())),
                }
            })
            .collect()
    }
}

/// The field of a command's event that names the gates it ran, as the punch list names them.
pub const RAN_GATES: &str = "gates";
/// Set beside [`RAN_GATES`] when those are the gates the command started, and none that a script it
/// was given only names. A record without it may hold such a name.
pub const STARTED: &str = "started";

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
                    let recorded = e
                        .data
                        .get(RAN_GATES)
                        .and_then(Value::as_array)
                        .is_some_and(|ran| ran.iter().any(|r| r == gate.as_str()));
                    let started = e.data.get(STARTED) == Some(&Value::Bool(true));
                    recorded && started || crate::gates::ran(&seen.shown, recorded, gate)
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
    fn an_older_plan_loses_its_setting_lines_and_keeps_the_rest_of_its_section() {
        let plan = "# Punch List — Harbour\n\n## Shift\n\n- Checks: after every 2 items\n- Length: 5 hours\n- Mina watches the first hour.\n- Builders: none\n\n## Gates\n\n- `npm test`\n\n## Items\n";
        assert_eq!(
            Choices::of(plan),
            Choices {
                checks: Some(Checks::Items(2)),
                hours: Some(5),
                ..Choices::default()
            }
        );
        let clean = plan_edit::apply(plan, &Choices::lines_off()).unwrap();
        assert_eq!(Choices::of(&clean), Choices::default());
        assert!(clean.contains("- Mina watches the first hour.\n- Builders: none\n"));
        let bare = "# P\n\n## Shift\n\n- Questions: use the default and go on\n\n## Items\n";
        assert_eq!(
            plan_edit::apply(bare, &Choices::lines_off()).unwrap(),
            "# P\n\n## Items\n"
        );
    }

    #[test]
    fn the_choices_read_back_from_the_rules_they_write_and_each_comes_off_alone() {
        let all = Choices {
            checks: Some(Checks::Items(3)),
            questions: Some(Questions::Ask {
                minutes: 20,
                then: OnTimeout::Defer,
            }),
            hours: Some(6),
            commit: Some(false),
            push: Some(true),
            bugs: Some(false),
        };
        let mut rules = Map::new();
        all.into_rules(&mut rules);
        assert_eq!(Choices::from_rules(&rules), all);
        Setting::Checks.take_off(&mut rules);
        assert_eq!(Choices::from_rules(&rules).checks, None);
        Setting::Length.take_off(&mut rules);
        Setting::Commit.take_off(&mut rules);
        Setting::Push.take_off(&mut rules);
        Setting::Bugs.take_off(&mut rules);
        assert_eq!(
            Value::Object(rules.clone()),
            json!({ "askOwner": { "mode": "ask", "waitMinutes": 20, "onTimeout": "defer" } })
        );
        Choices {
            hours: Some(0),
            ..Choices::default()
        }
        .into_rules(&mut rules);
        assert_eq!(Choices::from_rules(&rules).hours, None);
        let asked = json!({ "askOwner": { "mode": "ask" } });
        assert_eq!(
            Choices::from_rules(asked.as_object().unwrap()).questions,
            Some(Questions::Ask {
                minutes: DEFAULT_WAIT_MINUTES,
                then: OnTimeout::Default,
            })
        );
        assert_eq!(Setting::parse(" length "), Some(Setting::Length));
        for hours in [0, 1, 7] {
            assert_eq!(length_hours(&length_words(hours)), Some(hours));
        }
        for on in [true, false] {
            assert_eq!(commit_said(commit_words(on)), Some(on));
            assert_eq!(push_said(push_words(on)), Some(on));
            assert_eq!(bugs_said(bugs_words(on)), Some(on));
        }
    }

    #[test]
    fn the_settings_in_force_are_told_in_words_and_a_change_names_what_it_was() {
        let before = InForce {
            questions: Questions::Default,
            checks: Some(Checks::EachItem),
            until: Some("2026-12-21 23:00 (UTC+04:00)".to_owned()),
            commit: true,
            push: false,
            bugs: true,
        };
        assert_eq!(
            before.block(),
            "settings in force:\n- Questions: use the default and go on\n- Checks: after each item\n- Length: until 2026-12-21 23:00 (UTC+04:00), then start nothing new\n- Commit: commit your work, as many commits as you judge unless the contract says\n- Push: do not push, except where an item says to\n- Bugs: fix every bug you find on the way, and record it in the snag log with its fix\n"
        );
        let later = InForce {
            until: Some("2026-12-22 01:00 (UTC+04:00)".to_owned()),
            ..before.clone()
        };
        assert_eq!(
            later.changes(&before.lines()),
            ["Length: until 2026-12-22 01:00 (UTC+04:00), then start nothing new (was until 2026-12-21 23:00 (UTC+04:00), then start nothing new)"]
        );
        assert_eq!(later.changes(&later.lines()), Vec::<String>::new());
        assert_eq!(later.changes(&[]).len(), Setting::ALL.len());
        let open = InForce {
            until: None,
            checks: None,
            ..before
        };
        assert_eq!(
            open.lines()[1..3],
            [
                "Checks: as the punch list says in its own words".to_owned(),
                "Length: no limit, the shift ends when every item is done".to_owned()
            ]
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
            commit: Some(false),
            ..Choices::default()
        }
        .into_rules(&mut rules);
        assert_eq!(
            Value::Object(rules),
            json!({
                "shift": { "isolation": "worktree", "verificationProfile": "custom", "verificationEvery": "30 minutes", "hours": 2, "commit": false },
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
