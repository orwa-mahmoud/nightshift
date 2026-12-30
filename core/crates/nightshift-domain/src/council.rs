//! A planning council: any number of participants plan one project's work together, and the
//! owner decides. Everything here is a default the owner can change per council and per
//! participant: what each participant is told, the order of turns, who edits the plan and who
//! verifies it, how many answer at once, and whether usage warns or stops at a budget. Nothing
//! caps the participants, the rounds or the evidence read.

use crate::line_ends;

mod settings;
mod turns;
mod words;

use turns::in_turn_order;

pub use settings::{
    context_key, context_of, Autonomy, Context, Editing, Pace, Settings, Verifying,
};
pub use turns::{batches, reached, target_of, Target};
pub use words::{
    ask, closing, context_for, exchange, position, role, verify, Tools, POSITION_LINE,
};

/// One participant, as the council keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Participant {
    /// Stable across renames; what the council and its record name it by.
    pub id: String,
    /// What the owner calls it, which `@` addresses; its id when the owner gave none.
    pub label: String,
    pub groups: Vec<String>,
    /// What it is told, when the owner set it for this participant; else the council's.
    pub context: Option<Context>,
    /// Whether it left the council; its words stay in the record.
    pub left: bool,
    /// How far into the council's entries it has been told.
    pub seen: usize,
}

impl Participant {
    fn answers_to(&self, name: &str) -> bool {
        self.id == name || self.label.eq_ignore_ascii_case(name)
    }

    fn is_in(&self, group: &str) -> bool {
        self.groups.iter().any(|g| g.eq_ignore_ascii_case(group))
    }
}

/// What the owner asks the council to do with a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Ask,
    Challenge,
    Verify,
    Compare,
    Apply,
}

impl Action {
    #[must_use]
    pub fn of(key: &str) -> Option<Self> {
        Some(match key {
            "ask" => Self::Ask,
            "challenge" => Self::Challenge,
            "verify" => Self::Verify,
            "compare" => Self::Compare,
            "apply" => Self::Apply,
            _ => return None,
        })
    }

    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Challenge => "challenge",
            Self::Verify => "verify",
            Self::Compare => "compare",
            Self::Apply => "apply",
        }
    }
}

/// One thing said or done in the council, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// The owner's message, or a representative's within its delegation, to the participants named.
    Asked {
        question: usize,
        by: String,
        action: Action,
        to: Vec<String>,
        text: String,
    },
    /// A participant's answer: its first, given alone, or one after seeing the others'.
    Answered {
        question: usize,
        participant: String,
        independent: bool,
        /// `Some(true)` when it says it changed its position, `Some(false)` kept, `None` unsaid.
        changed: Option<bool>,
        text: String,
    },
    /// A participant was asked and gave no answer: its turn failed, or it could not be asked, and
    /// why when the app was told.
    Unanswered {
        participant: String,
        why: Option<String>,
    },
    /// The plan was edited, or an edit was refused as made on an older revision.
    Edited {
        participant: String,
        from: String,
        to: Option<String>,
    },
    /// A participant read the saved plan back and reported on it.
    Verified {
        participant: String,
        revision: String,
        text: String,
    },
    /// The owner's answer to a question.
    Decided {
        question: usize,
        by: String,
        text: String,
    },
    /// The round going on was stopped before everyone asked had answered.
    Stopped {
        by: String,
    },
    Joined {
        participant: String,
    },
    Left {
        participant: String,
    },
    /// A participant's usage reached the owner's warning, or its budget, which stops its turns.
    Usage {
        participant: String,
        tokens: u64,
        budget: bool,
    },
}

/// Who edits the plan, of `participants` still in the council.
#[must_use]
pub fn editors<'a>(participants: &'a [Participant], editing: &Editing) -> Vec<&'a Participant> {
    let present = participants.iter().filter(|p| !p.left);
    match editing {
        Editing::Owner => Vec::new(),
        Editing::All => present.collect(),
        Editing::Named(names) => present
            .filter(|p| names.iter().any(|n| p.answers_to(n)))
            .collect(),
        Editing::One(Some(name)) => present.filter(|p| p.answers_to(name)).take(1).collect(),
        Editing::One(None) => present.take(1).collect(),
    }
}

