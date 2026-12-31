//! Who works a plan's shift: the agent that coordinates it, how many agents may work at once and
//! which agents they are. Each is a line under the list's `## Shift`, so a plan starts with the
//! same people from the app, a conversation and a terminal.

use std::fmt;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

use crate::agent_identity::{Seat, SEAT_PARTS};
use crate::assignment::{Assignment, Switch, Unreadable};
use crate::assignment_places::written_json;
use crate::commit_policy::Commits;
use crate::plan_edit::{self, Edit, ShiftLine};
use crate::shift_choices::{said, HEADING};
use crate::worker_seats::{self, Role, Who};
use crate::written_list;

pub(crate) const MAIN: &str = "Main";
pub(crate) const BUILDERS: &str = "Builders";
/// The line that says whether the coordinator works items beside its Builders.
const COORDINATOR: &str = "Coordinator";
/// The lines that say who works a list, by their names.
pub(crate) const LINES: [&str; 4] = [MAIN, COORDINATOR, BUILDERS, crate::commit_policy::LINE];
/// What that line says of one that builds nothing itself.
const ONLY_DIRECTS: &str = "directs only";
/// The words that take that back.
const WORKS_TOO: &str = "works too";
/// The word an earlier plan gives the line; read, and replaced when the line is written again.
pub(crate) const EARLIER_BUILDERS: &str = "Helpers";

/// What the section's line about its Builders says.
pub(crate) fn builders_said(section: &str) -> Option<&str> {
    said(section, BUILDERS).or_else(|| said(section, EARLIER_BUILDERS))
}

static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").expect("compiles"));
static COUNTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:(\d+)\s*[x×]?\s+)?(.+)$").expect("compiles"));

/// How many Builders may work at once, and the agents they are, each with how many.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Builders {
    pub at_once: u64,
    /// Empty when the plan leaves which agents to the coordinator.
    pub seats: Vec<(u64, Assignment)>,
}

impl fmt::Display for Builders {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.at_once == 0 {
            return f.write_str("none");
        }
        write!(f, "at most {} at once", self.at_once)?;
        for (i, (count, seat)) in self.seats.iter().enumerate() {
            let lead = if i == 0 { ": " } else { "; " };
            write!(f, "{lead}{count} × {seat}")?;
        }
        Ok(())
    }
}

fn any(_: &str) -> bool {
    true
}

/// A seat that names a host; `none` is not one.
fn seat(words: &str) -> Option<Seat> {
    worker_seats::parse(words, &any, &any).and_then(Who::seat)
}

/// The seat of `said` when it is on `host`.
fn on<'a>(said: &'a Assignment, host: &str) -> Option<&'a Seat> {
    said.seat.as_ref().filter(|s| s.host == host)
}

/// How many Builders the words of a `Builders` line let work at once; `None` for words that give no
/// number.
pub(crate) fn at_once(words: &str) -> Option<u64> {
    let words = words.trim().trim_end_matches('.');
    if matches!(words.to_lowercase().as_str(), "none" | "no" | "never") {
        return Some(0);
    }
    let head = words.split(':').next().unwrap_or_default();
    NUMBER.find(head)?.as_str().parse().ok()
}

/// Where the entries of a `Builders` line's words are, after its colon.
pub(crate) fn builder_entries(words: &str) -> Vec<Range<usize>> {
    let kept = words.trim_end().trim_end_matches('.');
    let Some(colon) = kept.find(':') else {
        return Vec::new();
    };
    written_list::entries(&kept[colon + 1..], &[';'], &[])
        .into_iter()
        .map(|at| colon + 1 + at.start..colon + 1 + at.end)
        .collect()
}

/// How many Builders one entry asks for, and the words that say who they are. A number too large
/// to count is read as part of the words, which then cannot be read.
pub(crate) fn counted(entry: &str) -> (u64, &str) {
    COUNTED
        .captures(entry)
        .and_then(|found| {
            let count = found.get(1).map_or(Some(1), |n| n.as_str().parse().ok())?;
            Some((count, found.get(2)?.as_str()))
        })
        .unwrap_or((1, entry))
}

/// The words of a `Builders` line with `to` as how many may work at once; `none` for nobody.
pub(crate) fn with_at_once(words: &str, to: u64) -> String {
    if to == 0 {
        return "none".to_owned();
    }
    let head = words.split(':').next().unwrap_or_default();
    match (at_once(words), NUMBER.find(head)) {
        (Some(now), _) if now == to => words.to_owned(),
        (Some(_), Some(found)) => {
            format!("{}{to}{}", &words[..found.start()], &words[found.end()..])
        }
        _ => format!("at most {to} at once"),
    }
}

