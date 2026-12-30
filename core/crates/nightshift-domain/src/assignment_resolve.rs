//! Who works one place in the end: the host, the model and effort, the character and the enabled
//! skills, each with where it comes from, and every problem to show before the agent starts.
//!
//! The lines about a place are read from the narrowest to the widest.
//!
//! - **Host, model and effort.** The first line that names an agent decides it whole; with none,
//!   the project's default for the role does, then the character's first preferred seat.
//! - **A connection no line chose** is the project's when its default is for that host, then the
//!   host's own default one.
//! - **A model no line chose** is the character's preferred one on that host when the host offers
//!   it, then the project's when its default is for that host, then the host's own.
//! - **An effort no line chose** is the one the character prefers for exactly that host and model,
//!   then the project's for that host.
//! - **Character.** The first line that names one, or says there is none. No preference of the
//!   person or the project outside the plan applies.
//! - **Skills.** Those the character has enabled, then each switch on that line and on the
//!   narrower ones, the narrowest last. Naming a character again starts from its own skills.
//!
//! A character, a model or a skill that cannot be used is a problem, and nothing takes its place.

use std::fmt;

use crate::agent_identity::Seat;
use crate::assignment::{Assignment, Chosen, Switch};
use crate::character::{Book, Character};
use crate::skill::SkillRef;

/// Where one part of an effective assignment comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The command that starts the agent.
    Command,
    /// The place's own line or entry.
    Assignment,
    /// The `Builder` line of the item, for a candidate or a fallback of it.
    Builder,
    /// The plan's line for every item.
    Plan,
    /// The project's default for the role.
    Project,
    /// What the character prefers or has.
    Character,
    /// What the Coordinator itself runs on, for an agent nobody names.
    Coordinator,
}

/// A value and where it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found<T> {
    pub value: T,
    pub from: Origin,
}

/// Why a host cannot run an agent of a shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unready {
    /// Its program, by name, is not on this computer.
    NotInstalled(String),
    /// It has no Nightshift plugin that can run a shift: what it has, in words.
    NoPlugin(String),
    /// Nothing can be launched on it as asked: why.
    NoLaunch(String),
}

impl Unready {
    /// The contract's key for it.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            Self::NotInstalled(_) => "notInstalled",
            Self::NoPlugin(_) => "noPlugin",
            Self::NoLaunch(_) => "noLaunch",
        }
    }
}

impl fmt::Display for Unready {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled(program) => {
                write!(f, "{program} is not installed or not on PATH")
            }
            Self::NoPlugin(why) | Self::NoLaunch(why) => f.write_str(why),
        }
    }
}

/// Whether a seat can run now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    Yes,
    /// The host cannot run it.
    NoHost(Unready),
    /// The host does not offer the model.
    NoModel,
    /// The host does not say which models it offers.
    Unknown,
}

/// What can be used now, on the computer the shift starts on.
pub struct Available<'a> {
    pub characters: &'a Book,
    pub offer: &'a dyn Fn(&Seat) -> Offer,
    /// Whether a skill can be given to an agent.
    pub skill: &'a dyn Fn(&SkillRef) -> Result<(), Unusable>,
    /// Why the host cannot be given the character's instructions; `None` when it can.
    pub untold: &'a dyn Fn(&str, &Character) -> Option<String>,
}

/// Why an enabled skill cannot be given to an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unusable {
    /// Its source does not offer it.
    Missing,
    /// Its source offers it, and its files cannot be read: why.
    Unreadable(String),
}