/// Who verifies `editor`'s edit.
#[must_use]
pub fn verifiers<'a>(
    participants: &'a [Participant],
    editor: &str,
    verifying: &Verifying,
    turns: &[String],
) -> Vec<&'a Participant> {
    let others: Vec<&Participant> = participants
        .iter()
        .filter(|p| !p.left && p.id != editor)
        .collect();
    let ordered = in_turn_order(others, turns);
    match verifying {
        Verifying::Off => Vec::new(),
        Verifying::Others(n) => ordered.into_iter().take(*n).collect(),
        Verifying::Named(names) => ordered
            .into_iter()
            .filter(|p| names.iter().any(|n| p.answers_to(n)))
            .collect(),
    }
}

/// One replacement an editor asks for: `find` must occur exactly once in the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replace {
    pub find: String,
    pub replace: String,
}

/// `text` with each replacement made in order. An agent writes plain line feeds, whatever ends the
/// plan's lines have; each line keeps its own.
///
/// # Errors
/// A replacement whose text is not found, or found more than once, by its place in the list.
pub fn apply_edits(text: &str, edits: &[Replace]) -> Result<String, String> {
    let plain = |text: &str| text.replace("\r\n", "\n");
    let mut out = plain(text);
    for (i, e) in edits.iter().enumerate() {
        let (find, replace) = (plain(&e.find), plain(&e.replace));
        if find.is_empty() {
            return Err(format!("edit {} has nothing to find", i + 1));
        }
        match out.matches(find.as_str()).count() {
            1 => out = out.replacen(find.as_str(), &replace, 1),
            0 => return Err(format!("edit {}: its text is not in the plan", i + 1)),
            n => {
                return Err(format!(
                    "edit {}: its text is in the plan {n} times; include more around it",
                    i + 1
                ))
            }
        }
    }
    Ok(line_ends::kept(text, &out))
}