/// Why the words a person wrote for a plan's Builders cannot be taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Misworded {
    /// They do not say how many may work at once, and then the agents.
    Form,
    /// An entry cannot be read.
    Entry(Unreadable),
}

impl fmt::Display for Misworded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Form => f.write_str("write how many may work at once, or none, then the agents: at most 3 at once: 2 × claude"),
            Self::Entry(why) => why.fmt(f),
        }
    }
}

/// How many agents may work at once, and each entry after the colon, read on its own.
pub(crate) type Named = (u64, Vec<Result<(u64, Assignment), Unreadable>>);

impl Builders {
    /// The agents `words` name; `None` for words that give no number.
    #[must_use]
    pub fn parse(words: &str) -> Option<Self> {
        let (at_once, named) = Self::read(words, &any, &any)?;
        Some(Self {
            at_once,
            seats: named.into_iter().filter_map(Result::ok).collect(),
        })
    }

    /// As [`Self::parse`], for words a person just wrote.
    ///
    /// # Errors
    /// They give no number, or an entry cannot be read, in words that name it.
    pub fn strict(
        words: &str,
        known: &dyn Fn(&str) -> bool,
        name_ok: &dyn Fn(&str) -> bool,
    ) -> Result<Self, Misworded> {
        let (at_once, named) = Self::read(words, known, name_ok).ok_or(Misworded::Form)?;
        let head = words.split(':').next().unwrap_or_default().trim();
        let says_only_a_number = head.parse::<u64>().is_ok()
            || head == format!("at most {at_once} at once")
            || at_once == 0;
        if !says_only_a_number {
            return Err(Misworded::Form);
        }
        let seats = named
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(Misworded::Entry)?;
        Ok(Self { at_once, seats })
    }

    /// What `words` say, with each entry that cannot be read and why; `None` for words that give
    /// no number. `known` and `name_ok` are as [`Assignment::read`] takes them.
    pub(crate) fn read(
        words: &str,
        known: &dyn Fn(&str) -> bool,
        name_ok: &dyn Fn(&str) -> bool,
    ) -> Option<Named> {
        let at_once = at_once(words)?;
        let entries = builder_entries(words)
            .into_iter()
            .map(|at| {
                let (count, said) = counted(&words[at]);
                Assignment::read(said, known, name_ok).map(|said| (count, said))
            })
            .collect();
        Some((at_once, entries))
    }

    /// How many of `host` on `model` the plan asks for; `None` when it names no such agent. A
    /// seat that names no model is any model of its host.
    #[must_use]
    pub fn wanted(&self, host: &str, model: &str) -> Option<u64> {
        let named: Vec<u64> = self
            .seats
            .iter()
            .filter(|(_, said)| {
                on(said, host).is_some_and(|s| s.model.as_deref().is_none_or(|m| m == model))
            })
            .map(|(count, _)| *count)
            .collect();
        (!named.is_empty()).then(|| named.iter().sum())
    }

    /// Whether an agent of this plan on `host` and `model` counts as the seat `wanted` found for
    /// `asked`: the same host, and the same model unless the seat names none.
    #[must_use]
    pub fn same_seat(&self, host: &str, asked: &str, model: &str) -> bool {
        self.seats.iter().any(|(_, said)| {
            on(said, host)
                .is_some_and(|s| s.model.as_deref().is_none_or(|m| m == asked && m == model))
        })
    }
}

/// The edit that has at most `to` Builders work at once on the plan `text`: 0 for none, which names
/// nobody either, and `None` leaves it to the contract's words.
#[must_use]
pub fn at_once_edit(text: &str, to: Option<u64>) -> Edit {
    let section = plan_edit::section_text(text, HEADING).unwrap_or_default();
    let now = builders_said(&section).unwrap_or_default();
    Edit::Shift {
        set: vec![ShiftLine {
            name: BUILDERS,
            earlier: Some(EARLIER_BUILDERS),
            words: to.map_or_default(|n| with_at_once(now, n)),
        }],
    }
}

