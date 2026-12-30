//! A council's settings: what each is called, what it may hold and what stands for it.

use serde_json::{json, Value};

use super::turns::{called, nobody};
use super::Participant;

/// What a participant is told of the council when it is asked something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    /// The question, the decisions, and each participant's latest position since its last turn.
    Changes,
    /// Everything said in the council since its last turn, word for word.
    Transcript,
}

/// How far the participants go on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Autonomy {
    /// The owner directs every exchange.
    Manual,
    /// The participants exchange once, then bring each meaningful decision to the owner.
    Collaborative,
    /// The participants review, challenge, correct and verify until no position changes, within
    /// the scope the owner authorised.
    Autonomous,
}

/// Who edits the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Editing {
    /// One participant: the one named, or the first in the council.
    One(Option<String>),
    /// The participants named.
    Named(Vec<String>),
    /// The owner alone.
    Owner,
    /// Every participant.
    All,
}

/// Who reads the plan back after an edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verifying {
    Off,
    /// This many participants other than the editor, in the council's order.
    Others(usize),
    /// The participants named; an editor named is skipped for its own edit.
    Named(Vec<String>),
}

/// How many answer at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Everyone asked, at once.
    Together,
    /// One group at a time, everyone in it at once; a participant in no group goes last.
    Groups,
    /// One after another.
    Sequential,
}

/// A council's settings: every default the owner can change, kept in one place every view reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub context: Context,
    /// No participant sees another's first answer to a question before giving its own.
    pub independent_first: bool,
    /// The order turns are taken in, by participant id; empty is the council's own order.
    pub turns: Vec<String>,
    pub pace: Pace,
    pub autonomy: Autonomy,
    /// The decisions the participants bring to the owner, in the owner's words.
    pub owner_decides: Vec<String>,
    pub editing: Editing,
    pub verifying: Verifying,
    /// Warn once a participant's usage reaches this many tokens; `None` warns never.
    pub warn_at_tokens: Option<u64>,
    /// Stop asking a participant once its usage reaches this many tokens; `None` sets no budget.
    pub budget_tokens: Option<u64>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            context: Context::Changes,
            independent_first: true,
            turns: Vec::new(),
            pace: Pace::Together,
            autonomy: Autonomy::Collaborative,
            owner_decides: vec!["architecture".to_owned()],
            editing: Editing::One(None),
            verifying: Verifying::Others(1),
            warn_at_tokens: None,
            budget_tokens: None,
        }
    }
}

/// The contract's key of a context.
#[must_use]
pub fn context_key(c: Context) -> &'static str {
    match c {
        Context::Changes => "changes",
        Context::Transcript => "transcript",
    }
}

/// A context by its contract key.
#[must_use]
pub fn context_of(key: &str) -> Option<Context> {
    match key {
        "changes" => Some(Context::Changes),
        "transcript" => Some(Context::Transcript),
        _ => None,
    }
}

pub(super) fn names(v: Option<&Value>) -> Option<Vec<String>> {
    v?.as_array()?
        .iter()
        .map(|n| {
            n.as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
        })
        .collect()
}

/// Every setting of a council, as a change names it.
const SETTINGS: [&str; 10] = [
    "context",
    "independentFirst",
    "turns",
    "pace",
    "autonomy",
    "ownerDecides",
    "editing",
    "verifying",
    "warnAtTokens",
    "budgetTokens",
];

/// What the setting `field` takes, said when it is given something else.
fn takes(field: &str) -> String {
    let what = match field {
        "context" => "changes or transcript",
        "independentFirst" => "true or false",
        "turns" => "a list of participants",
        "pace" => "together, groups or sequential",
        "autonomy" => "manual, collaborative or autonomous",
        "ownerDecides" => "a list of decisions in the owner's words",
        "editing.mode" => "one, named, owner or all",
        "verifying.mode" => "off, others or named",
        "editing.editors" | "verifying.verifiers" => {
            "a list of participants, with at least one when the mode is named"
        }
        "verifying.count" => "a whole number from 1 when the mode is others",
        "warnAtTokens" | "budgetTokens" => "a whole number of tokens from 1, or null for none",
        _ => {
            return format!(
                "a council has no setting called {field}: its settings are {}",
                SETTINGS.join(", ")
            )
        }
    };
    format!("the setting {field} is {what}")
}

pub(super) fn tokens(v: Option<&Value>) -> Result<Option<u64>, ()> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(n) => n.as_u64().filter(|n| *n > 0).map(Some).ok_or(()),
    }
}

/// How many answer at once, by its word.
fn pace_of(v: &Value) -> Option<Pace> {
    match v.as_str()? {
        "together" => Some(Pace::Together),
        "groups" => Some(Pace::Groups),
        "sequential" => Some(Pace::Sequential),
        _ => None,
    }
}

/// How far a council goes without the owner, by its word.
fn autonomy_of(v: &Value) -> Option<Autonomy> {
    match v.as_str()? {
        "manual" => Some(Autonomy::Manual),
        "collaborative" => Some(Autonomy::Collaborative),
        "autonomous" => Some(Autonomy::Autonomous),
        _ => None,
    }
}

/// Who may edit, or what the field that cannot take its value takes.
fn editing_of(v: &Value) -> Result<Editing, String> {
    let editors = match v.get("editors") {
        None | Some(Value::Null) => Vec::new(),
        some => names(some).ok_or_else(|| takes("editing.editors"))?,
    };
    match v.get("mode").and_then(Value::as_str) {
        Some("one") => Ok(Editing::One(editors.into_iter().next())),
        Some("named") if editors.is_empty() => Err(takes("editing.editors")),
        Some("named") => Ok(Editing::Named(editors)),
        Some("owner") => Ok(Editing::Owner),
        Some("all") => Ok(Editing::All),
        _ => Err(takes("editing.mode")),
    }
}

