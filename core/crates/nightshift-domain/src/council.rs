//! A planning council: any number of participants plan one project's work together, and the
//! owner decides. Everything here is a default the owner can change per council and per
//! participant: what each participant is told, the order of turns, who edits the plan and who
//! verifies it, how many answer at once, and whether usage warns or stops at a budget. Nothing
//! caps the participants, the rounds or the evidence read.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{json, Value};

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

fn context_key(c: Context) -> &'static str {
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

fn names(v: Option<&Value>) -> Option<Vec<String>> {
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

fn tokens(v: Option<&Value>) -> Result<Option<u64>, ()> {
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

/// The participant `name` names, by id or label; one still in the council before one that left.
fn called<'a>(participants: &'a [Participant], name: &str) -> Option<&'a Participant> {
    let mut named = participants.iter().filter(|p| p.answers_to(name));
    named.clone().find(|p| !p.left).or_else(|| named.next())
}

/// Every group the participants still in the council are in, once each.
fn groups_of(participants: &[Participant]) -> Vec<&str> {
    let mut all: Vec<&str> = Vec::new();
    for g in participants
        .iter()
        .filter(|p| !p.left)
        .flat_map(|p| &p.groups)
    {
        if !all.iter().any(|known| known.eq_ignore_ascii_case(g)) {
            all.push(g);
        }
    }
    all
}

/// Says that `name` is nobody in the council, with the names that are: its participants', and its
/// groups' where a group fits too.
fn nobody(participants: &[Participant], name: &str, or_group: bool) -> String {
    let labels: Vec<&str> = participants
        .iter()
        .filter(|p| !p.left)
        .map(|p| p.label.as_str())
        .collect();
    let what = if or_group {
        "participant or group"
    } else {
        "participant"
    };
    if labels.is_empty() {
        return format!("no {what} is called {name}: nobody is in the council");
    }
    let mut said = format!(
        "no {what} is called {name}: the participants are {}",
        labels.join(", ")
    );
    let groups = groups_of(participants);
    if or_group && !groups.is_empty() {
        put!(said, ", and the groups are {}", groups.join(", "));
    }
    said
}

/// Who a message is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    All,
    /// Participants and groups by name, as `@name` writes them.
    Named(Vec<String>),
}

/// What may follow a name in a sentence without being part of it.
const AFTER_A_NAME: [char; 6] = [',', '.', ':', ';', '!', '?'];

/// Whether `text` opens with the whole of `name`, whatever its case. A space or the end follows
/// it, after any mark of `AFTER_A_NAME`, or a mark of a script that leaves no space, as `，` does.
fn opens_with(text: &str, name: &str) -> bool {
    let Some(after) = text
        .get(..name.len())
        .filter(|start| start.eq_ignore_ascii_case(name))
        .and_then(|_| text.get(name.len()..))
    else {
        return false;
    };
    after.starts_with(|c: char| !c.is_ascii() && !c.is_alphanumeric())
        || after
            .trim_start_matches(AFTER_A_NAME)
            .chars()
            .next()
            .is_none_or(char::is_whitespace)
}

/// Who `text` addresses: each `@name` at the start of a word, or everyone when it names none
/// or names `@all`. A name of one of `participants` or of its group is read whole, however many
/// words it has, the longest that fits first; any other is the one word after the `@`. The text
/// itself goes as written.
#[must_use]
pub fn target_of(text: &str, participants: &[Participant]) -> Target {
    let mut known: Vec<&str> = participants
        .iter()
        .filter(|p| !p.left)
        .flat_map(|p| [p.label.as_str(), p.id.as_str()])
        .chain(groups_of(participants))
        .filter(|name| !name.is_empty())
        .collect();
    known.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let mut named: Vec<String> = Vec::new();
    let mut starts_a_word = true;
    for (at, c) in text.char_indices() {
        if c == '@' && starts_a_word {
            let rest = &text[at + c.len_utf8()..];
            let word = rest
                .split_whitespace()
                .next()
                .filter(|_| !rest.starts_with(char::is_whitespace))
                .unwrap_or_default()
                .trim_end_matches(AFTER_A_NAME);
            let name = known
                .iter()
                .copied()
                .find(|name| opens_with(rest, name))
                .unwrap_or(word);
            if !name.is_empty() {
                named.push(name.to_owned());
            }
        }
        starts_a_word = c.is_whitespace();
    }
    if named.is_empty() || named.iter().any(|n| n.eq_ignore_ascii_case("all")) {
        Target::All
    } else {
        Target::Named(named)
    }
}

/// The participants still in the council that `target` reaches, in the order `settings` takes
/// turns. A name that is a group reaches everyone in it.
///
/// # Errors
/// A name that is no participant and no group of one, with the ones there are.
pub fn reached<'a>(
    participants: &'a [Participant],
    target: &Target,
    settings: &Settings,
) -> Result<Vec<&'a Participant>, String> {
    let present: Vec<&Participant> = participants.iter().filter(|p| !p.left).collect();
    let picked: Vec<&Participant> = match target {
        Target::All => present,
        Target::Named(names) => {
            for n in names {
                if !present.iter().any(|p| p.answers_to(n) || p.is_in(n)) {
                    return Err(nobody(participants, n, true));
                }
            }
            present
                .into_iter()
                .filter(|p| names.iter().any(|n| p.answers_to(n) || p.is_in(n)))
                .collect()
        }
    };
    Ok(in_turn_order(picked, &settings.turns))
}