/// Who works the shift of the plan `text`, each line and entry as it is written, in the shape of the
/// app's contract. `known` and `name_ok` are as [`Assignment::read`] takes them.
#[must_use]
pub fn as_written(
    text: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Value {
    let section = plan_edit::section_text(text, HEADING).unwrap_or_default();
    let written = |words: &str| written_json(words, known, name_ok, false);
    let words = builders_said(&section).unwrap_or_default();
    json!({
        "coordinator": written(said(&section, MAIN).unwrap_or_default()),
        "onlyDirects": only_directs(&section),
        "builders": at_once(words).map(|at_once| json!({
            "atOnce": at_once,
            "seats": builder_entries(words).into_iter().map(|at| {
                let (count, who) = counted(&words[at]);
                json!({ "count": count, "seat": written(who) })
            }).collect::<Vec<_>>(),
        })),
    })
}

/// Whether the `Shift` section has the coordinator only direct its Builders.
fn only_directs(section: &str) -> bool {
    said(section, COORDINATOR).is_some_and(|words| {
        let words = words.to_lowercase();
        words.contains(ONLY_DIRECTS) || words.contains("only directs")
    })
}

/// What a plan says about who works its shift; a line it does not have is not said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Team {
    /// The agent its `Main` line names.
    pub main: Option<Seat>,
    /// Everything its `Main` line says.
    pub coordinator: Option<Assignment>,
    pub builders: Option<Builders>,
    /// Whether the plan has its coordinator only direct its Builders; without that word it works too.
    pub only_directs: bool,
}

/// One change to who works a shift; a part left out stays, and `Some(None)` takes its line off.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub main: Option<Option<Assignment>>,
    pub builders: Option<Option<Builders>>,
    /// Whether the coordinator only directs its Builders.
    pub only_directs: Option<bool>,
}

/// The seat the app's contract shapes as `v`.
///
/// # Errors
/// It is not one, in words a person reads.
pub fn seat_of(v: &Value) -> Result<Seat, String> {
    let part = |key: &str| match &v[key] {
        Value::Null => Ok(String::new()),
        Value::String(s) if !s.contains(char::is_whitespace) => Ok(s.clone()),
        _ => Err(format!("{key} is one word")),
    };
    let mut words = Vec::new();
    for key in SEAT_PARTS {
        words.push((key, part(key)?));
    }
    let said = Seat::of_parts(|key| {
        let found = words.iter().find(|(name, _)| *name == key);
        found.map_or_default(|(_, said)| said.clone())
    });
    seat(&said.text()).ok_or_else(|| {
        "name an agent, and the model and effort it runs with: an effort needs a model".to_owned()
    })
}

/// A seat as the app's contract shapes it: a part it does not name is not said.
#[must_use]
pub fn seat_json(s: &Seat) -> Value {
    let mut out = s.to_json();
    if let Some(parts) = out.as_object_mut() {
        parts.retain(|_, said| !said.is_null());
    }
    out
}

impl Change {
    /// The change the fields `coordinator`, `builders` and `onlyDirects` of `v` ask for.
    ///
    /// # Errors
    /// It is not one, in words a person reads.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let main = match v.get("coordinator") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(said) => Some(Some(Assignment::from_json(said)?)),
        };
        let builders = match v.get("builders") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(h) => {
                let seats = h["seats"]
                    .as_array()
                    .map_or_default(Vec::as_slice)
                    .iter()
                    .map(|s| {
                        let count = s["count"]
                            .as_u64()
                            .filter(|n| *n > 0)
                            .ok_or("each Builder's model says how many, from 1")?;
                        Ok((count, Assignment::from_json(&s["seat"])?))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let at_once = h["atOnce"]
                    .as_u64()
                    .ok_or("a whole number says how many Builders may work at once")?;
                if at_once == 0 && !seats.is_empty() {
                    return Err("with no Builders there are no Builder models to name".to_owned());
                }
                Some(Some(Builders { at_once, seats }))
            }
        };
        let only_directs = match v.get("onlyDirects") {
            None => None,
            Some(said) => Some(said.as_bool().ok_or("onlyDirects is true or false")?),
        };
        Ok(Self {
            main,
            builders,
            only_directs,
        })
    }

    /// The edit that writes this change into a plan.
    #[must_use]
    pub fn edit(&self) -> Edit {
        let words = |said: Option<String>| said.unwrap_or_default();
        let mut set = Vec::new();
        if let Some(main) = &self.main {
            set.push(ShiftLine {
                name: MAIN,
                earlier: None,
                words: words(main.as_ref().map(ToString::to_string)),
            });
        }
        if let Some(builders) = &self.builders {
            set.push(ShiftLine {
                name: BUILDERS,
                earlier: Some(EARLIER_BUILDERS),
                words: words(builders.as_ref().map(ToString::to_string)),
            });
        }
        if let Some(only) = self.only_directs {
            set.push(ShiftLine {
                name: COORDINATOR,
                earlier: None,
                words: if only { ONLY_DIRECTS } else { "" }.to_owned(),
            });
        }
        Edit::Shift { set }
    }
}

