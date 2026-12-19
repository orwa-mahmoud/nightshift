//! Who works a plan's run: the agent that coordinates it, how many agents may work at once and
//! which agents they are. Each is a line under the contract's `## Run`, so a plan starts with the
//! same people from the app, a conversation and a terminal.

use std::fmt;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

use crate::plan_edit::{self, Edit};
use crate::run_choices::{renamed, said, with_lines, HEADING};
use crate::worker_seats::{self, Seat};

const MAIN: &str = "Main";
const BUILDERS: &str = "Builders";
/// The word an earlier plan gives the line; read, and replaced when the line is written again.
const EARLIER_BUILDERS: &str = "Helpers";

static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").expect("compiles"));
static COUNTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:(\d+)\s*[x×]?\s+)?(.+)$").expect("compiles"));

/// How many Builders may work at once, and the agents they are, each with how many.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Builders {
    pub at_once: u64,
    /// Empty when the plan leaves which agents to the coordinator.
    pub seats: Vec<(u64, Seat)>,
}

impl fmt::Display for Builders {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.at_once == 0 {
            return f.write_str("none");
        }
        write!(f, "at most {} at once", self.at_once)?;
        for (i, (count, seat)) in self.seats.iter().enumerate() {
            let lead = if i == 0 { ": " } else { "; " };
            write!(f, "{lead}{count} × {}", worker_seats::render(seat))?;
        }
        Ok(())
    }
}

fn any(_: &str) -> bool {
    true
}

/// A seat that names a host; `none` is not one.
fn seat(words: &str) -> Option<Seat> {
    worker_seats::parse(words, &any, &any).filter(|s| *s != Seat::None)
}

impl Builders {
    /// The agents `words` name; `None` for words that give no number.
    #[must_use]
    pub fn parse(words: &str) -> Option<Self> {
        let words = words.trim().trim_end_matches('.');
        if matches!(words.to_lowercase().as_str(), "none" | "no" | "never") {
            return Some(Self::default());
        }
        let (head, named) = words.split_once(':').unwrap_or((words, ""));
        let at_once = NUMBER.find(head)?.as_str().parse().ok()?;
        let seats = named
            .split(';')
            .filter_map(|part| {
                let found = COUNTED.captures(part.trim())?;
                let count = found.get(1).map_or(Some(1), |n| n.as_str().parse().ok())?;
                Some((count, seat(&found[2])?))
            })
            .collect();
        Some(Self { at_once, seats })
    }

    /// How many of `host` on `model` the plan asks for; `None` when it names no such agent. A
    /// seat that names no model is any model of its host.
    #[must_use]
    pub fn wanted(&self, host: &str, model: &str) -> Option<u64> {
        let named: Vec<u64> = self
            .seats
            .iter()
            .filter(|(_, s)| matches!(s, Seat::Host { host: h, model: m, .. } if h == host && (m.is_empty() || m == model)))
            .map(|(count, _)| *count)
            .collect();
        (!named.is_empty()).then(|| named.iter().sum())
    }

    /// Whether an agent of this plan on `host` and `model` counts as the seat `wanted` found for
    /// `asked`: the same host, and the same model unless the seat names none.
    #[must_use]
    pub fn same_seat(&self, host: &str, asked: &str, model: &str) -> bool {
        self.seats.iter().any(|(_, s)| {
            matches!(s, Seat::Host { host: h, model: m, .. } if h == host
                && (m.is_empty() || (m == asked && m == model)))
        })
    }
}

/// What a plan says about who works its run; a line it does not have is not said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Team {
    pub main: Option<Seat>,
    pub builders: Option<Builders>,
}

/// One change to who works a run; a part left out stays, and `Some(None)` takes its line off.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub main: Option<Option<Seat>>,
    pub builders: Option<Option<Builders>>,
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
    let words = worker_seats::render(&Seat::Host {
        host: part("host")?,
        model: part("model")?,
        effort: part("effort")?,
    });
    seat(&words).ok_or_else(|| {
        "name an agent, and the model and effort it runs with: an effort needs a model".to_owned()
    })
}

/// A seat as the app's contract shapes it; null for none.
#[must_use]
pub fn seat_json(s: &Seat) -> Value {
    let Seat::Host {
        host,
        model,
        effort,
    } = s
    else {
        return Value::Null;
    };
    let mut out = json!({ "host": host });
    if !model.is_empty() {
        out["model"] = json!(model);
    }
    if !effort.is_empty() {
        out["effort"] = json!(effort);
    }
    out
}