fn in_turn_order<'a>(mut picked: Vec<&'a Participant>, turns: &[String]) -> Vec<&'a Participant> {
    let place = |p: &Participant| turns.iter().position(|t| *t == p.id).unwrap_or(usize::MAX);
    picked.sort_by_key(|p| place(p));
    picked
}

/// The participants asked, in the batches they answer in: everyone at once, one group at a
/// time, or one after another.
#[must_use]
pub fn batches<'a>(asked: &[&'a Participant], pace: Pace) -> Vec<Vec<&'a Participant>> {
    match pace {
        Pace::Together => vec![asked.to_vec()],
        Pace::Sequential => asked.iter().map(|p| vec![*p]).collect(),
        Pace::Groups => {
            let mut by_group: BTreeMap<String, Vec<&Participant>> = BTreeMap::new();
            let mut alone = Vec::new();
            for p in asked {
                match p.groups.first() {
                    Some(g) => by_group.entry(g.clone()).or_default().push(*p),
                    None => alone.push(*p),
                }
            }
            let mut out: Vec<Vec<&Participant>> = by_group.into_values().collect();
            if !alone.is_empty() {
                out.push(alone);
            }
            out
        }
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

fn excerpt(text: &str) -> String {
    text.trim().to_owned()
}

/// One entry as a participant reads it.
fn told(entry: &Entry, label: &dyn Fn(&str) -> String) -> Option<String> {
    Some(match entry {
        Entry::Asked {
            by, action, text, ..
        } => {
            format!("{by} ({}): {}", action.key(), excerpt(text))
        }
        Entry::Answered {
            participant, text, ..
        } => format!("{}: {}", label(participant), excerpt(text)),
        Entry::Unanswered { participant, .. } => format!("{} gave no answer.", label(participant)),
        Entry::Edited {
            participant,
            from,
            to: Some(to),
        } => format!(
            "{} edited the plan from revision {from} to {to}.",
            label(participant)
        ),
        Entry::Edited { .. } | Entry::Usage { .. } => return None,
        Entry::Verified {
            participant,
            revision,
            text,
        } => format!(
            "{} read revision {revision} back: {}",
            label(participant),
            excerpt(text)
        ),
        Entry::Decided { by, text, .. } => format!("{by} decided: {}", excerpt(text)),
        Entry::Stopped { by } => format!("{by} stopped the round."),
        Entry::Joined { participant } => format!("{} joined.", label(participant)),
        Entry::Left { participant } => format!("{} left.", label(participant)),
    })
}

/// What `entries[since..]` tell the participant `me`: every entry word for word for `Transcript`;
/// for `Changes` the questions, edits, verifications and decisions, and of the answers only each
/// other participant's latest to each question, since its own are in its conversation. The
/// question it is asked now is left out: it follows whole. An answer to `hide` (the question
/// being answered alone) never shows, so no participant sees another's first answer before
/// giving its own.
#[must_use]
pub fn context_for(
    entries: &[Entry],
    me: &str,
    since: usize,
    mode: Context,
    hide: Option<usize>,
    label: &dyn Fn(&str) -> String,
) -> String {
    let fresh = entries.get(since..).unwrap_or_default();
    let latest = |at: usize, q: usize, who: &str| {
        !fresh[at + 1..].iter().any(|e| {
            matches!(e, Entry::Answered { question, participant, .. } if *question == q && participant == who)
        })
    };
    let asked_now = fresh
        .iter()
        .rposition(|e| matches!(e, Entry::Asked { to, .. } if to.iter().any(|id| id == me)));
    let mut out = String::new();
    for (at, e) in fresh.iter().enumerate() {
        if asked_now == Some(at) {
            continue;
        }
        if let Entry::Answered {
            question,
            participant,
            ..
        } = e
        {
            if hide == Some(*question) {
                continue;
            }
            if mode == Context::Changes
                && (participant == me || !latest(at, *question, participant))
            {
                continue;
            }
        }
        if let Some(line) = told(e, label) {
            put!(out, "- {line}\n");
        }
    }
    out
}

/// The words that open every message to a participant: who it is in the council, how to read
/// and edit the plan, and what stays the owner's.
#[must_use]
pub fn role(
    me: &Participant,
    others: &[&Participant],
    edits: bool,
    settings: &Settings,
    tools: &Tools,
) -> String {
    let mut out = format!(
        "You are {} in a planning council about this project's plan. ",
        me.label
    );
    if others.is_empty() {
        out.push_str("No other participant is in it now. ");
    } else {
        let names: Vec<&str> = others.iter().map(|p| p.label.as_str()).collect();
        put!(out, "The others are {}. ", names.join(", "));
    }
    put!(
        out,
        "Read the plan with the {} tool; read whatever in the repository you need as evidence. ",
        tools.read
    );
    out.push_str(
        "The owner reads your answers: write them in plain words, without the plan's revision or any other id. ",
    );
    if edits {
        put!(
            out,
            "You may edit the plan with the {} tool, naming the revision you read: an edit made on an older revision is refused with the plan as it now stands, so read it again and redo your change. ",
            tools.edit
        );
    } else {
        out.push_str("You do not edit the plan; propose changes in your answer. ");
    }
    if !settings.owner_decides.is_empty() {
        put!(
            out,
            "Bring these decisions to the owner rather than making them: {}. ",
            settings.owner_decides.join(", ")
        );
    }
    out.trim_end().to_owned()
}

/// The names of the council's plan tools, as the participant's MCP server offers them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub read: String,
    pub edit: String,
}

