//! A plan's proposal board: ideas, section changes and whole-plan reviews wait on it apart from
//! the approved plan, each moved through the stages the person chooses. The board is never a
//! second punch list: a proposal becomes part of the plan only when it is accepted, through the
//! plan's own revision-checked write, and nothing here ever makes a second copy of a proposal or
//! of a plan item. Every change names the board revision it was made from; one made from an
//! older revision is refused, so the person sees the board as it stands.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Map, Value};

use crate::council::Replace;
use crate::plan_records::{self, PlanItem};
use crate::punch::ItemState;

mod asking;
mod plan_changes;
mod request;
mod sequence;
mod target;

pub use asking::{
    ask, ask_stance, edits_of, idea_item, into_plan, missing_from, stance, Markers, STANCE_LINE,
};

use request::stages_of;
pub use request::Request;

pub use plan_changes::{changes, move_item, ChangeKind, PlanChange, ABOVE_ITEMS};
pub use sequence::{sequence, Sequence, Step, Unmet};

/// One stage a proposal can go through. A workflow lists them in any order, any number of times.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Propose,
    Review,
    Challenge,
    Revise,
    Approve,
    Verify,
    Sequence,
    Dispatch,
}

impl Stage {
    /// Every stage, in the contract's order.
    pub const ALL: [Self; 8] = [
        Self::Propose,
        Self::Review,
        Self::Challenge,
        Self::Revise,
        Self::Approve,
        Self::Verify,
        Self::Sequence,
        Self::Dispatch,
    ];

    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Propose => "propose",
            Self::Review => "review",
            Self::Challenge => "challenge",
            Self::Revise => "revise",
            Self::Approve => "approve",
            Self::Verify => "verify",
            Self::Sequence => "sequence",
            Self::Dispatch => "dispatch",
        }
    }

    #[must_use]
    pub fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// The workflow a new board suggests. No stage gates any other: each is the person's to skip,
/// repeat, reorder or drop.
pub const DEFAULT_WORKFLOW: [Stage; 5] = [
    Stage::Propose,
    Stage::Review,
    Stage::Revise,
    Stage::Approve,
    Stage::Dispatch,
];

/// Where a proposal stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Open,
    Accepted,
    SetAside,
    Later,
}

impl State {
    pub const ALL: [Self; 4] = [Self::Open, Self::Accepted, Self::SetAside, Self::Later];

    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Accepted => "accepted",
            Self::SetAside => "set-aside",
            Self::Later => "later",
        }
    }

    #[must_use]
    pub fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// What a proposal is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// One idea, which becomes a new item when accepted.
    Idea,
    /// One section of the plan, changed by find and replace blocks.
    Section,
    /// The whole plan, changed by find and replace blocks.
    Plan,
}

impl Scope {
    pub const ALL: [Self; 3] = [Self::Idea, Self::Section, Self::Plan];

    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Idea => "idea",
            Self::Section => "section",
            Self::Plan => "plan",
        }
    }

    #[must_use]
    pub fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// How a proposal goes to the participants it is routed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Each answers on its own; no one sees another's answer first.
    Independent,
    /// All at once, then one exchange in which each sees the others' answers.
    Together,
    /// One after another, each seeing the answers before its own.
    Ordered,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Independent, Self::Together, Self::Ordered];

    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Independent => "independent",
            Self::Together => "together",
            Self::Ordered => "ordered",
        }
    }

    #[must_use]
    pub fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// One version of a proposal's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    pub number: u64,
    pub text: String,
    pub by: String,
    pub plan_revision: Option<String>,
    pub at: String,
}

/// What one participant said about one revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub participant: String,
    pub stage: Stage,
    pub revision: u64,
    pub text: String,
    pub agrees: Option<bool>,
    pub at: String,
}

/// One time a proposal was sent to participants, and who has still to answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub stage: Stage,
    pub to: Vec<String>,
    pub mode: Mode,
    pub revision: u64,
    pub waiting: Vec<String>,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub id: String,
    pub title: String,
    pub scope: Scope,
    pub target: Option<String>,
    pub state: State,
    pub stage: Option<Stage>,
    pub by: String,
    pub revisions: Vec<Revision>,
    pub responses: Vec<Response>,
    pub routes: Vec<Route>,
    pub workflow: Option<Vec<Stage>>,
    pub position: usize,
    pub accepted_revision: Option<String>,
    /// The plan item an accepted idea became.
    pub item: Option<String>,
    /// The proposal this one was combined into.
    pub combined_into: Option<String>,
}

impl Proposal {
    /// Its latest revision; every proposal has one from the start.
    #[must_use]
    pub fn latest(&self) -> Option<&Revision> {
        self.revisions.last()
    }

    /// Whether the participants' latest answers to its latest revision disagree.
    #[must_use]
    pub fn disagreement(&self) -> bool {
        let Some(latest) = self.latest() else {
            return false;
        };
        let mut last: BTreeMap<&str, Option<bool>> = BTreeMap::new();
        for r in self
            .responses
            .iter()
            .filter(|r| r.revision == latest.number)
        {
            last.insert(&r.participant, r.agrees);
        }
        let said: BTreeSet<bool> = last.values().filter_map(|a| *a).collect();
        said.len() > 1
    }

    /// Puts it in `state`; one that is not set aside any more stands for itself again.
    fn now(&mut self, state: State) {
        self.state = state;
        if state != State::SetAside {
            self.combined_into = None;
        }
    }
}

/// The approval of one plan revision for launch, with the plan as it was then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub revision: String,
    pub by: String,
    pub at: String,
    pub text: String,
}