/// What a participant's usage now calls for, against the owner's settings: nothing, a warning
/// the owner turned on, or its budget, which stops its turns. Each applies only when set.
#[must_use]
pub fn usage_check(tokens: u64, settings: &Settings, warned: bool) -> Option<bool> {
    if settings.budget_tokens.is_some_and(|b| tokens >= b) {
        return Some(true);
    }
    if !warned && settings.warn_at_tokens.is_some_and(|w| tokens >= w) {
        return Some(false);
    }
    None
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn member(id: &str, groups: &[&str]) -> Participant {
        Participant {
            id: id.into(),
            label: id.to_uppercase(),
            groups: groups.iter().map(|g| (*g).to_owned()).collect(),
            context: None,
            left: false,
            seen: 0,
        }
    }

    #[test]
    fn every_default_changes_once_and_a_wrong_field_is_refused_with_what_fits() {
        let changed = Settings::default()
            .with(&json!({
                "context": "transcript", "independentFirst": false, "turns": ["b", "a"],
                "pace": "groups", "autonomy": "autonomous", "ownerDecides": ["scope"],
                "editing": { "mode": "named", "editors": ["a", "b"] },
                "verifying": { "mode": "named", "verifiers": ["c"] },
                "warnAtTokens": 1000, "budgetTokens": 5000,
            }))
            .unwrap();
        assert_eq!(changed.context, Context::Transcript);
        assert!(!changed.independent_first);
        assert_eq!(
            changed.editing,
            Editing::Named(vec!["a".into(), "b".into()])
        );
        assert_eq!(changed.verifying, Verifying::Named(vec!["c".into()]));
        assert_eq!(
            (changed.warn_at_tokens, changed.budget_tokens),
            (Some(1000), Some(5000))
        );
        // What it reads back is what it takes again.
        assert_eq!(
            Settings::default().with(&changed.to_json()).unwrap(),
            changed
        );
        for (wrong, name) in [
            (json!({ "pace": "fast" }), "pace"),
            (json!({ "editing": { "mode": "some" } }), "editing.mode"),
            (
                json!({ "editing": { "mode": "named", "editors": [] } }),
                "editing.editors",
            ),
            (
                json!({ "verifying": { "mode": "others", "count": 0 } }),
                "verifying.count",
            ),
            (json!({ "budgetTokens": -1 }), "budgetTokens"),
            (json!({ "rounds": 3 }), "rounds"),
        ] {
            let why = Settings::default().with(&wrong).unwrap_err();
            assert!(why.contains(name), "{why}");
        }
        let pace = Settings::default().with(&json!({ "pace": "fast" }));
        assert_eq!(
            pace,
            Err("the setting pace is together, groups or sequential".to_owned())
        );
    }

    #[test]
    fn a_message_reaches_everyone_a_group_or_one_by_name_in_turn_order() {
        let all = [
            member("a", &["red"]),
            member("b", &["blue"]),
            member("c", &["red"]),
        ];
        let settings = Settings {
            turns: vec!["c".into(), "a".into()],
            ..Settings::default()
        };
        let ids = |t: &str| -> Vec<String> {
            reached(&all, &target_of(t, &all), &settings)
                .unwrap()
                .iter()
                .map(|p| p.id.clone())
                .collect()
        };
        assert_eq!(ids("what now?"), ["c", "a", "b"]);
        assert_eq!(ids("@all what now?"), ["c", "a", "b"]);
        assert_eq!(ids("@red, look"), ["c", "a"]);
        assert_eq!(ids("@B: look"), ["b"]);
        assert_eq!(
            reached(&all, &target_of("@nobody look", &all), &settings),
            Err("no participant or group is called nobody: the participants are A, B, C, and the groups are red, blue".to_owned())
        );
    }

    #[test]
    fn a_name_of_several_words_is_addressed_whole() {
        let called = |id: &str, label: &str, groups: &[&str]| Participant {
            label: label.into(),
            ..member(id, groups)
        };
        let all = [
            called("a", "Claude opus", &[]),
            called("b", "Claude opus 2", &["the reviewers"]),
            called("c", "Claude", &["the reviewers"]),
        ];
        let named = |t: &str| target_of(t, &all);
        let one = |n: &str| Target::Named(vec![n.to_owned()]);
        assert_eq!(named("@Claude opus, which store?"), one("Claude opus"));
        assert_eq!(named("What now, @claude opus 2?"), one("Claude opus 2"));
        assert_eq!(named("@Claude what now?"), one("Claude"));
        assert_eq!(named("@the reviewers look"), one("the reviewers"));
        assert_eq!(named("Do we need @types/node?"), Target::All);
        assert_eq!(named("@Claudia look"), one("Claudia"));
        assert_eq!(named("@Claude opus，用哪个？"), one("Claude opus"));
        assert_eq!(named("Write to me@example.com or @ noon"), Target::All);
    }

    #[test]
    fn settings_name_participants_by_id_and_refuse_a_name_that_is_nobodys() {
        let mut all = [member("a", &[]), member("b", &[])];
        let before = Settings::default();
        let named = |editors: &[&str]| {
            before
                .with(&json!({ "editing": { "mode": "named", "editors": editors } }))
                .unwrap()
        };
        assert_eq!(
            named(&["B"]).naming(&all, &before).unwrap().editing,
            Editing::Named(vec!["b".into()])
        );
        assert_eq!(
            named(&["Zoe"]).naming(&all, &before),
            Err("no participant is called Zoe: the participants are A, B".to_owned())
        );
        // One who left keeps its place, and a name kept before is never in the way of a change.
        all[1].left = true;
        assert!(named(&["b"]).naming(&all, &before).is_ok());
        let kept = named(&["Zoe"]);
        let slower = kept.with(&json!({ "pace": "sequential" })).unwrap();
        assert!(slower.naming(&all, &kept).is_ok());
    }

    #[test]
    fn batches_follow_the_pace() {
        let all = [
            member("a", &["g1"]),
            member("b", &["g2"]),
            member("c", &["g1"]),
            member("d", &[]),
        ];
        let asked: Vec<&Participant> = all.iter().collect();
        let ids = |b: Vec<Vec<&Participant>>| -> Vec<Vec<String>> {
            b.iter()
                .map(|g| g.iter().map(|p| p.id.clone()).collect())
                .collect()
        };
        assert_eq!(
            ids(batches(&asked, Pace::Together)),
            [vec!["a", "b", "c", "d"]]
        );
        assert_eq!(ids(batches(&asked, Pace::Sequential)).len(), 4);
        assert_eq!(
            ids(batches(&asked, Pace::Groups)),
            [vec!["a", "c"], vec!["b"], vec!["d"]]
        );
    }

    #[test]
    fn an_answer_given_alone_never_shows_before_everyone_has_answered() {
        let entries = vec![
            Entry::Asked {
                question: 1,
                by: "owner".into(),
                action: Action::Ask,
                to: vec!["a".into(), "b".into()],
                text: "Which store?".into(),
            },
            Entry::Answered {
                question: 1,
                participant: "a".into(),
                independent: true,
                changed: None,
                text: "SQLite".into(),
            },
            Entry::Answered {
                question: 1,
                participant: "a".into(),
                independent: false,
                changed: Some(true),
                text: "Postgres after all".into(),
            },
            Entry::Decided {
                question: 1,
                by: "owner".into(),
                text: "Postgres".into(),
            },
        ];
        let label = |id: &str| id.to_uppercase();
        let hidden = context_for(&entries, "c", 0, Context::Transcript, Some(1), &label);
        assert!(
            hidden.contains("Which store?")
                && !hidden.contains("SQLite")
                && !hidden.contains("Postgres after all")
        );
        let changes = context_for(&entries, "c", 0, Context::Changes, None, &label);
        assert!(
            changes.contains("A: Postgres after all") && !changes.contains("SQLite"),
            "{changes}"
        );
        let transcript = context_for(&entries, "c", 0, Context::Transcript, None, &label);
        assert!(transcript.contains("A: SQLite") && transcript.contains("A: Postgres after all"));
        assert_eq!(
            context_for(&entries, "c", 4, Context::Transcript, None, &label),
            ""
        );
    }

    #[test]
    fn a_participant_is_not_told_its_own_answer_or_the_question_it_is_asked_now_again() {
        let asked = |question, to: &[&str], text: &str| Entry::Asked {
            question,
            by: "owner".into(),
            action: Action::Ask,
            to: to.iter().map(|id| (*id).to_owned()).collect(),
            text: text.into(),
        };
        let answered = |participant: &str, text: &str| Entry::Answered {
            question: 1,
            participant: participant.into(),
            independent: true,
            changed: None,
            text: text.into(),
        };
        let entries = [
            asked(1, &["a", "b"], "Which store?"),
            answered("a", "SQLite"),
            answered("b", "Postgres"),
            asked(2, &["a"], "And which cache?"),
        ];
        let told = |me: &str| context_for(&entries, me, 1, Context::Changes, None, &str::to_owned);
        assert_eq!(told("a"), "- b: Postgres\n");
        assert_eq!(told("b"), "- a: SQLite\n- owner (ask): And which cache?\n");
    }

    #[test]
    fn a_position_is_read_from_the_closing_line() {
        assert_eq!(position("I agree.\n\nPosition: kept"), Some(false));
        assert_eq!(position("New view.\n`Position: changed`\n"), Some(true));
        assert_eq!(
            position("**Position: kept** — my answer stands: nothing changed."),
            Some(false)
        );
        assert_eq!(position("Position: unsure, it may have changed"), None);
        assert_eq!(position("No closing line"), None);
        // Asked where it leaves a proposal too, an answer closes with both lines, in either order.
        for both in [
            "No.\n\nHolds: no\n\nPosition: changed",
            "No.\n**Position: changed**\nHolds: no.",
        ] {
            assert_eq!(position(both), Some(true), "{both}");
            assert_eq!(crate::board::stance(both), Some(false), "{both}");
        }
    }

    #[test]
    fn editors_and_verifiers_are_whom_the_settings_name() {
        let mut all = vec![member("a", &[]), member("b", &[]), member("c", &[])];
        let ids = |v: Vec<&Participant>| v.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(editors(&all, &Editing::One(None))), ["a"]);
        assert_eq!(ids(editors(&all, &Editing::One(Some("C".into())))), ["c"]);
        assert_eq!(ids(editors(&all, &Editing::All)), ["a", "b", "c"]);
        assert_eq!(ids(editors(&all, &Editing::Owner)), Vec::<String>::new());
        assert_eq!(ids(verifiers(&all, "a", &Verifying::Others(1), &[])), ["b"]);
        assert_eq!(
            ids(verifiers(&all, "a", &Verifying::Others(5), &["c".into()])),
            ["c", "b"]
        );
        assert_eq!(
            ids(verifiers(
                &all,
                "c",
                &Verifying::Named(vec!["c".into(), "a".into()]),
                &[]
            )),
            ["a"]
        );
        all[1].left = true;
        assert_eq!(ids(verifiers(&all, "a", &Verifying::Others(2), &[])), ["c"]);
        assert_eq!(
            ids(verifiers(&all, "a", &Verifying::Off, &[])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn whoever_leaves_takes_no_role_along() {
        let all = [member("a", &[]), member("b", &[])];
        let named = Settings {
            editing: Editing::One(Some("b".into())),
            verifying: Verifying::Named(vec!["b".into()]),
            turns: vec!["b".into(), "a".into()],
            ..Settings::default()
        };
        let left = named.clone().without(&all[1]);
        assert_eq!(left.editing, Editing::One(None));
        assert_eq!(left.verifying, Verifying::Others(1));
        assert_eq!(left.turns, ["a"]);
        assert_eq!(named.clone().without(&all[0]).editing, named.editing);
        let several = Settings {
            editing: Editing::Named(vec!["a".into(), "B".into()]),
            ..Settings::default()
        };
        assert_eq!(
            several.without(&all[1]).editing,
            Editing::Named(vec!["a".into()])
        );
    }

    #[test]
    fn an_edit_finds_its_text_once_or_is_refused() {
        let plan = "- [ ] **1. One.**\n- [ ] **2. Two.**\n";
        let one = |find: &str, replace: &str| Replace {
            find: find.into(),
            replace: replace.into(),
        };
        assert_eq!(
            apply_edits(plan, &[one("1. One.", "1. First.")]).unwrap(),
            "- [ ] **1. First.**\n- [ ] **2. Two.**\n"
        );
        // A plan saved on Windows, and an agent that writes plain line feeds.
        assert_eq!(
            apply_edits(
                "# Plan\r\n\r\nOne.\r\nTwo.\r\n",
                &[one("One.\nTwo.", "One.\nNew.\nTwo.")]
            )
            .unwrap(),
            "# Plan\r\n\r\nOne.\r\nNew.\r\nTwo.\r\n"
        );
        assert!(apply_edits(plan, &[one("Three", "x")])
            .unwrap_err()
            .contains("not in the plan"));
        assert!(apply_edits(plan, &[one("- [ ] **", "x")])
            .unwrap_err()
            .contains("2 times"));
    }

    #[test]
    fn a_warning_and_a_budget_each_apply_only_when_set() {
        let none = Settings::default();
        assert_eq!(usage_check(u64::MAX, &none, false), None);
        let warn = Settings {
            warn_at_tokens: Some(100),
            ..Settings::default()
        };
        assert_eq!(usage_check(150, &warn, false), Some(false));
        assert_eq!(usage_check(150, &warn, true), None);
        let budget = Settings {
            budget_tokens: Some(100),
            ..Settings::default()
        };
        assert_eq!(usage_check(99, &budget, false), None);
        assert_eq!(usage_check(100, &budget, false), Some(true));
    }
}