/// The closing line an answer may end with to say whether its position changed.
pub const POSITION_LINE: &str = "Position:";

/// What a participant is asked to do with a message. `edit` is the tool it changes the plan with,
/// when it is one that edits it now: who does can change after a participant was told its role.
#[must_use]
pub fn ask(action: Action, text: &str, independent: bool, edit: Option<&str>) -> String {
    let apply = edit.map_or_else(
        || "Another participant edits the plan: say what in it should change for this".to_owned(),
        |tool| format!("You edit the plan: apply what was agreed to it with the {tool} tool, and say exactly what you changed"),
    );
    let what = match action {
        Action::Ask => "Answer this",
        Action::Challenge => "Challenge this: find what is wrong, missing or unproven in it, with evidence from the repository",
        Action::Verify => "Verify this independently against the plan and the repository, and say what holds and what does not",
        Action::Compare => "Compare the answers given so far: where they agree, where they differ, and which is right, with evidence",
        Action::Apply => &apply,
    };
    let alone = if independent {
        " Give your own answer: you will see the others' after everyone has answered."
    } else {
        ""
    };
    format!("{what}:{alone}\n\n{}", text.trim())
}

/// The exchange after everyone answered alone: the others' answers, and the ask to keep or change
/// one's position with reasons, to point out factual errors and to show evidence. `closing` is what
/// else an answer is asked to end with.
#[must_use]
pub fn exchange(others: &[(String, String)], closing: Option<&str>) -> String {
    let mut out = String::from(
        "Everyone has answered. Here are the others' answers. Keep or change your position, with your reasons; point out any factual error in another answer and show the evidence from the repository.\n",
    );
    for (who, text) in others {
        put!(out, "\n{who}:\n{}\n", text.trim());
    }
    if let Some(line) = closing {
        put!(out, "\n{line}\n");
    }
    put!(
        out,
        "\nEnd with one line: `{POSITION_LINE} kept` or `{POSITION_LINE} changed`."
    );
    out
}

/// What a verifier is asked after an edit: to read the saved plan and report, from the file and
/// the repository, what was agreed, what was put in, what was missed, what contradicts another
/// requirement and what is still open.
#[must_use]
pub fn verify(revision: &str, agreed: &str) -> String {
    format!(
        "The plan was edited; it is now at revision {revision}. Read the saved plan, and the repository where it matters, and report under these headings: Agreed, Put in, Missed, Contradicts, Open. What was agreed:\n\n{}",
        agreed.trim()
    )
}

/// The closing lines an answer may be asked for: where it leaves a proposal, and its position.
const CLOSING_LINES: usize = 2;

/// The word an answer says on its closing line that starts with `name`, in lower case; a reason
/// written after it on the same line is left out.
#[must_use]
pub fn closing(answer: &str, name: &str) -> Option<String> {
    answer
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(CLOSING_LINES)
        .find_map(|l| l.trim().trim_matches(['`', '*']).strip_prefix(name))
        .and_then(|said| {
            said.split(|c: char| !c.is_alphanumeric())
                .find(|word| !word.is_empty())
                .map(str::to_ascii_lowercase)
        })
}

/// Whether an answer says its position changed, from its closing line.
#[must_use]
pub fn position(answer: &str) -> Option<bool> {
    match closing(answer, POSITION_LINE)?.as_str() {
        "kept" => Some(false),
        "changed" => Some(true),
        _ => None,
    }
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

/// `text` with each replacement made in order.
///
/// # Errors
/// A replacement whose text is not found, or found more than once, by its place in the list.
pub fn apply_edits(text: &str, edits: &[Replace]) -> Result<String, String> {
    let mut out = text.to_owned();
    for (i, e) in edits.iter().enumerate() {
        if e.find.is_empty() {
            return Err(format!("edit {} has nothing to find", i + 1));
        }
        match out.matches(e.find.as_str()).count() {
            1 => out = out.replacen(e.find.as_str(), &e.replace, 1),
            0 => return Err(format!("edit {}: its text is not in the plan", i + 1)),
            n => {
                return Err(format!(
                    "edit {}: its text is in the plan {n} times; include more around it",
                    i + 1
                ))
            }
        }
    }
    Ok(out)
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