/// The one start of an approved revision: its shift, or why it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispatch {
    pub revision: String,
    pub shift: Option<String>,
    pub failure: Option<String>,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub revision: u64,
    pub workflow: Vec<Stage>,
    pub proposals: Vec<Proposal>,
    pub approved: Option<Approval>,
    pub dispatched: Option<Dispatch>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            revision: 0,
            workflow: DEFAULT_WORKFLOW.to_vec(),
            proposals: Vec::new(),
            approved: None,
            dispatched: None,
        }
    }
}

/// A change to the board, as the contract's `BoardChange` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Add {
        title: String,
        text: String,
        scope: Scope,
        target: Option<String>,
    },
    Revise {
        id: String,
        text: String,
    },
    Route {
        id: String,
        stage: Stage,
        to: Vec<String>,
        mode: Mode,
    },
    State {
        id: String,
        state: State,
    },
    Move {
        id: String,
        to: usize,
    },
    Workflow {
        id: Option<String>,
        stages: Option<Vec<Stage>>,
    },
    Accept {
        id: String,
        plan_revision: String,
    },
    /// Move the plan's open item `item` to place `to` among the open items, from 0.
    MoveItem {
        item: String,
        to: usize,
        plan_revision: String,
    },
    Combine {
        ids: Vec<String>,
        title: String,
        text: String,
    },
    Approve {
        plan_revision: String,
    },
    Dispatch {
        plan_revision: String,
        host: String,
        connection: Option<String>,
        model: Option<String>,
        effort: Option<String>,
        /// The representative a dispatch not clicked by the person is made for.
        representative: Option<String>,
    },
}

/// Who made a change, when, and what it may need from outside the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub by: String,
    pub at: String,
    /// The plan's revision now, for a new revision's record; `None` when the plan is gone.
    pub plan_revision: Option<String>,
    /// The id a new proposal takes.
    pub new_id: String,
}

/// Why a change was not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// It was made from an older board revision.
    Stale,
    /// No proposal by that id.
    Unknown(String),
    /// It cannot be made as asked, in words a person reads.
    Invalid(String),
}

impl Board {
    /// Whether a change made from `revision` may be made: only from the board as it stands.
    ///
    /// # Errors
    /// The board moved on since.
    pub fn current(&self, revision: u64) -> Result<(), Refusal> {
        if revision == self.revision {
            Ok(())
        } else {
            Err(Refusal::Stale)
        }
    }