impl Change {
    /// The change the fields `main` and `helpers` of `v` ask for.
    ///
    /// # Errors
    /// It is not one, in words a person reads.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let main = match v.get("main") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(seat) => Some(Some(seat_of(seat)?)),
        };
        let builders = match v.get("helpers") {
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
                            .ok_or("each helper's model says how many, from 1")?;
                        Ok((count, seat_of(&s["seat"])?))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let at_once = h["atOnce"]
                    .as_u64()
                    .ok_or("a whole number says how many helpers may work at once")?;
                if at_once == 0 && !seats.is_empty() {
                    return Err("with no helpers there are no helper models to name".to_owned());
                }
                Some(Some(Builders { at_once, seats }))
            }
        };
        Ok(Self { main, builders })
    }

    /// The edit that writes this change into the plan `text`.
    #[must_use]
    pub fn edit(&self, text: &str) -> Edit {
        let mut now = plan_edit::section_text(text, HEADING).unwrap_or_default();
        if self.builders.is_some() {
            now = renamed(&now, EARLIER_BUILDERS, BUILDERS);
        }
        Edit::Section {
            heading: HEADING.to_owned(),
            text: with_lines(
                &now,
                &[
                    (
                        MAIN,
                        self.main
                            .as_ref()
                            .map(|m| m.as_ref().map_or_default(worker_seats::render)),
                    ),
                    (
                        BUILDERS,
                        self.builders
                            .as_ref()
                            .map(|h| h.as_ref().map_or_default(ToString::to_string)),
                    ),
                ],
            ),
        }
    }
}

impl Team {
    /// What the punch list or plan `text` says.
    #[must_use]
    pub fn of(text: &str) -> Self {
        let section = plan_edit::section_text(text, HEADING).unwrap_or_default();
        Self {
            main: said(&section, MAIN).and_then(seat),
            builders: said(&section, BUILDERS)
                .or_else(|| said(&section, EARLIER_BUILDERS))
                .and_then(Builders::parse),
        }
    }

    /// As the app's contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "main": self.main.as_ref().map(seat_json),
            "helpers": self.builders.as_ref().map(|h| json!({
                "atOnce": h.at_once,
                "seats": h.seats.iter().map(|(count, s)| json!({ "count": count, "seat": seat_json(s) })).collect::<Vec<_>>(),
            })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Builders, Change, Team};
    use crate::plan_edit;
    use serde_json::json;

    const PLAN: &str = "# Punch List — Tides\n\n## Run\n\n- Checks: never\n\n## Items\n\n- [ ] **1. Read.** <!-- id: r1ad -->\n";

    #[test]
    fn what_is_chosen_is_written_and_read_back_the_same() {
        let asked = json!({
            "main": { "host": "claude", "model": "claude-opus-5-5", "effort": "high" },
            "helpers": { "atOnce": 3, "seats": [
                { "count": 2, "seat": { "host": "cursor", "model": "grok-4.7" } },
                { "count": 1, "seat": { "host": "codex" } },
            ] },
        });
        let change = Change::from_json(&asked).expect("a change");
        let text = plan_edit::apply(PLAN, &change.edit(PLAN)).expect("written");
        assert!(text.contains("- Checks: never\n- Main: claude model claude-opus-5-5 effort high\n- Builders: at most 3 at once: 2 × cursor model grok-4.7; 1 × codex"));
        assert_eq!(Team::of(&text).to_json(), asked);
        let off = Change::from_json(&json!({ "main": null })).expect("a change");
        let text = plan_edit::apply(&text, &off.edit(&text)).expect("written");
        assert_eq!(Team::of(&text).main, None);
        assert!(Team::of(&text).builders.is_some());
    }

    #[test]
    fn a_plan_that_says_helpers_is_read_and_changed_in_its_one_line() {
        let plan = PLAN.replace("- Checks: never", "- Helpers: at most 2 at once");
        assert_eq!(Team::of(&plan).builders.map(|b| b.at_once), Some(2));
        let change = Change::from_json(&json!({ "helpers": { "atOnce": 3, "seats": [] } }))
            .expect("a change");
        let text = plan_edit::apply(&plan, &change.edit(&plan)).expect("written");
        assert_eq!(Team::of(&text).builders.map(|b| b.at_once), Some(3));
        assert_eq!(text.matches("at once").count(), 1, "{text}");
    }

    #[test]
    fn agents_read_as_a_person_writes_them() {
        assert_eq!(Builders::parse("none"), Some(Builders::default()));
        assert_eq!(Builders::parse("2").map(|h| h.at_once), Some(2));
        assert_eq!(Builders::parse("as needed"), None);
        let h = Builders::parse("at most 3 at once: 2 cursor model grok; codex").expect("helpers");
        assert_eq!(h.wanted("cursor", "grok"), Some(2));
        assert_eq!(h.wanted("codex", "any"), Some(1));
        assert_eq!(h.wanted("claude", ""), None);
        assert!(h.same_seat("codex", "a", "b"));
        assert!(!h.same_seat("cursor", "grok", "other"));
    }
}