/// The line about who works a plan that the option `--<name>` of a command stands for; `None` when it
/// is no such line.
#[must_use]
pub fn line_named(name: &str) -> Option<&'static str> {
    LINES
        .into_iter()
        .chain(Role::ALL.into_iter().map(Role::label))
        .find(|line| line.to_lowercase().replace(' ', "-") == name)
}

/// The edit that has the line `line`, as [`line_named`] gives it, say `words`; empty words take it off.
/// `known` and `name_ok` are as [`Assignment::read`] takes them.
///
/// # Errors
/// The line cannot say that, in words a person reads.
pub fn line_edit(
    line: &str,
    words: &str,
    known: &dyn Fn(&str) -> bool,
    name_ok: &dyn Fn(&str) -> bool,
) -> Result<Edit, String> {
    let off = words.is_empty();
    if let Some(role) = Role::ALL.into_iter().find(|role| role.label() == line) {
        return Ok(Edit::Roles {
            set: vec![(role, words.to_owned())],
        });
    }
    let change = match line {
        MAIN => Change {
            main: Some(if off {
                None
            } else {
                Some(Assignment::read(words, known, name_ok).map_err(|why| why.to_string())?)
            }),
            ..Change::default()
        },
        BUILDERS => Change {
            builders: Some(if off {
                None
            } else {
                Some(Builders::strict(words, known, name_ok).map_err(|why| why.to_string())?)
            }),
            ..Change::default()
        },
        COORDINATOR => Change {
            only_directs: Some(match words {
                "" | WORKS_TOO => false,
                ONLY_DIRECTS => true,
                _ => return Err(format!("write {ONLY_DIRECTS}, or {WORKS_TOO}")),
            }),
            ..Change::default()
        },
        _ if off => return Ok(Commits::edit(None)),
        _ => {
            return Commits::from_key(words)
                .map(|who| Commits::edit(Some(who)))
                .ok_or_else(|| "write builders, or coordinator".to_owned())
        }
    };
    Ok(change.edit())
}

/// The plan `text` with `skills` as those its coordinator works with, whatever else the plan says of
/// it kept.
///
/// # Errors
/// The plan's text cannot take the line.
pub fn with_skills(text: &str, skills: &[Switch]) -> Result<String, plan_edit::Refused> {
    let coordinator = Assignment {
        skills: skills.to_vec(),
        ..Team::of(text).coordinator.unwrap_or_default()
    };
    let change = Change {
        main: Some(Some(coordinator)),
        ..Change::default()
    };
    plan_edit::apply(text, &change.edit())
}

impl Team {
    /// What the punch list or plan `text` says.
    #[must_use]
    pub fn of(text: &str) -> Self {
        let section = plan_edit::section_text(text, HEADING).unwrap_or_default();
        let coordinator =
            said(&section, MAIN).and_then(|words| Assignment::read(words, &any, &any).ok());
        Self {
            main: coordinator.as_ref().and_then(|said| said.seat.clone()),
            coordinator,
            builders: builders_said(&section).and_then(Builders::parse),
            only_directs: only_directs(&section),
        }
    }

    /// Whether a coordinator with `at_work` Builders at work has nothing to do until one of them
    /// ends: its plan has it only direct, and allows no more Builders at once.
    #[must_use]
    pub fn directs_all_it_may(&self, at_work: usize) -> bool {
        self.only_directs
            && self.builders.as_ref().is_some_and(|allowed| {
                allowed.at_once > 0 && u64::try_from(at_work).unwrap_or(u64::MAX) >= allowed.at_once
            })
    }

    /// As the app's contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "coordinator": self.coordinator.as_ref().map(Assignment::to_json),
            "onlyDirects": self.only_directs,
            "builders": self.builders.as_ref().map(|h| json!({
                "atOnce": h.at_once,
                "seats": h.seats.iter().map(|(count, s)| json!({ "count": count, "seat": s.to_json() })).collect::<Vec<_>>(),
            })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Builders, Change, Team};
    use crate::plan_edit;
    use serde_json::json;

    #[test]
    fn only_a_coordinator_said_to_direct_waits_with_its_builders_full() {
        let team = |lines: &str| Team::of(&format!("## Shift\n\n{lines}\n\n## Items\n"));
        let two = "- Builders: at most 2 at once";
        let directs = team(&format!("{two}\n- Coordinator: directs only"));
        assert!(directs.directs_all_it_may(2));
        assert!(!directs.directs_all_it_may(1), "a second Builder may start");
        assert!(!team(two).directs_all_it_may(2), "it works too");
        assert!(!team("- Coordinator: directs only").directs_all_it_may(2));
        let only = |to| Change {
            only_directs: Some(to),
            ..Change::default()
        };
        let written = plan_edit::apply("# Plan\n", &only(true).edit()).expect("written");
        assert!(Team::of(&written).only_directs, "{written}");
        let off = plan_edit::apply(&written, &only(false).edit()).expect("written");
        assert!(!Team::of(&off).only_directs, "{off}");
        let alone = team("- Builders: none\n- Coordinator: directs only");
        assert!(!alone.directs_all_it_may(0), "nobody else works the items");
    }