    fn find(&self, id: &str) -> Result<usize, Refusal> {
        self.proposals
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| Refusal::Unknown(id.to_owned()))
    }

    /// The proposal `id`.
    ///
    /// # Errors
    /// No proposal by that id.
    pub fn proposal(&self, id: &str) -> Result<&Proposal, Refusal> {
        self.find(id).map(|at| &self.proposals[at])
    }

    fn next_position(&self) -> usize {
        self.proposals
            .iter()
            .map(|p| p.position + 1)
            .max()
            .unwrap_or(0)
    }

    fn renumber(&mut self) {
        let mut order: Vec<usize> = (0..self.proposals.len()).collect();
        order.sort_by_key(|&i| self.proposals[i].position);
        for (place, i) in order.into_iter().enumerate() {
            self.proposals[i].position = place;
        }
    }

    fn new_proposal(
        made: &Made,
        title: &str,
        text: &str,
        scope: Scope,
        target: Option<String>,
    ) -> Proposal {
        Proposal {
            id: made.new_id.clone(),
            title: title.trim().to_owned(),
            scope,
            target,
            state: State::Open,
            stage: None,
            by: made.by.clone(),
            revisions: vec![Revision {
                number: 1,
                text: text.to_owned(),
                by: made.by.clone(),
                plan_revision: made.plan_revision.clone(),
                at: made.at.clone(),
            }],
            responses: Vec::new(),
            routes: Vec::new(),
            workflow: None,
            position: 0,
            accepted_revision: None,
            item: None,
            combined_into: None,
        }
    }

    /// Make one of the changes the board makes on its own: add, revise, set a state, move, change
    /// a workflow, or combine. The board revision goes up by one.
    ///
    /// # Errors
    /// No such proposal, or the change cannot be made as asked; a change that needs the plan,
    /// the council or a start is not one of these.
    pub fn apply(&mut self, change: &Change, made: &Made) -> Result<(), Refusal> {
        match change {
            Change::Add {
                title,
                text,
                scope,
                target,
            } => {
                let mut p = Self::new_proposal(made, title, text, *scope, target.clone());
                p.position = self.next_position();
                self.proposals.push(p);
            }
            Change::Revise { id, text } => self.revise(id, text, made)?,
            Change::State { id, state } => self.set_state(id, *state)?,
            Change::Move { id, to } => self.move_to(id, *to)?,
            Change::Workflow { id, stages } => match id {
                Some(id) => {
                    let at = self.find(id)?;
                    self.proposals[at].workflow.clone_from(stages);
                }
                None => {
                    self.workflow = stages.clone().unwrap_or_else(|| DEFAULT_WORKFLOW.to_vec());
                }
            },
            Change::Combine { ids, title, text } => self.combine(ids, title, text, made)?,
            Change::Route { .. }
            | Change::Accept { .. }
            | Change::MoveItem { .. }
            | Change::Approve { .. }
            | Change::Dispatch { .. } => {
                return Err(Refusal::Invalid(
                    "this change is made with the plan, the council or a start".to_owned(),
                ))
            }
        }
        self.renumber();
        self.revision += 1;
        Ok(())
    }

    /// A new revision of an open or set-aside proposal; one in the plan is changed by a new
    /// proposal instead.
    fn revise(&mut self, id: &str, text: &str, made: &Made) -> Result<(), Refusal> {
        let at = self.find(id)?;
        let p = &mut self.proposals[at];
        if p.state == State::Accepted {
            return Err(Refusal::Invalid(format!(
                "{} is in the plan already; put a new proposal on the board to change it",
                p.title
            )));
        }
        let last = p.latest().map_or(0, |r| r.number);
        if p.latest().is_some_and(|r| r.text == text) {
            return Err(Refusal::Invalid(format!(
                "the text is revision {last} as it stands"
            )));
        }
        p.revisions.push(Revision {
            number: last + 1,
            text: text.to_owned(),
            by: made.by.clone(),
            plan_revision: made.plan_revision.clone(),
            at: made.at.clone(),
        });
        p.now(State::Open);
        Ok(())
    }

    /// A proposal set open, aside or for later; one is accepted only by writing it into the plan.
    fn set_state(&mut self, id: &str, state: State) -> Result<(), Refusal> {
        let at = self.find(id)?;
        let p = &mut self.proposals[at];
        if state == State::Accepted {
            return Err(Refusal::Invalid(
                "a proposal is accepted by writing it into the plan".to_owned(),
            ));
        }
        if p.state == State::Accepted {
            return Err(Refusal::Invalid(format!(
                "{} is in the plan already",
                p.title
            )));
        }
        p.now(state);
        Ok(())
    }

    /// The proposal moved to place `to` among the board's proposals.
    fn move_to(&mut self, id: &str, to: usize) -> Result<(), Refusal> {
        self.find(id)?;
        if to >= self.proposals.len() {
            return Err(Refusal::Invalid(format!(
                "the board holds {} proposals; place {to} is past them",
                self.proposals.len()
            )));
        }
        let mut order: Vec<String> = {
            let mut all: Vec<&Proposal> = self.proposals.iter().collect();
            all.sort_by_key(|p| p.position);
            all.into_iter().map(|p| p.id.clone()).collect()
        };
        order.retain(|p| p != id);
        order.insert(to, id.to_owned());
        for p in &mut self.proposals {
            p.position = order.iter().position(|o| *o == p.id).unwrap_or(p.position);
        }
        Ok(())
    }

    fn combine(
        &mut self,
        ids: &[String],
        title: &str,
        text: &str,
        made: &Made,
    ) -> Result<(), Refusal> {
        let distinct: BTreeSet<&String> = ids.iter().collect();
        if distinct.len() < 2 || distinct.len() != ids.len() {
            return Err(Refusal::Invalid(
                "combining takes two or more different proposals".to_owned(),
            ));
        }
        let mut scopes = BTreeSet::new();
        let mut targets = BTreeSet::new();
        for id in ids {
            let p = self.proposal(id)?;
            if matches!(p.state, State::Accepted | State::SetAside) {
                return Err(Refusal::Invalid(format!(
                    "{} is {} and is not combined",
                    p.title,
                    p.state.key()
                )));
            }
            scopes.insert(p.scope.key());
            targets.insert(p.target.clone());
        }
        let scope = match scopes.into_iter().collect::<Vec<_>>().as_slice() {
            [one] => Scope::of(one).unwrap_or(Scope::Plan),
            _ => {
                return Err(Refusal::Invalid(
                    "proposals of different scopes are not combined into one".to_owned(),
                ))
            }
        };
        let target = if targets.len() == 1 {
            targets.into_iter().next().flatten()
        } else {
            None
        };
        let mut joined = Self::new_proposal(made, title, text, scope, target);
        joined.position = self.next_position();
        for p in &mut self.proposals {
            if ids.contains(&p.id) {
                p.state = State::SetAside;
                p.combined_into = Some(joined.id.clone());
            }
        }
        self.proposals.push(joined);
        Ok(())
    }

    /// Record that the latest revision of `id` was sent to `to` at `stage`; each of them is
    /// waited for. The board revision goes up by one.
    ///
    /// # Errors
    /// No such proposal, nobody to send it to, or a proposal set aside or already in the plan
    /// sent to any stage but verify.
    pub fn route(
        &mut self,
        id: &str,
        stage: Stage,
        to: &[String],
        mode: Mode,
        at: &str,
    ) -> Result<u64, Refusal> {
        let place = self.find(id)?;
        let p = &mut self.proposals[place];
        if to.is_empty() {
            return Err(Refusal::Invalid(
                "name the participants it goes to".to_owned(),
            ));
        }
        let open = matches!(p.state, State::Open | State::Later);
        if !open && stage != Stage::Verify {
            return Err(Refusal::Invalid(format!(
                "{} is {}; only a verify goes to the participants now",
                p.title,
                p.state.key()
            )));
        }
        let revision = p.latest().map_or(0, |r| r.number);
        p.stage = Some(stage);
        if p.state == State::Later {
            p.now(State::Open);
        }
        p.routes.push(Route {
            stage,
            to: to.to_vec(),
            mode,
            revision,
            waiting: to.to_vec(),
            at: at.to_owned(),
        });
        self.revision += 1;
        Ok(revision)
    }

    /// Keep a participant's answer on the route it was sent on: it is no longer waited for,
    /// unless the route's exchange is still to come.
    /// Answers do not move the board's revision, so they never make a person's change stale.
    pub fn answered(&mut self, id: &str, route: usize, participant: &str, text: &str, at: &str) {
        let Some(p) = self.proposals.iter_mut().find(|p| p.id == id) else {
            return;
        };
        let Some(r) = p.routes.get_mut(route) else {
            return;
        };
        // Together, each answers again in the exchange: it is waited for until the route ends.
        if r.mode != Mode::Together {
            r.waiting.retain(|w| w != participant);
        }
        p.responses.push(Response {
            participant: participant.to_owned(),
            stage: r.stage,
            revision: r.revision,
            text: text.to_owned(),
            agrees: stance(text),
            at: at.to_owned(),
        });
    }

    /// The route ended: nobody on it is waited for any more.
    pub fn route_ended(&mut self, id: &str, route: usize) {
        if let Some(r) = self
            .proposals
            .iter_mut()
            .find(|p| p.id == id)
            .and_then(|p| p.routes.get_mut(route))
        {
            r.waiting.clear();
        }
    }

    /// No route waits after a restart: rounds do not outlive the app.
    pub fn reopened(&mut self) {
        for r in self.proposals.iter_mut().flat_map(|p| p.routes.iter_mut()) {
            r.waiting.clear();
        }
    }

    /// The accepted proposal `id` is in the plan at `plan_revision`, an idea as the item `item`.
    /// The board revision goes up by one.
    ///
    /// # Errors
    /// No such proposal.
    pub fn accepted(
        &mut self,
        id: &str,
        plan_revision: &str,
        item: Option<String>,
    ) -> Result<(), Refusal> {
        let at = self.find(id)?;
        let p = &mut self.proposals[at];
        p.now(State::Accepted);
        p.accepted_revision = Some(plan_revision.to_owned());
        p.item = item;
        self.revision += 1;
        Ok(())
    }

    /// The plan was changed from the board without a proposal: an item moved. The board revision
    /// goes up by one.
    pub fn plan_moved(&mut self) {
        self.revision += 1;
    }

    /// Approve the plan's revision `revision`, whose text is `text`, for launch. The board revision
    /// goes up by one.
    pub fn approve(&mut self, revision: &str, text: &str, by: &str, at: &str) {
        self.approved = Some(Approval {
            revision: revision.to_owned(),
            by: by.to_owned(),
            at: at.to_owned(),
            text: text.to_owned(),
        });
        self.revision += 1;
    }

    /// The shift the approved revision already started as, when it did: a second dispatch of the
    /// same approval answers it, never a second start.
    #[must_use]
    pub fn started_shift(&self) -> Option<&str> {
        let approved = self.approved.as_ref()?;
        self.dispatched
            .as_ref()
            .filter(|d| d.revision == approved.revision)
            .and_then(|d| d.shift.as_deref())
    }

    /// Record how the dispatch of `revision` went. The board revision goes up by one.
    pub fn dispatch(&mut self, revision: &str, shift: Result<String, String>, at: &str) {
        let (shift, failure) = match shift {
            Ok(r) => (Some(r), None),
            Err(why) => (None, Some(why)),
        };
        self.dispatched = Some(Dispatch {
            revision: revision.to_owned(),
            shift,
            failure,
            at: at.to_owned(),
        });
        self.revision += 1;
    }
}