/// Why a place cannot start as its assignment says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Nothing names a host.
    NoHost,
    HostUnavailable {
        host: String,
        why: Unready,
        from: Origin,
    },
    ModelUnavailable {
        host: String,
        model: String,
        from: Origin,
    },
    /// The person has no character of this id.
    UnknownCharacter {
        id: String,
        name: String,
        from: Origin,
    },
    RetiredCharacter {
        id: String,
        name: String,
        from: Origin,
    },
    /// The host cannot be given the character's instructions: why, after their name.
    Untold {
        name: String,
        why: String,
        from: Origin,
    },
    /// An enabled skill its source does not offer.
    MissingSkill { skill: SkillRef, from: Origin },
    /// An enabled skill its source offers and nobody can read: why.
    UnreadableSkill {
        skill: SkillRef,
        why: String,
        from: Origin,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHost => f.write_str("no agent is named: choose one"),
            Self::HostUnavailable { why, .. } => {
                write!(f, "{why}: set it up, or choose another agent")
            }
            Self::ModelUnavailable { host, model, .. } => {
                write!(f, "{host} does not offer the model {model}: choose another")
            }
            Self::UnknownCharacter { name, id, .. } => write!(
                f,
                "there is no character {name} ({id}): choose another, or no character"
            ),
            Self::RetiredCharacter { name, .. } => write!(
                f,
                "{name} is retired, and a retired character takes no new work: choose another, or no character"
            ),
            Self::Untold { name, why, .. } => write!(f, "the text of {name}'s instructions {why}"),
            Self::UnreadableSkill { skill, why, .. } => write!(
                f,
                "the skill {}/{} cannot be read: {why}; mend it in its source or switch the skill off",
                skill.source, skill.key
            ),
            Self::MissingSkill { skill, .. } => write!(
                f,
                "the skill {}/{} is enabled, and its source does not offer it: bring the source back or switch the skill off",
                skill.source, skill.key
            ),
        }
    }
}

/// Who works one place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Effective {
    pub host: Option<Found<String>>,
    /// `None` leaves the connection to the host's default one.
    pub connection: Option<Found<String>>,
    /// `None` leaves the model to the host.
    pub model: Option<Found<String>>,
    /// `None` leaves the effort to the host.
    pub effort: Option<Found<String>>,
    /// The character by its id and its name now, or the choice of none; `None` when nothing
    /// chooses, and when the one chosen cannot be used.
    pub character: Option<Found<Chosen>>,
    /// The name the plan gives the character, when it has another now.
    pub renamed_from: Option<String>,
    /// Every enabled skill, the character's first.
    pub skills: Vec<Found<SkillRef>>,
    /// Empty when the place can start as assigned.
    pub problems: Vec<Problem>,
}

/// The character `lines` choose, and how many of them reach it, from the narrowest.
fn chosen(lines: &[(Origin, Assignment)]) -> (Option<(Origin, &Chosen)>, usize) {
    lines
        .iter()
        .zip(1..)
        .find_map(|((from, said), n)| said.character.as_ref().map(|c| (Some((*from, c)), n)))
        .unwrap_or((None, lines.len()))
}

fn found(value: &str, from: Origin) -> Option<Found<String>> {
    (!value.is_empty()).then(|| Found {
        value: value.to_owned(),
        from,
    })
}

/// The seats `c` prefers.
fn preferred(c: Option<&Character>) -> impl Iterator<Item = Seat> + '_ {
    c.into_iter().flat_map(|c| &c.preferred_seats).cloned()
}

impl Effective {
    /// The assignment in full, as a record keeps it: the agent, the character, and every skill it
    /// has. It reads back with nothing left for a wider line to say.
    #[must_use]
    pub fn assignment(&self) -> Assignment {
        let words = |f: &Option<Found<String>>| f.as_ref().map(|f| f.value.clone());
        Assignment {
            seat: words(&self.host).map(|host| Seat {
                host,
                connection: words(&self.connection),
                model: words(&self.model),
                effort: words(&self.effort),
            }),
            character: self.character.as_ref().map(|c| c.value.clone()),
            skills: self
                .skills
                .iter()
                .map(|s| Switch {
                    skill: s.value.clone(),
                    on: true,
                })
                .collect(),
        }
    }