/// Who verifies an edit, or what the field that cannot take its value takes.
fn verifying_of(v: &Value) -> Result<Verifying, String> {
    match v.get("mode").and_then(Value::as_str) {
        Some("off") => Ok(Verifying::Off),
        Some("others") => v
            .get("count")
            .and_then(Value::as_u64)
            .filter(|n| *n > 0)
            .and_then(|n| usize::try_from(n).ok())
            .map(Verifying::Others)
            .ok_or_else(|| takes("verifying.count")),
        Some("named") => names(v.get("verifiers"))
            .filter(|n| !n.is_empty())
            .map(Verifying::Named)
            .ok_or_else(|| takes("verifying.verifiers")),
        _ => Err(takes("verifying.mode")),
    }
}

impl Settings {
    /// These settings once `gone` has left: what named it alone is the default again, so a council
    /// never loses its editor or its verifier unsaid.
    #[must_use]
    pub fn without(mut self, gone: &Participant) -> Self {
        let stay = |names: &mut Vec<String>| {
            names.retain(|name| !gone.answers_to(name));
            !names.is_empty()
        };
        let usual = Self::default();
        let edited = match &mut self.editing {
            Editing::One(Some(name)) => !gone.answers_to(name),
            Editing::Named(names) => stay(names),
            Editing::One(None) | Editing::Owner | Editing::All => true,
        };
        if !edited {
            self.editing = usual.editing;
        }
        if let Verifying::Named(names) = &mut self.verifying {
            if !stay(names) {
                self.verifying = usual.verifying;
            }
        }
        stay(&mut self.turns);
        self
    }

    /// As the contract shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let (editing, editors) = match &self.editing {
            Editing::One(who) => ("one", who.iter().cloned().collect::<Vec<_>>()),
            Editing::Named(who) => ("named", who.clone()),
            Editing::Owner => ("owner", Vec::new()),
            Editing::All => ("all", Vec::new()),
        };
        let (verifying, count, verifiers) = match &self.verifying {
            Verifying::Off => ("off", 0, Vec::new()),
            Verifying::Others(n) => ("others", *n, Vec::new()),
            Verifying::Named(who) => ("named", 0, who.clone()),
        };
        json!({
            "context": context_key(self.context),
            "independentFirst": self.independent_first,
            "turns": self.turns,
            "pace": match self.pace { Pace::Together => "together", Pace::Groups => "groups", Pace::Sequential => "sequential" },
            "autonomy": match self.autonomy { Autonomy::Manual => "manual", Autonomy::Collaborative => "collaborative", Autonomy::Autonomous => "autonomous" },
            "ownerDecides": self.owner_decides,
            "editing": { "mode": editing, "editors": editors },
            "verifying": { "mode": verifying, "count": count, "verifiers": verifiers },
            "warnAtTokens": self.warn_at_tokens,
            "budgetTokens": self.budget_tokens,
        })
    }

    /// These settings with `change` laid over them: each field it names is checked and set, the
    /// rest stay.
    ///
    /// # Errors
    /// The first field that cannot take its value, by its name, with what it takes.
    pub fn with(&self, change: &Value) -> Result<Self, String> {
        let fields = change
            .as_object()
            .ok_or_else(|| format!("the settings are named fields: {}", SETTINGS.join(", ")))?;
        let mut next = self.clone();
        for (key, v) in fields {
            let wrong = || takes(key);
            match key.as_str() {
                "context" => next.context = v.as_str().and_then(context_of).ok_or_else(wrong)?,
                "independentFirst" => next.independent_first = v.as_bool().ok_or_else(wrong)?,
                "turns" => next.turns = names(Some(v)).ok_or_else(wrong)?,
                "pace" => next.pace = pace_of(v).ok_or_else(wrong)?,
                "autonomy" => next.autonomy = autonomy_of(v).ok_or_else(wrong)?,
                "ownerDecides" => next.owner_decides = names(Some(v)).ok_or_else(wrong)?,
                "editing" => next.editing = editing_of(v)?,
                "verifying" => next.verifying = verifying_of(v)?,
                "warnAtTokens" => next.warn_at_tokens = tokens(Some(v)).map_err(|()| wrong())?,
                "budgetTokens" => next.budget_tokens = tokens(Some(v)).map_err(|()| wrong())?,
                _ => return Err(wrong()),
            }
        }
        Ok(next)
    }

    /// These settings with every participant they name by its id, so that a new label changes
    /// nobody's part. One that `saved` named already stays as it was kept.
    ///
    /// # Errors
    /// A name that is no participant's, with the ones there are.
    pub fn naming(mut self, participants: &[Participant], saved: &Self) -> Result<Self, String> {
        let kept: Vec<String> = saved
            .clone()
            .named()
            .into_iter()
            .map(std::mem::take)
            .collect();
        for name in self.named() {
            if let Some(p) = called(participants, name) {
                name.clone_from(&p.id);
            } else if !kept.contains(name) {
                return Err(nobody(participants, name, false));
            }
        }
        Ok(self)
    }

    /// Every place these settings name a participant.
    fn named(&mut self) -> Vec<&mut String> {
        let mut all: Vec<&mut String> = self.turns.iter_mut().collect();
        match &mut self.editing {
            Editing::One(who) => all.extend(who.iter_mut()),
            Editing::Named(who) => all.extend(who.iter_mut()),
            Editing::Owner | Editing::All => {}
        }
        if let Verifying::Named(who) = &mut self.verifying {
            all.extend(who.iter_mut());
        }
        all
    }
}