fn stage_keys(stages: &[Stage]) -> Vec<&'static str> {
    stages.iter().map(|s| s.key()).collect()
}

impl Proposal {
    /// As the board's record keeps it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id, "title": self.title, "scope": self.scope.key(), "target": self.target,
            "state": self.state.key(), "stage": self.stage.map(Stage::key), "by": self.by,
            "revisions": self.revisions.iter().map(|r| json!({
                "number": r.number, "text": r.text, "by": r.by, "planRevision": r.plan_revision, "at": r.at,
            })).collect::<Vec<_>>(),
            "responses": self.responses.iter().map(|r| json!({
                "participant": r.participant, "stage": r.stage.key(), "revision": r.revision,
                "text": r.text, "agrees": r.agrees, "at": r.at,
            })).collect::<Vec<_>>(),
            "routes": self.routes.iter().map(|r| json!({
                "stage": r.stage.key(), "to": r.to, "mode": r.mode.key(), "revision": r.revision,
                "waiting": r.waiting, "at": r.at,
            })).collect::<Vec<_>>(),
            "workflow": self.workflow.as_deref().map(stage_keys),
            "position": self.position,
            "acceptedRevision": self.accepted_revision,
            "itemId": self.item,
            "combinedInto": self.combined_into,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let list = |k: &str| v.get(k).and_then(Value::as_array);
        let names = |v: &Value| -> Option<Vec<String>> {
            v.as_array()?
                .iter()
                .map(|n| n.as_str().map(str::to_owned))
                .collect()
        };
        let state = State::of(&s("state")?)?;
        Some(Self {
            id: s("id")?,
            title: s("title")?,
            scope: Scope::of(&s("scope")?)?,
            target: s("target"),
            state,
            stage: s("stage").as_deref().and_then(Stage::of),
            by: s("by")?,
            revisions: list("revisions")?
                .iter()
                .map(|r| {
                    let t = |k: &str| r.get(k).and_then(Value::as_str).map(str::to_owned);
                    Some(Revision {
                        number: r.get("number")?.as_u64()?,
                        text: t("text")?,
                        by: t("by")?,
                        plan_revision: t("planRevision"),
                        at: t("at")?,
                    })
                })
                .collect::<Option<Vec<_>>>()?,
            responses: list("responses")?
                .iter()
                .map(|r| {
                    let t = |k: &str| r.get(k).and_then(Value::as_str).map(str::to_owned);
                    Some(Response {
                        participant: t("participant")?,
                        stage: Stage::of(&t("stage")?)?,
                        revision: r.get("revision")?.as_u64()?,
                        text: t("text")?,
                        agrees: r.get("agrees").and_then(Value::as_bool),
                        at: t("at")?,
                    })
                })
                .collect::<Option<Vec<_>>>()?,
            routes: list("routes")?
                .iter()
                .map(|r| {
                    let t = |k: &str| r.get(k).and_then(Value::as_str).map(str::to_owned);
                    Some(Route {
                        stage: Stage::of(&t("stage")?)?,
                        to: names(r.get("to")?)?,
                        mode: Mode::of(&t("mode")?)?,
                        revision: r.get("revision")?.as_u64()?,
                        waiting: names(r.get("waiting")?)?,
                        at: t("at")?,
                    })
                })
                .collect::<Option<Vec<_>>>()?,
            workflow: match v.get("workflow") {
                None | Some(Value::Null) => None,
                Some(w) => Some(stages_of(w)?),
            },
            position: usize::try_from(v.get("position")?.as_u64()?).ok()?,
            accepted_revision: s("acceptedRevision"),
            item: s("itemId"),
            // Only one set aside is part of another.
            combined_into: s("combinedInto").filter(|_| state == State::SetAside),
        })
    }
}