    /// As it reads when the plan's own rules, not the project's, name the role's default agent.
    #[must_use]
    pub fn with_default_of_plan(mut self) -> Self {
        let parts = [
            &mut self.host,
            &mut self.connection,
            &mut self.model,
            &mut self.effort,
        ];
        let named = parts.into_iter().flatten().map(|part| &mut part.from);
        let stopped = self.problems.iter_mut().filter_map(|p| match p {
            Problem::HostUnavailable { from, .. } | Problem::ModelUnavailable { from, .. } => {
                Some(from)
            }
            _ => None,
        });
        for from in named.chain(stopped) {
            if *from == Origin::Project {
                *from = Origin::Plan;
            }
        }
        self
    }

    /// The problems with the character and its skills. The others are the agent's own to report
    /// when it is launched.
    pub fn character_problems(&self) -> impl Iterator<Item = &Problem> {
        self.problems.iter().filter(|p| {
            matches!(
                p,
                Problem::UnknownCharacter { .. }
                    | Problem::RetiredCharacter { .. }
                    | Problem::Untold { .. }
                    | Problem::MissingSkill { .. }
                    | Problem::UnreadableSkill { .. }
            )
        })
    }

    /// Who works the place `lines` speak of, the narrowest first, as
    /// [`crate::assignment_places::of`] lists them. `project` is the project's host, model and
    /// effort for the role, each empty when it names none.
    #[must_use]
    pub fn of(lines: &[(Origin, Assignment)], project: &Seat, available: &Available<'_>) -> Self {
        let mut out = Self::default();
        let (choice, reach) = chosen(lines);
        let character = choice.and_then(|(from, c)| out.take_character(from, c, available));
        out.take_seat(lines, project, character, available);
        out.check_told(character, available);
        out.take_skills(&lines[..reach], character, available);
        out
    }