    const PLAN: &str = "# Punch List — Tides\n\n## Shift\n\n- Checks: never\n\n## Items\n\n- [ ] **1. Read.** <!-- id: r1ad -->\n";

    #[test]
    fn what_is_chosen_is_written_and_read_back_the_same() {
        let asked = json!({
            "onlyDirects": false,
            "coordinator": { "host": "claude", "model": "claude-opus-5-5", "effort": "high" },
            "builders": { "atOnce": 3, "seats": [
                { "count": 2, "seat": { "host": "cursor", "model": "grok-4.7" } },
                { "count": 1, "seat": { "host": "codex" } },
            ] },
        });
        let change = Change::from_json(&asked).expect("a change");
        let text = plan_edit::apply(PLAN, &change.edit()).expect("written");
        assert!(text.contains("- Checks: never\n- Main: claude model claude-opus-5-5 effort high\n- Builders: at most 3 at once: 2 × cursor model grok-4.7; 1 × codex"));
        assert_eq!(Team::of(&text).to_json(), asked);
        let off = Change::from_json(&json!({ "coordinator": null })).expect("a change");
        let text = plan_edit::apply(&text, &off.edit()).expect("written");
        assert_eq!(Team::of(&text).main, None);
        assert!(Team::of(&text).builders.is_some());
    }

    #[test]
    fn characters_and_skills_are_written_and_read_back_for_each_agent() {
        let ada = json!({ "id": "k3x9", "name": "Ada; \"of\" 2" });
        let asked = json!({
            "onlyDirects": false,
            "coordinator": { "host": "claude", "model": "opus", "character": ada,
                "skills": [{ "source": "personal", "key": "pdf", "on": false }] },
            "builders": { "atOnce": 3, "seats": [
                { "count": 2, "seat": { "host": "cursor", "character": ada,
                    "skills": [{ "source": "personal", "key": "pdf", "on": true }] } },
                { "count": 1, "seat": { "character": "none" } },
            ] },
        });
        let change = Change::from_json(&asked).expect("a change");
        let text = plan_edit::apply(PLAN, &change.edit()).expect("written");
        let team = Team::of(&text);
        assert_eq!(team.to_json(), asked);
        assert_eq!(
            team.main
                .as_ref()
                .map(crate::agent_identity::Seat::text)
                .as_deref(),
            Some("claude model opus")
        );
        let builders = team.builders.expect("builders");
        assert_eq!(builders.wanted("cursor", "grok"), Some(2));
        let again =
            Change::from_json(&json!({ "coordinator": { "host": "claude", "model": "opus" } }))
                .expect("a change");
        let text = plan_edit::apply(&text, &again.edit()).expect("written");
        assert!(text.contains("- Main: claude model opus\n"));
    }

    #[test]
    fn a_plan_in_earlier_words_is_read_and_changed_in_its_one_line() {
        let plan = PLAN
            .replace("- Checks: never", "- Helpers: at most 2 at once")
            .replace("## Shift", "## Run");
        assert_eq!(Team::of(&plan).builders.map(|b| b.at_once), Some(2));
        let change = Change::from_json(&json!({ "builders": { "atOnce": 3, "seats": [] } }))
            .expect("a change");
        let text = plan_edit::apply(&plan, &change.edit()).expect("written");
        assert_eq!(Team::of(&text).builders.map(|b| b.at_once), Some(3));
        assert_eq!(text.matches("at once").count(), 1, "{text}");
        assert_eq!(text.matches("## ").count(), 2, "{text}");
    }

    #[test]
    fn agents_read_as_a_person_writes_them() {
        assert_eq!(Builders::parse("none"), Some(Builders::default()));
        assert_eq!(Builders::parse("2").map(|h| h.at_once), Some(2));
        assert_eq!(Builders::parse("as needed"), None);
        let h = Builders::parse("at most 3 at once: 2 cursor model grok; codex").expect("builders");
        assert_eq!(h.wanted("cursor", "grok"), Some(2));
        assert_eq!(h.wanted("codex", "any"), Some(1));
        assert_eq!(h.wanted("claude", ""), None);
        assert!(h.same_seat("codex", "a", "b"));
        assert!(!h.same_seat("cursor", "grok", "other"));
    }
}