impl Board {
    /// As the app's store keeps it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "revision": self.revision,
            "workflow": stage_keys(&self.workflow),
            "proposals": self.proposals.iter().map(Proposal::to_json).collect::<Vec<_>>(),
            "approved": self.approved.as_ref().map(|a| json!({
                "revision": a.revision, "by": a.by, "at": a.at, "text": a.text,
            })),
            "dispatched": self.dispatched.as_ref().map(|d| json!({
                "revision": d.revision, "shift": d.shift, "failure": d.failure, "at": d.at,
            })),
        })
    }

    /// A board as the store kept it.
    ///
    /// # Errors
    /// The record is not a board's.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let read = || -> Option<Self> {
            Some(Self {
                revision: v.get("revision")?.as_u64()?,
                workflow: stages_of(v.get("workflow")?)?,
                proposals: v
                    .get("proposals")?
                    .as_array()?
                    .iter()
                    .map(Proposal::from_json)
                    .collect::<Option<Vec<_>>>()?,
                approved: match v.get("approved") {
                    None | Some(Value::Null) => None,
                    Some(a) => {
                        let t = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_owned);
                        Some(Approval {
                            revision: t("revision")?,
                            by: t("by")?,
                            at: t("at")?,
                            text: t("text")?,
                        })
                    }
                },
                dispatched: match v.get("dispatched") {
                    None | Some(Value::Null) => None,
                    Some(d) => {
                        let t = |k: &str| d.get(k).and_then(Value::as_str).map(str::to_owned);
                        Some(Dispatch {
                            revision: t("revision")?,
                            // A board kept by an earlier app names the field `run`.
                            shift: t("shift").or_else(|| t("run")),
                            failure: t("failure"),
                            at: t("at")?,
                        })
                    }
                },
            })
        };
        read().ok_or_else(|| "the record is not a proposal board".to_owned())
    }

    /// The board as the contract's `BoardDetail` shows it, against the plan's text now (`None`
    /// once the plan is gone, after a start took it): each proposal with whether its answers
    /// disagree and, once accepted, what of it the saved plan no longer holds; and the sequence
    /// preview of the plan's open items. The approved plan's own text stays in the record.
    #[must_use]
    pub fn detail_json(&self, plan: Option<&str>, markers: &Markers) -> Value {
        let mut ordered: Vec<&Proposal> = self.proposals.iter().collect();
        ordered.sort_by_key(|p| p.position);
        let proposals: Vec<Value> = ordered
            .into_iter()
            .map(|p| {
                let mut v = p.to_json();
                v["disagreement"] = json!(p.disagreement());
                v["saved"] = match (p.state, plan) {
                    (State::Accepted, Some(text)) => {
                        let missing = missing_from(text, p, markers);
                        json!({ "holds": missing.is_empty(), "missing": missing })
                    }
                    _ => Value::Null,
                };
                v
            })
            .collect();
        let seq = plan.map_or_default(sequence);
        json!({
            "revision": self.revision,
            "workflow": stage_keys(&self.workflow),
            "proposals": proposals,
            "sequence": {
                "order": seq.order.iter().map(|s| json!({ "itemId": s.item, "number": s.number, "title": s.title, "after": s.after })).collect::<Vec<_>>(),
                "cycles": seq.cycles,
                "unmet": seq.unmet.iter().map(|u| json!({ "item": u.item, "waitsFor": u.waits_for, "later": u.later })).collect::<Vec<_>>(),
            },
            "approved": self.approved.as_ref().map(|a| json!({ "revision": a.revision, "by": a.by, "at": a.at })),
            "dispatched": self.dispatched.as_ref().map(|d| json!({
                "revision": d.revision, "shift": d.shift, "failure": d.failure, "at": d.at,
            })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "# Punch List — night\n\n## Shift contract\n\n- Work.\n\n## Items\n\n- [ ] **1. Keep the heading.** <!-- id: aa11 -->\n  - Verify: the heading stays.\n- [ ] **2. Export it.** <!-- id: bb22 -->\n  - After item 1.\n";

    fn markers() -> Markers {
        Markers {
            find: "<<<<<<< find".into(),
            replace: "=======".into(),
            end: ">>>>>>> replace".into(),
        }
    }

    /// The proposed order: each item by its id, with the numbers of those it waits for.
    fn order_of(s: &Sequence) -> Vec<(&str, Vec<u64>)> {
        s.order
            .iter()
            .map(|o| (o.item.as_str(), o.after.clone()))
            .collect()
    }

    fn unmet_of(s: &Sequence) -> Vec<(u64, u64, bool)> {
        s.unmet
            .iter()
            .map(|u| (u.item, u.waits_for, u.later))
            .collect()
    }

    fn made(id: &str) -> Made {
        Made {
            by: "owner".into(),
            at: "2026-12-13T10:00:00.000Z".into(),
            plan_revision: Some("r1".into()),
            new_id: id.into(),
        }
    }

    fn add(board: &mut Board, id: &str, scope: Scope, text: &str) {
        board
            .apply(
                &Change::Add {
                    title: format!("Proposal {id}"),
                    text: text.into(),
                    scope,
                    target: None,
                },
                &made(id),
            )
            .expect("added");
    }

    #[test]
    fn a_change_reads_from_the_contracts_shape_and_names_what_is_wrong() {
        let r =
            Request::from_json(&json!({ "op": "move", "id": "p1", "to": 2, "boardRevision": 4 }))
                .expect("a move");
        assert_eq!(r.board_revision, 4);
        assert_eq!(
            r.change,
            Change::Move {
                id: "p1".into(),
                to: 2
            }
        );
        let wrong = Request::from_json(
            &json!({ "op": "route", "id": "p1", "stage": "vote", "to": ["a"], "mode": "together", "boardRevision": 0 }),
        );
        assert!(wrong.unwrap_err().contains("stage"));
        assert!(Request::from_json(
            &json!({ "op": "add", "title": "x", "text": "y", "scope": "idea" })
        )
        .unwrap_err()
        .contains("boardRevision"));
    }

    #[test]
    fn a_proposal_about_a_section_names_a_part_the_plan_has() {
        let about = |scope: Scope, target: Option<&str>| {
            Change::Add {
                title: "Care".into(),
                text: "x".into(),
                scope,
                target: target.map(str::to_owned),
            }
            .on_plan(PLAN)
            .map(|change| {
                let Change::Add { target, .. } = change else {
                    panic!("a proposal is still added")
                };
                target
            })
        };
        for (named, part) in [
            ("Shift contract", "Shift contract"),
            ("## shift contract", "Shift contract"),
            ("bb22", "bb22"),
            ("2", "bb22"),
        ] {
            assert_eq!(
                about(Scope::Section, Some(named)),
                Ok(Some(part.to_owned())),
                "{named}"
            );
        }
        assert_eq!(about(Scope::Idea, None), Ok(None));
        for (scope, wrong) in [
            (Scope::Section, Some("Shift contrat")),
            (Scope::Section, None),
            (Scope::Idea, Some("cc33")),
        ] {
            let why = about(scope, wrong).expect_err("the plan has no such part");
            assert!(
                why.contains("Shift contract") && why.contains("aa11 (1. Keep the heading.)"),
                "the refusal lists what the plan has: {why}"
            );
        }
    }

    #[test]
    fn moving_changes_only_positions_and_every_proposal_stays_once() {
        let mut board = Board::default();
        for id in ["a", "b", "c"] {
            add(&mut board, id, Scope::Idea, "x");
        }
        let before: Vec<Proposal> = board.proposals.clone();
        board
            .apply(
                &Change::Move {
                    id: "c".into(),
                    to: 0,
                },
                &made("unused"),
            )
            .expect("moved");
        let order = |b: &Board| {
            let mut all: Vec<&Proposal> = b.proposals.iter().collect();
            all.sort_by_key(|p| p.position);
            all.iter().map(|p| p.id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(order(&board), ["c", "a", "b"]);
        assert_eq!(board.proposals.len(), 3);
        for (was, now) in before.iter().zip(&board.proposals) {
            let mut now = now.clone();
            now.position = was.position;
            assert_eq!(&now, was, "only the place moved");
        }
        assert_eq!(board.revision, 4);
    }

    #[test]
    fn a_stale_revision_is_refused_and_combining_sets_the_originals_aside_pointing_at_the_new_one()
    {
        let mut board = Board::default();
        add(&mut board, "a", Scope::Idea, "one");
        add(&mut board, "b", Scope::Idea, "two");
        assert_eq!(board.current(1), Err(Refusal::Stale));
        board
            .apply(
                &Change::Combine {
                    ids: vec!["a".into(), "b".into()],
                    title: "Both".into(),
                    text: "one and two".into(),
                },
                &made("c"),
            )
            .expect("combined");
        assert_eq!(board.proposals.len(), 3);
        for id in ["a", "b"] {
            let p = board.proposal(id).unwrap();
            assert_eq!(
                (p.state, p.combined_into.as_deref()),
                (State::SetAside, Some("c"))
            );
        }
        assert_eq!(board.proposal("c").unwrap().state, State::Open);
        let again = board.apply(
            &Change::Combine {
                ids: vec!["a".into(), "c".into()],
                title: "x".into(),
                text: "x".into(),
            },
            &made("d"),
        );
        assert!(
            matches!(again, Err(Refusal::Invalid(_))),
            "a set-aside proposal is combined once"
        );
    }

    #[test]
    fn an_idea_becomes_one_item_with_a_fresh_id_and_the_others_keep_theirs() {
        let mut board = Board::default();
        add(
            &mut board,
            "a",
            Scope::Idea,
            "Write the guide.\nVerify: it reads.",
        );
        let p = board.proposal("a").unwrap().clone();
        let next = into_plan(PLAN, &p, "cc33", &markers()).expect("written");
        assert_eq!(crate::punch::item_ids(&next), ["aa11", "bb22", "cc33"]);
        assert!(next.contains("- [ ] **3. Proposal a.** <!-- id: cc33 -->\n  - Write the guide.\n  - Verify: it reads.\n"));
        assert!(next.starts_with(PLAN.trim_end_matches('\n')));
        board.accepted("a", "r2", Some("cc33".into())).unwrap();
        assert_eq!(
            missing_from(&next, board.proposal("a").unwrap(), &markers()),
            [] as [String; 0]
        );
        assert_eq!(
            missing_from(PLAN, board.proposal("a").unwrap(), &markers()),
            ["Proposal a"]
        );
    }

    #[test]
    fn a_section_proposal_is_its_blocks_and_the_saved_plan_is_checked_against_them() {
        let text = "Tighten the first item.\n<<<<<<< find\n  - Verify: the heading stays.\n=======\n  - Verify: the heading stays in the PDF too.\n>>>>>>> replace\n";
        let mut board = Board::default();
        add(&mut board, "s", Scope::Section, text);
        let p = board.proposal("s").unwrap().clone();
        let next = into_plan(PLAN, &p, "zz99", &markers()).expect("written");
        assert!(next.contains("in the PDF too"));
        assert_eq!(crate::punch::item_ids(&next), ["aa11", "bb22"]);
        assert_eq!(missing_from(&next, &p, &markers()), [] as [String; 0]);
        assert_eq!(
            missing_from(PLAN, &p, &markers()),
            ["- Verify: the heading stays in the PDF too."]
        );
        let none = Proposal {
            revisions: vec![Revision {
                text: "just words".into(),
                ..p.revisions[0].clone()
            }],
            ..p
        };
        assert!(into_plan(PLAN, &none, "zz99", &markers())
            .unwrap_err()
            .contains("blocks"));
    }

    #[test]
    fn the_sequence_honours_after_lines_and_names_cycles_and_unmet_ones_without_rewriting() {
        let plan = "# Punch List — n\n\n## Items\n\n- [ ] **1. A.** <!-- id: a111 -->\n  - After item 3.\n- [ ] **2. B.** <!-- id: b222 -->\n- [ ] **3. C.** <!-- id: c333 -->\n- [x] **4. D.** <!-- id: d444 -->\n- [ ] **5. E.** <!-- id: e555 -->\n  - After items 6 and 7.\n- [ ] **6. F.** <!-- id: f666 -->\n  - After item 5.\n- [ ] **7. G.** <!-- id: g777 -->\n  - After items 4 and 9.\n";
        let s = sequence(plan);
        // Item 7 also names item 4, which is done and holds nobody up.
        assert_eq!(
            order_of(&s),
            [
                ("b222", vec![]),
                ("c333", vec![]),
                ("a111", vec![3]),
                ("g777", vec![]),
                ("e555", vec![6, 7]),
                ("f666", vec![5]),
            ]
        );
        assert_eq!(s.cycles, [vec![5, 6]]);
        assert_eq!(
            unmet_of(&s),
            [(1, 3, true), (5, 6, true), (5, 7, true), (7, 9, false)]
        );
    }

    #[test]
    fn moving_an_item_moves_its_whole_block_keeps_every_line_and_flags_what_it_now_breaks() {
        let plan = "# Punch List — n\n\n## Items\n\n- [ ] **1. Fetch.** <!-- id: f111 -->\n  - Worker: codex\n\n- [ ] **2. Build.** <!-- id: b222 -->\n  - After item 1.\n\n- [x] **3. Done.** <!-- id: d333 -->\n\n- [ ] **4. Ship.** <!-- id: s444 -->\n  - After item 2.\n\n## Notes\n\nkept\n";
        assert_eq!(sequence(plan).unmet, []);
        let moved = move_item(plan, "b222", 0).expect("moved");
        assert_eq!(moved, "# Punch List — n\n\n## Items\n\n- [ ] **2. Build.** <!-- id: b222 -->\n  - After item 1.\n\n- [ ] **1. Fetch.** <!-- id: f111 -->\n  - Worker: codex\n\n- [x] **3. Done.** <!-- id: d333 -->\n\n- [ ] **4. Ship.** <!-- id: s444 -->\n  - After item 2.\n\n## Notes\n\nkept\n");
        let s = sequence(&moved);
        assert_eq!(unmet_of(&s), [(2, 1, true)]);
        assert_eq!(
            order_of(&s),
            [("f111", vec![]), ("b222", vec![1]), ("s444", vec![2])]
        );
        let last = move_item(plan, "f111", 2).expect("moved last");
        assert_eq!(
            crate::punch::item_ids(&last),
            ["b222", "s444", "d333", "f111"],
            "the closed item keeps its place"
        );
        assert!(move_item(plan, "d333", 0)
            .unwrap_err()
            .contains("no open item"));
        assert!(move_item(plan, "b222", 3)
            .unwrap_err()
            .contains("past them"));
    }

    #[test]
    fn an_item_called_by_its_place_is_still_waited_for_once_it_moves() {
        let plan = "# Punch List — n\n\n## Items\n\n- [ ] **Fetch.** <!-- id: f111 -->\n\n- [ ] **Build.** <!-- id: b222 -->\n\n- [ ] **Unnamed.**\n\n- [ ] **Also unnamed.**\n\n- [ ] **Ship.** <!-- id: s333 -->\n  - After items 1 and 2.\n";
        let moved = move_item(plan, "b222", 3).expect("moved");
        assert_eq!(moved, "# Punch List — n\n\n## Items\n\n- [ ] **Fetch.** <!-- id: f111 -->\n\n- [ ] **Unnamed.**\n\n- [ ] **Also unnamed.**\n\n- [ ] **Build.** <!-- id: b222 -->\n\n- [ ] **Ship.** <!-- id: s333 -->\n  - After items 1 and 4.\n");
    }

    #[test]
    fn an_item_without_an_id_is_moved_and_named_by_its_place() {
        let plan = "# Punch List — n\n\n## Items\n\n- [ ] **Fetch.**\n\n- [ ] **Build.** <!-- id: b222 -->\n";
        assert_eq!(
            move_item(plan, "1", 1).expect("moved"),
            "# Punch List — n\n\n## Items\n\n- [ ] **Build.** <!-- id: b222 -->\n\n- [ ] **Fetch.**\n"
        );
        let after = plan.replace("Fetch", "Fetch twice");
        let got: Vec<(ChangeKind, Option<String>)> = changes(plan, &after)
            .into_iter()
            .map(|c| (c.kind, c.item))
            .collect();
        assert_eq!(got, [(ChangeKind::Edited, Some("1".into()))]);
    }

    #[test]
    fn an_idea_joins_a_plan_whose_titles_carry_no_numbers_without_one() {
        let plan = "# Punch List — n\n\n## Items\n\n- [ ] **Fetch.** <!-- id: f111 -->\n  - Verify: it is there.\n";
        let mut board = Board::default();
        add(&mut board, "a", Scope::Idea, "Write the guide.");
        let next = into_plan(plan, board.proposal("a").unwrap(), "cc33", &markers());
        assert_eq!(
            next.expect("written"),
            format!("{plan}\n- [ ] **Proposal a.** <!-- id: cc33 -->\n  - Write the guide.\n")
        );
    }

    #[test]
    fn a_combined_proposal_opened_again_stands_for_itself() {
        let mut board = Board::default();
        add(&mut board, "a", Scope::Idea, "one");
        add(&mut board, "b", Scope::Idea, "two");
        let ids = ["a".to_owned(), "b".to_owned()];
        board
            .combine(&ids, "Both", "one and two", &made("c"))
            .expect("combined");
        assert_eq!(
            board.proposal("a").unwrap().combined_into.as_deref(),
            Some("c")
        );
        board.set_state("a", State::Open).expect("opened again");
        assert_eq!(board.proposal("a").unwrap().combined_into, None);
        assert_eq!(
            board.proposal("b").unwrap().combined_into.as_deref(),
            Some("c")
        );
        // Kept open while still marked, it reads as standing for itself.
        let mut kept = board.to_json();
        kept["proposals"][1]["state"] = json!("open");
        let read = Board::from_json(&kept).expect("it reads");
        assert_eq!(read.proposal("b").unwrap().combined_into, None);
        board.revise("b", "two again", &made("b")).expect("revised");
        assert_eq!(board.proposal("b").unwrap().combined_into, None);
    }

    #[test]
    fn changes_name_the_items_added_removed_and_edited() {
        let after = PLAN
            .replace(
                "  - Verify: the heading stays.\n",
                "  - Verify: the heading stays bold.\n",
            )
            .replace(
                "- [ ] **2. Export it.** <!-- id: bb22 -->\n  - After item 1.\n",
                "- [ ] **2. Print it.** <!-- id: cc33 -->\n",
            );
        let got: Vec<(ChangeKind, Option<String>)> = changes(PLAN, &after)
            .into_iter()
            .map(|c| (c.kind, c.item))
            .collect();
        assert_eq!(
            got,
            [
                (ChangeKind::Edited, Some("aa11".into())),
                (ChangeKind::Added, Some("cc33".into())),
                (ChangeKind::Removed, Some("bb22".into())),
            ]
        );
        assert_eq!(changes(PLAN, PLAN), []);
    }

    #[test]
    fn answers_keep_dissent_and_disagreement_is_on_the_latest_revision() {
        let mut board = Board::default();
        add(&mut board, "a", Scope::Idea, "x");
        board
            .route(
                "a",
                Stage::Review,
                &["p1".into(), "p2".into()],
                Mode::Independent,
                "t",
            )
            .unwrap();
        board.answered("a", 0, "p1", "Fine.\nHolds: yes", "t");
        board.answered("a", 0, "p2", "Wrong.\nHolds: no", "t");
        let p = board.proposal("a").unwrap();
        assert!(p.disagreement());
        assert_eq!(p.routes[0].waiting, [] as [String; 0]);
        assert_eq!(
            p.responses.iter().map(|r| r.agrees).collect::<Vec<_>>(),
            [Some(true), Some(false)]
        );
        board
            .apply(
                &Change::Revise {
                    id: "a".into(),
                    text: "y".into(),
                },
                &made("unused"),
            )
            .unwrap();
        let p = board.proposal("a").unwrap();
        assert!(!p.disagreement(), "the new revision has no answers yet");
        assert_eq!(p.responses.len(), 2, "the dissent stays");
    }

    #[test]
    fn a_board_reads_back_from_its_record_as_it_was() {
        let mut board = Board::default();
        add(&mut board, "a", Scope::Section, "x");
        board
            .route("a", Stage::Challenge, &["p".into()], Mode::Ordered, "t")
            .unwrap();
        board.answered("a", 0, "p", "No.\nHolds: no", "t");
        board
            .apply(
                &Change::Workflow {
                    id: Some("a".into()),
                    stages: Some(vec![Stage::Verify, Stage::Verify]),
                },
                &made("u"),
            )
            .unwrap();
        board.approve("r1", PLAN, "owner", "t");
        board.dispatch("r1", Err("no agent".into()), "t");
        assert_eq!(Board::from_json(&board.to_json()), Ok(board));
    }
}