    fn take_character<'a>(
        &mut self,
        from: Origin,
        choice: &Chosen,
        available: &Available<'a>,
    ) -> Option<&'a Character> {
        let Chosen::Character { id, name } = choice else {
            self.character = Some(Found {
                value: Chosen::NoCharacter,
                from,
            });
            return None;
        };
        let (id, name) = (id.clone(), name.clone());
        let Some(c) = available.characters.find(&id) else {
            self.problems
                .push(Problem::UnknownCharacter { id, name, from });
            return None;
        };
        if c.retired {
            self.problems.push(Problem::RetiredCharacter {
                id,
                name: c.name.clone(),
                from,
            });
            return None;
        }
        self.renamed_from = Some(name).filter(|n| *n != c.name);
        self.character = Some(Found {
            value: Chosen::Character {
                id,
                name: c.name.clone(),
            },
            from,
        });
        Some(c)
    }

    fn take_seat(
        &mut self,
        lines: &[(Origin, Assignment)],
        project: &Seat,
        character: Option<&Character>,
        available: &Available<'_>,
    ) {
        let part = |v: &Option<String>, from| found(v.as_deref().unwrap_or_default(), from);
        let runs = |s: &Seat| matches!((available.offer)(s), Offer::Yes | Offer::Unknown);
        let named = lines
            .iter()
            .find_map(|(from, said)| said.seat.as_ref().map(|s| (*from, s)));
        self.host = match named {
            Some((from, s)) => found(&s.host, from),
            None => found(&project.host, Origin::Project).or_else(|| {
                let first = preferred(character).find(&runs)?;
                self.connection = part(&first.connection, Origin::Character);
                found(&first.host, Origin::Character)
            }),
        };
        let Some(host) = self.host.clone() else {
            self.problems.push(Problem::NoHost);
            return;
        };
        if let Some((from, s)) = named {
            self.connection = part(&s.connection, from);
            self.model = part(&s.model, from);
            self.effort = part(&s.effort, from);
        }
        // A project default without a host is for whichever host runs.
        let project_fits = project.host.is_empty() || project.host == host.value;
        if self.connection.is_none() {
            self.connection =
                part(&project.connection, Origin::Project).filter(|_| project.host == host.value);
        }
        if self.model.is_none() {
            self.model = preferred(character)
                .filter(|s| s.host == host.value && s.model.is_some())
                .find(runs)
                .and_then(|s| found(&s.model?, Origin::Character))
                .or_else(|| part(&project.model, Origin::Project).filter(|_| project_fits));
        }
        if self.effort.is_none() {
            let model = self.model.as_ref().map(|m| m.value.as_str());
            self.effort = preferred(character)
                .filter(|s| s.host == host.value && model.is_some() && s.model.as_deref() == model)
                .find_map(|s| found(&s.effort?, Origin::Character))
                .or_else(|| part(&project.effort, Origin::Project).filter(|_| project_fits));
        }
        let seat = Seat {
            host: host.value.clone(),
            connection: self.connection.as_ref().map(|c| c.value.clone()),
            model: self.model.as_ref().map(|m| m.value.clone()),
            effort: self.effort.as_ref().map(|e| e.value.clone()),
        };
        match ((available.offer)(&seat), &self.model) {
            (Offer::NoHost(why), _) => self.problems.push(Problem::HostUnavailable {
                host: host.value,
                why,
                from: host.from,
            }),
            (Offer::NoModel, Some(model)) => self.problems.push(Problem::ModelUnavailable {
                host: host.value,
                model: model.value.clone(),
                from: model.from,
            }),
            (Offer::NoModel, None) | (Offer::Yes | Offer::Unknown, _) => {}
        }
    }

    fn check_told(&mut self, character: Option<&Character>, available: &Available<'_>) {
        let (Some(c), Some(said), Some(host)) = (character, &self.character, &self.host) else {
            return;
        };
        if let Some(why) = (available.untold)(&host.value, c) {
            self.problems.push(Problem::Untold {
                name: c.name.clone(),
                why,
                from: said.from,
            });
        }
    }

    /// `lines` are those up to the one that names the character.
    fn take_skills(
        &mut self,
        lines: &[(Origin, Assignment)],
        character: Option<&Character>,
        available: &Available<'_>,
    ) {
        let mut on: Vec<Found<SkillRef>> = character
            .into_iter()
            .flat_map(Character::enabled_skills)
            .map(|skill| Found {
                value: skill.clone(),
                from: Origin::Character,
            })
            .collect();
        for (from, said) in lines.iter().rev() {
            for switch in &said.skills {
                let at = on.iter().position(|s| s.value == switch.skill);
                match (at, switch.on) {
                    (Some(at), false) => drop(on.remove(at)),
                    (None, true) => on.push(Found {
                        value: switch.skill.clone(),
                        from: *from,
                    }),
                    (Some(_), true) | (None, false) => {}
                }
            }
        }
        self.problems.extend(on.iter().filter_map(|s| {
            let (skill, from) = (s.value.clone(), s.from);
            Some(match (available.skill)(&skill).err()? {
                Unusable::Missing => Problem::MissingSkill { skill, from },
                Unusable::Unreadable(why) => Problem::UnreadableSkill { skill, why, from },
            })
        }));
        self.skills = on;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    fn any(_: &str) -> bool {
        true
    }

    fn says(from: Origin, words: &str) -> (Origin, Assignment) {
        (from, Assignment::read(words, &any, &any).expect("it reads"))
    }

    fn own(words: &str) -> (Origin, Assignment) {
        says(Origin::Assignment, words)
    }

    fn book() -> Book {
        let made = |id: &str, change: &Value| {
            Character::create(id, "2026-12-13T08:00:00.000Z", change).expect("it is made")
        };
        Book {
            characters: vec![
                made(
                    "k3x9",
                    &json!({
                        "name": "Ada",
                        "preferredSeats": [
                            { "host": "cursor", "model": "gone" },
                            { "host": "claude", "model": "opus", "effort": "high" },
                        ],
                        "skills": [
                            { "source": "personal", "key": "pdf", "enabled": true },
                            { "source": "personal", "key": "charts", "enabled": false },
                        ],
                    }),
                ),
                made("r4r4", &json!({ "name": "Old", "retired": true })),
            ],
            // A conversation's default, which a plan does not read.
            person: Some("k3x9".into()),
            ..Book::default()
        }
    }

    fn offer(seat: &Seat) -> Offer {
        match (seat.host.as_str(), seat.model.as_deref()) {
            ("codex", _) => Offer::NoHost(Unready::NoPlugin("it has no plugin".into())),
            (_, Some("gone")) => Offer::NoModel,
            ("local", _) => Offer::Unknown,
            _ => Offer::Yes,
        }
    }

    fn resolve(lines: &[(Origin, Assignment)], project: [&str; 3]) -> Effective {
        let book = book();
        Effective::of(
            lines,
            &Seat::legacy(project[0], Some(project[1]), Some(project[2])),
            &Available {
                characters: &book,
                offer: &offer,
                skill: &|s: &SkillRef| {
                    (s.source == "personal")
                        .then_some(())
                        .ok_or(Unusable::Missing)
                },
                untold: &|_, _| None,
            },
        )
    }

    /// The host, model and effort with where each comes from.
    fn seat(e: &Effective) -> [Option<(&str, Origin)>; 3] {
        [&e.host, &e.model, &e.effort].map(|f| f.as_ref().map(|f| (f.value.as_str(), f.from)))
    }

    fn skills(e: &Effective) -> Vec<(&str, Origin)> {
        e.skills
            .iter()
            .map(|s| (s.value.key.as_str(), s.from))
            .collect()
    }

    const NOTHING: [&str; 3] = ["", "", ""];

    #[test]
    fn one_character_works_twice_with_its_own_model_and_opposite_skills_each_time() {
        use Origin::{Assignment as Own, Character as Ada};
        let with = resolve(
            &[own(
                r#"claude model sonnet as "Ada" (k3x9) with personal/charts without personal/pdf"#,
            )],
            NOTHING,
        );
        let without = resolve(
            &[own(
                r#"cursor model grok as "Ada" (k3x9) without personal/charts with personal/pdf"#,
            )],
            NOTHING,
        );
        assert_eq!(
            seat(&with),
            [Some(("claude", Own)), Some(("sonnet", Own)), None]
        );
        assert_eq!(
            seat(&without),
            [Some(("cursor", Own)), Some(("grok", Own)), None]
        );
        assert_eq!(skills(&with), [("charts", Own)]);
        assert_eq!(skills(&without), [("pdf", Ada)]);
        assert!(with.problems.is_empty() && without.problems.is_empty());
    }

    #[test]
    fn a_preferred_model_fills_in_only_where_nobody_chose_and_the_host_has_it() {
        use Origin::{Assignment as Own, Character as Ada, Plan, Project};
        let ada = r#"as "Ada" (k3x9)"#;
        let plain = resolve(&[own(&format!("claude {ada}"))], ["claude", "haiku", "low"]);
        assert_eq!(
            seat(&plain),
            [
                Some(("claude", Own)),
                Some(("opus", Ada)),
                Some(("high", Ada))
            ]
        );
        let chosen = resolve(
            &[own(ada), says(Plan, "claude model sonnet effort low")],
            NOTHING,
        );
        assert_eq!(
            seat(&chosen),
            [
                Some(("claude", Plan)),
                Some(("sonnet", Plan)),
                Some(("low", Plan))
            ]
        );
        // The model it prefers on this host is gone: the project's stands, with no problem.
        let gone = resolve(&[own(&format!("cursor {ada}"))], ["cursor", "grok", ""]);
        assert_eq!(
            seat(&gone),
            [Some(("cursor", Own)), Some(("grok", Project)), None]
        );
        assert_eq!(gone.problems, []);
        // Nobody names a host: the first preferred seat that can run does.
        let alone = resolve(&[own(ada)], NOTHING);
        assert_eq!(
            seat(&alone),
            [
                Some(("claude", Ada)),
                Some(("opus", Ada)),
                Some(("high", Ada))
            ]
        );
        // The project's default for one host is never given to another.
        let other = resolve(&[own("local")], ["claude", "opus", "high"]);
        assert_eq!(seat(&other), [Some(("local", Own)), None, None]);
    }

    #[test]
    fn no_character_clears_the_plans_and_naming_it_again_resets_its_skills() {
        use Origin::{Assignment as Own, Character as Ada, Plan};
        let plan = says(
            Plan,
            r#"claude as "Ada" (k3x9) without personal/pdf with personal/charts"#,
        );
        let kept = resolve(&[own("without personal/charts"), plan.clone()], NOTHING);
        assert_eq!(kept.character.as_ref().map(|c| c.from), Some(Plan));
        assert_eq!(skills(&kept), []);
        let reset = resolve(&[own(r#"as "Ada" (k3x9)"#), plan.clone()], NOTHING);
        assert_eq!(skills(&reset), [("pdf", Ada)]);
        let cleared = resolve(&[own("as no character"), plan], NOTHING);
        assert_eq!(
            cleared.character,
            Some(Found {
                value: Chosen::NoCharacter,
                from: Own
            })
        );
        assert_eq!(seat(&cleared), [Some(("claude", Plan)), None, None]);
        assert_eq!(skills(&cleared), []);
    }

    #[test]
    fn a_plan_without_characters_gets_its_seat_and_nothing_else() {
        use Origin::{Plan, Project};
        let e = resolve(&[says(Plan, "cursor model grok")], ["claude", "opus", ""]);
        assert_eq!(
            seat(&e),
            [Some(("cursor", Plan)), Some(("grok", Plan)), None]
        );
        assert_eq!((e.character, e.skills, e.problems), (None, vec![], vec![]));
        let e = resolve(&[], ["claude", "opus", "high"]);
        assert_eq!(
            seat(&e),
            [
                Some(("claude", Project)),
                Some(("opus", Project)),
                Some(("high", Project))
            ]
        );
    }

    #[test]
    fn what_cannot_be_used_is_a_problem_and_nothing_stands_in_for_it() {
        use Origin::{Assignment as Own, Plan};
        let plan = says(Plan, r#"claude as "Ada" (k3x9)"#);
        let retired = resolve(&[own(r#"as "Old" (r4r4)"#), plan.clone()], NOTHING);
        assert_eq!((&retired.character, skills(&retired)), (&None, vec![]));
        assert_eq!(
            retired.problems,
            [Problem::RetiredCharacter {
                id: "r4r4".into(),
                name: "Old".into(),
                from: Own
            }]
        );
        let missing = resolve(&[own(r#"as "Cy" (c3c3)"#), plan], NOTHING);
        assert_eq!(missing.character, None);
        assert_eq!(
            missing.problems,
            [Problem::UnknownCharacter {
                id: "c3c3".into(),
                name: "Cy".into(),
                from: Own
            }]
        );
        let gone = resolve(&[own("claude model gone with 5f2c/web")], NOTHING);
        assert_eq!(
            seat(&gone),
            [Some(("claude", Own)), Some(("gone", Own)), None]
        );
        assert_eq!(
            gone.problems,
            [
                Problem::ModelUnavailable {
                    host: "claude".into(),
                    model: "gone".into(),
                    from: Own
                },
                Problem::MissingSkill {
                    skill: SkillRef {
                        source: "5f2c".into(),
                        key: "web".into()
                    },
                    from: Own
                },
            ]
        );
        let host = resolve(&[own("codex")], NOTHING);
        assert!(matches!(
            host.problems[..],
            [Problem::HostUnavailable { .. }]
        ));
        assert_eq!(resolve(&[], NOTHING).problems, [Problem::NoHost]);
    }

    #[test]
    fn a_renamed_character_is_the_same_one_under_its_new_name() {
        let e = resolve(&[own(r#"claude as "Lovelace" (k3x9)"#)], NOTHING);
        assert_eq!(e.renamed_from.as_deref(), Some("Lovelace"));
        assert_eq!(
            e.character.map(|c| c.value),
            Some(Chosen::Character {
                id: "k3x9".into(),
                name: "Ada".into()
            })
        );
        assert_eq!(e.problems, []);
    }
}
