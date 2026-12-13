//! A plan's proposal board: ideas, section changes and whole-plan reviews wait on it apart from
//! the approved plan, each moved through the stages the person chooses. The board is never a
//! second punch list: a proposal becomes part of the plan only when it is accepted, through the
//! plan's own revision-checked write, and nothing here ever makes a second copy of a proposal or
//! of a plan item. Every change names the board revision it was made from; one made from an
//! older revision is refused, so the person sees the board as it stands.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{json, Map, Value};

use crate::council::Replace;
use crate::plan_records::{self, PlanItem};
use crate::punch::ItemState;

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
}

/// The approval of one plan revision for launch, with the plan as it was then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub revision: String,
    pub by: String,
    pub at: String,
    pub text: String,
}

/// The one start of an approved revision: its run, or why it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispatch {
    pub revision: String,
    pub run: Option<String>,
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
        model: Option<String>,
        effort: Option<String>,
        /// The representative a dispatch not clicked by the person is made for.
        representative: Option<String>,
    },
}

/// One change and the board revision it was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub change: Change,
    pub board_revision: u64,
}

fn refused(field: &str) -> String {
    format!("the change's {field} is missing or not one")
}

fn text_of(f: &Map<String, Value>, k: &str) -> Result<String, String> {
    f.get(k)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| refused(k))
}

fn optional_of(f: &Map<String, Value>, k: &str) -> Result<Option<String>, String> {
    match f.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.clone())),
        Some(_) => Err(refused(k)),
    }
}

fn texts_of(f: &Map<String, Value>, k: &str) -> Result<Vec<String>, String> {
    f.get(k)
        .and_then(Value::as_array)
        .and_then(|all| {
            all.iter()
                .map(|v| {
                    v.as_str()
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_owned)
                })
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| refused(k))
}

fn stages_of(v: &Value) -> Option<Vec<Stage>> {
    v.as_array()?
        .iter()
        .map(|s| s.as_str().and_then(Stage::of))
        .collect()
}

impl Request {
    /// A change as the contract shapes it.
    ///
    /// # Errors
    /// No such op, or a field it needs that is missing or not one, by its name.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let f = v.as_object().ok_or_else(|| refused("body"))?;
        let board_revision = f
            .get("boardRevision")
            .and_then(Value::as_u64)
            .ok_or_else(|| refused("boardRevision"))?;
        let id = || text_of(f, "id");
        let change = match f.get("op").and_then(Value::as_str).unwrap_or("") {
            "add" => Change::Add {
                title: text_of(f, "title")?,
                text: text_of(f, "text")?,
                scope: f
                    .get("scope")
                    .and_then(Value::as_str)
                    .and_then(Scope::of)
                    .ok_or_else(|| refused("scope"))?,
                target: optional_of(f, "target")?,
            },
            "revise" => Change::Revise {
                id: id()?,
                text: text_of(f, "text")?,
            },
            "route" => Change::Route {
                id: id()?,
                stage: f
                    .get("stage")
                    .and_then(Value::as_str)
                    .and_then(Stage::of)
                    .ok_or_else(|| refused("stage"))?,
                to: texts_of(f, "to")?,
                mode: f
                    .get("mode")
                    .and_then(Value::as_str)
                    .and_then(Mode::of)
                    .ok_or_else(|| refused("mode"))?,
            },
            "state" => Change::State {
                id: id()?,
                state: f
                    .get("state")
                    .and_then(Value::as_str)
                    .and_then(State::of)
                    .ok_or_else(|| refused("state"))?,
            },
            "move" => Change::Move {
                id: id()?,
                to: f
                    .get("to")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| refused("to"))?,
            },
            "workflow" => Change::Workflow {
                id: optional_of(f, "id")?,
                stages: match f.get("stages") {
                    None | Some(Value::Null) => None,
                    Some(s) => Some(stages_of(s).ok_or_else(|| refused("stages"))?),
                },
            },
            "accept" => Change::Accept {
                id: id()?,
                plan_revision: text_of(f, "planRevision")?,
            },
            "moveItem" => Change::MoveItem {
                item: text_of(f, "itemId")?,
                to: f
                    .get("to")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| refused("to"))?,
                plan_revision: text_of(f, "planRevision")?,
            },
            "combine" => Change::Combine {
                ids: texts_of(f, "ids")?,
                title: text_of(f, "title")?,
                text: text_of(f, "text")?,
            },
            "approve" => Change::Approve {
                plan_revision: text_of(f, "planRevision")?,
            },
            "dispatch" => Change::Dispatch {
                plan_revision: text_of(f, "planRevision")?,
                host: text_of(f, "host")?,
                model: optional_of(f, "model")?,
                effort: optional_of(f, "effort")?,
                representative: optional_of(f, "representative")?,
            },
            _ => return Err(refused("op")),
        };
        Ok(Self {
            change,
            board_revision,
        })
    }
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
        if p.state != State::Open {
            p.state = State::Open;
        }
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
        p.state = state;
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
            p.state = State::Open;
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
        p.state = State::Accepted;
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

    /// The run the approved revision already started as, when it did: a second dispatch of the
    /// same approval answers it, never a second start.
    #[must_use]
    pub fn started_run(&self) -> Option<&str> {
        let approved = self.approved.as_ref()?;
        self.dispatched
            .as_ref()
            .filter(|d| d.revision == approved.revision)
            .and_then(|d| d.run.as_deref())
    }

    /// Record how the dispatch of `revision` went. The board revision goes up by one.
    pub fn dispatch(&mut self, revision: &str, run: Result<String, String>, at: &str) {
        let (run, failure) = match run {
            Ok(r) => (Some(r), None),
            Err(why) => (None, Some(why)),
        };
        self.dispatched = Some(Dispatch {
            revision: revision.to_owned(),
            run,
            failure,
            at: at.to_owned(),
        });
        self.revision += 1;
    }
}

/// The closing line an answer ends with to say whether the proposal holds as it stands.
pub const STANCE_LINE: &str = "Holds:";

/// Whether an answer holds the proposal, from its closing line: `Holds: yes` or `Holds: no`.
#[must_use]
pub fn stance(answer: &str) -> Option<bool> {
    let last = answer.lines().rev().find(|l| !l.trim().is_empty())?;
    let said = last
        .trim()
        .trim_matches(['`', '*'])
        .strip_prefix(STANCE_LINE)?
        .trim()
        .trim_matches(['`', '.', '*'])
        .to_ascii_lowercase();
    match said.as_str() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// What participants are asked at one stage about one revision of a proposal.
#[must_use]
pub fn ask(stage: Stage, p: &Proposal, plan_revision: Option<&str>, independent: bool) -> String {
    let what = match stage {
        Stage::Propose => "Propose how this should go into the plan: what to add, change or leave out, with evidence from the repository.",
        Stage::Review => "Review this proposal against the plan and the repository: what holds, and what is wrong or missing.",
        Stage::Challenge => "Challenge this proposal: find what is wrong, missing, contradictory or unproven in it, with evidence from the repository.",
        Stage::Revise => "Revise this proposal: give the whole revised text, then say what you changed and why.",
        Stage::Approve => "Say whether this proposal should go into the plan as it stands, and why.",
        Stage::Verify => "Verify the saved plan against this proposal: read the plan, and say what was put in, what was missed and what contradicts it.",
        Stage::Sequence => "Propose the order the plan's open items should run in, the reason for each place, and the items that can run in parallel.",
        Stage::Dispatch => "Say whether the plan is ready to start as it stands, and what would stop it.",
    };
    let mut out = String::from(what);
    if p.scope == Scope::Plan {
        out.push_str(" Weigh the whole plan against the owner's goals: missing work, contradictions, arbitrary restrictions, architecture, dependencies, work that can run in parallel, and evidence.");
    }
    if independent {
        out.push_str(
            " Give your own answer: you will see the others' after everyone has answered.",
        );
    }
    let latest = p.latest();
    put!(
        out,
        "\n\nProposal \"{}\" ({}{}), revision {}",
        p.title,
        p.scope.key(),
        p.target
            .as_deref()
            .map_or_else(String::new, |t| format!(" on {t}")),
        latest.map_or(0, |r| r.number)
    );
    if let Some(rev) = plan_revision {
        put!(out, ", with the plan at revision {rev}");
    }
    put!(
        out,
        ":\n\n{}\n\nEnd with one line: `{STANCE_LINE} yes` if it holds as it stands, or `{STANCE_LINE} no`.",
        latest.map_or("", |r| r.text.trim())
    );
    out
}

/// The lines that mark one find and replace block in a section or plan proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Markers {
    pub find: String,
    pub replace: String,
    pub end: String,
}

/// The find and replace blocks a section or plan proposal's text holds, in order; text outside
/// them is the proposal's own explanation.
///
/// # Errors
/// No block, or one that is not closed.
pub fn edits_of(text: &str, markers: &Markers) -> Result<Vec<Replace>, String> {
    enum In {
        Out,
        Find(Vec<String>),
        Replace(Vec<String>, Vec<String>),
    }
    let mut out = Vec::new();
    let mut at = In::Out;
    for line in text.lines() {
        let mark = line.trim_end();
        at = match at {
            In::Out if mark == markers.find => In::Find(Vec::new()),
            In::Out => In::Out,
            In::Find(find) if mark == markers.replace => In::Replace(find, Vec::new()),
            In::Find(mut find) => {
                find.push(line.to_owned());
                In::Find(find)
            }
            In::Replace(find, with) if mark == markers.end => {
                out.push(Replace {
                    find: find.join("\n"),
                    replace: with.join("\n"),
                });
                In::Out
            }
            In::Replace(find, mut with) => {
                with.push(line.to_owned());
                In::Replace(find, with)
            }
        };
    }
    if !matches!(at, In::Out) {
        return Err(format!(
            "a block opened with {} is not closed with {}",
            markers.find, markers.end
        ));
    }
    if out.is_empty() {
        return Err(format!(
            "a section or plan proposal holds its changes as blocks: {}, the text to find, {}, what it becomes, {}",
            markers.find, markers.replace, markers.end
        ));
    }
    Ok(out)
}

/// The item block an accepted idea becomes: its title as an item line carrying `id`, numbered
/// after the plan's `count` items, and its text under it. A text that is an item block already
/// keeps its own line and gets the id when it has none.
#[must_use]
pub fn idea_item(title: &str, text: &str, count: usize, id: &str) -> String {
    let text = text.trim_end();
    let first = text.lines().next().unwrap_or("");
    if crate::punch::box_state(first).is_some() {
        let mut out = String::new();
        for (i, line) in text.lines().enumerate() {
            if i == 0 && crate::punch::item_id(line).is_empty() {
                put!(out, "{} <!-- id: {id} -->\n", line.trim_end());
            } else {
                put!(out, "{line}\n");
            }
        }
        return out;
    }
    let title = title.trim();
    let stop = if title.ends_with(['.', '?', '!']) {
        ""
    } else {
        "."
    };
    let mut out = format!("- [ ] **{}. {title}{stop}** <!-- id: {id} -->\n", count + 1);
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let t = line.trim_start();
        if line.starts_with([' ', '\t']) || t.starts_with("- ") {
            put!(out, "  {}\n", line.trim_end());
        } else {
            put!(out, "  - {}\n", t.trim_end());
        }
    }
    out
}

/// The plan with the proposal's latest revision in it: an idea as a new item `id` at the end of
/// `## Items`, a section or plan proposal as its find and replace blocks made in order. Every item
/// already there keeps its line, its id and its fields.
///
/// # Errors
/// A proposal with no text, blocks that cannot be read, or one whose text is not in the plan
/// exactly once.
pub fn into_plan(plan: &str, p: &Proposal, id: &str, markers: &Markers) -> Result<String, String> {
    let text = p.latest().map_or("", |r| r.text.as_str());
    match p.scope {
        Scope::Idea => {
            let count = plan_records::plan("", plan, None).items.len();
            Ok(crate::plan::insert_items(
                plan,
                &idea_item(&p.title, text, count, id),
            ))
        }
        Scope::Section | Scope::Plan => {
            let edits = edits_of(text, markers)?;
            crate::council::apply_edits(plan, &edits)
        }
    }
}

/// What of an accepted proposal the plan no longer holds: for an idea, its item when the item is
/// gone; for a section or plan proposal, each replacement that is not in the plan. Empty when the
/// saved plan holds all of it.
#[must_use]
pub fn missing_from(plan: &str, p: &Proposal, markers: &Markers) -> Vec<String> {
    match p.scope {
        Scope::Idea => {
            let held = p
                .item
                .as_ref()
                .is_some_and(|id| crate::punch::item_ids(plan).contains(id));
            if held {
                Vec::new()
            } else {
                vec![p.title.clone()]
            }
        }
        Scope::Section | Scope::Plan => {
            let text = p.latest().map_or("", |r| r.text.as_str());
            edits_of(text, markers)
                .unwrap_or_default()
                .into_iter()
                .filter(|e| !e.replace.trim().is_empty() && !plan.contains(&e.replace))
                .map(|e| e.replace.lines().next().unwrap_or("").trim().to_owned())
                .collect()
        }
    }
}

/// How the plan changed between two of its texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Edited,
}

impl ChangeKind {
    pub const ALL: [Self; 3] = [Self::Added, Self::Removed, Self::Edited];

    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Edited => "edited",
        }
    }
}

/// One part of the plan that changed: an item by its id, or, with none, the part above its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanChange {
    pub kind: ChangeKind,
    pub item: Option<String>,
    pub title: String,
}

/// What the part above the items is called in a change.
pub const ABOVE_ITEMS: &str = "the plan above its items";

/// An item's key across two texts: its id, or its number while it has none.
fn item_key(i: &PlanItem) -> String {
    i.id.clone().unwrap_or_else(|| i.number.to_string())
}

fn item_text(i: &PlanItem) -> (String, &'static str, Vec<&str>) {
    let mut body: Vec<&str> = i.body.iter().map(String::as_str).collect();
    while body.last().is_some_and(|l| l.trim().is_empty()) {
        body.pop();
    }
    (i.title.clone(), i.state.as_str(), body)
}

/// The items added, removed and edited from `before` to `after`, and the part above the items
/// when it changed.
#[must_use]
pub fn changes(before: &str, after: &str) -> Vec<PlanChange> {
    let (was, now) = (
        plan_records::plan("", before, None),
        plan_records::plan("", after, None),
    );
    let mut out = Vec::new();
    if was.contract.trim() != now.contract.trim() {
        out.push(PlanChange {
            kind: ChangeKind::Edited,
            item: None,
            title: ABOVE_ITEMS.to_owned(),
        });
    }
    let by_key = |items: &[PlanItem]| -> BTreeMap<String, PlanItem> {
        items.iter().map(|i| (item_key(i), i.clone())).collect()
    };
    let (old, new) = (by_key(&was.items), by_key(&now.items));
    for i in &now.items {
        let key = item_key(i);
        let kind = match old.get(&key) {
            None => Some(ChangeKind::Added),
            Some(o) if item_text(o) != item_text(i) => Some(ChangeKind::Edited),
            Some(_) => None,
        };
        if let Some(kind) = kind {
            out.push(PlanChange {
                kind,
                item: i.id.clone(),
                title: i.title.clone(),
            });
        }
    }
    for i in was.items.iter().filter(|i| !new.contains_key(&item_key(i))) {
        out.push(PlanChange {
            kind: ChangeKind::Removed,
            item: i.id.clone(),
            title: i.title.clone(),
        });
    }
    out
}

/// The plan with the open item `id`'s whole block moved to place `to` among the open items, from
/// 0; every other item, closed ones included, keeps its place, and every line of every block,
/// ids, `After` lines, assignments and links, stays as written. The blank lines between items
/// stay where they were.
///
/// # Errors
/// No open item `id`, or a place past the open items.
pub fn move_item(plan: &str, id: &str, to: usize) -> Result<String, String> {
    let lines: Vec<&str> = plan.split_inclusive('\n').collect();
    let bare = |l: &str| l.trim_end_matches(['\n', '\r']).to_owned();
    let head = lines
        .iter()
        .position(|l| {
            bare(l)
                .strip_prefix("## Items")
                .is_some_and(|t| t.trim().is_empty())
        })
        .ok_or_else(|| "the plan has no ## Items section".to_owned())?;
    let end = lines[head + 1..]
        .iter()
        .position(|l| l.starts_with("## "))
        .map_or(lines.len(), |p| head + 1 + p);
    let starts: Vec<usize> = (head + 1..end)
        .filter(|&i| crate::punch::box_state(&bare(lines[i])).is_some())
        .collect();
    let Some(&first) = starts.first() else {
        return Err(format!("the plan has no item {id}"));
    };
    // Each block without its trailing blank lines, and the blank lines after it, which stay put.
    let mut blocks: Vec<(String, String)> = Vec::new();
    for (k, &from) in starts.iter().enumerate() {
        let until = starts.get(k + 1).copied().unwrap_or(end);
        let mut body = until;
        while body > from + 1 && lines[body - 1].trim().is_empty() {
            body -= 1;
        }
        blocks.push((lines[from..body].concat(), lines[body..until].concat()));
    }
    let open: Vec<usize> = blocks
        .iter()
        .enumerate()
        .filter(|(_, (b, _))| {
            crate::punch::box_state(&bare(b.lines().next().unwrap_or(""))) == Some(ItemState::Open)
        })
        .map(|(i, _)| i)
        .collect();
    let moving = open
        .iter()
        .copied()
        .find(|&i| crate::punch::item_id(blocks[i].0.lines().next().unwrap_or("")) == id)
        .ok_or_else(|| format!("the plan has no open item {id}"))?;
    if to >= open.len() {
        return Err(format!(
            "the plan has {} open items; place {to} is past them",
            open.len()
        ));
    }
    let mut order: Vec<usize> = open.iter().copied().filter(|&i| i != moving).collect();
    order.insert(to, moving);
    let mut out: String = lines[..first].concat();
    let mut next_open = order.into_iter();
    for (i, (block, gap)) in blocks.iter().enumerate() {
        let taken = if open.contains(&i) {
            next_open.next().map_or(block, |o| &blocks[o].0)
        } else {
            block
        };
        out.push_str(taken);
        if !taken.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(gap);
    }
    out.push_str(&lines[end..].concat());
    Ok(out)
}

/// One open item in the proposed order, and why it goes there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub item: String,
    pub title: String,
    pub reason: String,
}

/// A proposed order of the plan's open items, with the cycles and unmet dependencies found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sequence {
    pub order: Vec<Step>,
    pub cycles: Vec<Vec<String>>,
    /// Each item that names one the plan does not hold, and the number it names.
    pub unmet: Vec<(String, String)>,
}

/// `1`, `1 and 2`, `1, 2 and 3`.
fn joined(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn items_named(numbers: &[usize]) -> String {
    let words: Vec<String> = numbers.iter().map(usize::to_string).collect();
    if words.len() == 1 {
        format!("item {}", words[0])
    } else {
        format!("items {}", joined(&words))
    }
}

/// The reason given to an item that names no item to come after.
pub const NO_DEPENDENCY: &str = "no dependency: plan order";

/// The plan's open items in an order that honours each one's `After item N` line, plan order
/// otherwise; each with its reason. Items that wait on one another in a circle, and any that wait
/// on them, come last, and each circle is named; an item that names one the plan does not hold is
/// named too. The plan itself is never rewritten.
#[must_use]
pub fn sequence(plan: &str) -> Sequence {
    let items = plan_records::plan("", plan, None).items;
    let numbers: BTreeSet<usize> = items.iter().map(|i| i.number).collect();
    let open: BTreeMap<usize, &PlanItem> = items
        .iter()
        .filter(|i| i.state == ItemState::Open)
        .map(|i| (i.number, i))
        .collect();
    // An item is named by the number its title carries, so a moved item keeps its name; by its
    // place when its title carries none.
    let mut called: BTreeMap<u64, usize> = BTreeMap::new();
    for i in &items {
        if let Ok(n) = crate::punch::item_number(&i.title).parse::<u64>() {
            called.entry(n).or_insert(i.number);
        }
    }
    let resolve = |after: u64| {
        called.get(&after).copied().or_else(|| {
            usize::try_from(after)
                .ok()
                .filter(|a| numbers.contains(a) && !called.values().any(|c| c == a))
        })
    };
    // What each place is called in a reason: the number its title carries, or the place.
    let name: BTreeMap<usize, usize> = items
        .iter()
        .map(|i| {
            let n = crate::punch::item_number(&i.title)
                .parse()
                .unwrap_or(i.number);
            (i.number, n)
        })
        .collect();
    let called_as = |places: &[usize]| -> String {
        items_named(&places.iter().map(|p| name[p]).collect::<Vec<_>>())
    };
    let mut out = Sequence::default();
    // Each open item's named items that the plan holds, and of those the open ones it waits for.
    let mut named: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut waits: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (n, item) in &open {
        let held = held_after(item, *n, &open, &resolve, &mut out.unmet);
        waits.insert(
            *n,
            held.iter()
                .copied()
                .filter(|a| open.contains_key(a))
                .collect(),
        );
        named.insert(*n, held);
    }
    let mut placed: BTreeSet<usize> = BTreeSet::new();
    loop {
        let next = open
            .keys()
            .find(|n| !placed.contains(n) && waits[n].iter().all(|w| placed.contains(w)));
        let Some(&n) = next else { break };
        placed.insert(n);
        let reason = if named[&n].is_empty() {
            NO_DEPENDENCY.to_owned()
        } else {
            format!("after {}", called_as(&named[&n]))
        };
        out.order.push(Step {
            item: item_key(open[&n]),
            title: open[&n].title.clone(),
            reason,
        });
    }
    let left: Vec<usize> = open
        .keys()
        .copied()
        .filter(|n| !placed.contains(n))
        .collect();
    let found = circles(&left, &waits);
    for n in left {
        let reason = match found.iter().find(|c| c.contains(&n)) {
            Some(circle) => format!("in a cycle: {}", called_as(circle)),
            None => format!("waits on a cycle: after {}", called_as(&named[&n])),
        };
        out.order.push(Step {
            item: item_key(open[&n]),
            title: open[&n].title.clone(),
            reason,
        });
    }
    out.cycles = found
        .into_iter()
        .map(|c| c.iter().map(|n| item_key(open[n])).collect())
        .collect();
    out
}

/// The places an open item at place `n` names in its `After item N` lines, sorted and once each.
/// A name the plan does not hold, or an open item placed after this one, is unmet.
fn held_after(
    item: &PlanItem,
    n: usize,
    open: &BTreeMap<usize, &PlanItem>,
    resolve: &dyn Fn(u64) -> Option<usize>,
    unmet: &mut Vec<(String, String)>,
) -> Vec<usize> {
    let body: Vec<&str> = item.body.iter().map(String::as_str).collect();
    let mut held = Vec::new();
    for after in crate::item_order::in_body(&body) {
        match resolve(after) {
            // Written before an open item it comes after, the plan's own order breaks it.
            Some(a) if a > n && open.contains_key(&a) => {
                unmet.push((item_key(item), after.to_string()));
                held.push(a);
            }
            Some(a) => held.push(a),
            None => unmet.push((item_key(item), after.to_string())),
        }
    }
    held.sort_unstable();
    held.dedup();
    held
}

/// The circles among `left`: each set of items that wait on one another, by number, in plan
/// order, an item that waits on itself included.
fn circles(left: &[usize], waits: &BTreeMap<usize, BTreeSet<usize>>) -> Vec<Vec<usize>> {
    let reaches = |from: usize| -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<usize> = waits.get(&from).into_iter().flatten().copied().collect();
        while let Some(n) = stack.pop() {
            if seen.insert(n) {
                stack.extend(waits.get(&n).into_iter().flatten().copied());
            }
        }
        seen
    };
    let reach: BTreeMap<usize, BTreeSet<usize>> = left.iter().map(|&n| (n, reaches(n))).collect();
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut taken = BTreeSet::new();
    for &n in left {
        if taken.contains(&n) || !reach[&n].contains(&n) {
            continue;
        }
        let circle: Vec<usize> = left
            .iter()
            .copied()
            .filter(|m| reach[&n].contains(m) && reach[m].contains(&n))
            .collect();
        taken.extend(circle.iter().copied());
        out.push(circle);
    }
    out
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
        Some(Self {
            id: s("id")?,
            title: s("title")?,
            scope: Scope::of(&s("scope")?)?,
            target: s("target"),
            state: State::of(&s("state")?)?,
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
            combined_into: s("combinedInto"),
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
                "revision": d.revision, "run": d.run, "failure": d.failure, "at": d.at,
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
                            run: t("run"),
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
                "order": seq.order.iter().map(|s| json!({ "itemId": s.item, "title": s.title, "reason": s.reason })).collect::<Vec<_>>(),
                "cycles": seq.cycles,
                "unmet": seq.unmet.iter().map(|(i, m)| json!({ "itemId": i, "missing": m })).collect::<Vec<_>>(),
            },
            "approved": self.approved.as_ref().map(|a| json!({ "revision": a.revision, "by": a.by, "at": a.at })),
            "dispatched": self.dispatched.as_ref().map(|d| json!({
                "revision": d.revision, "run": d.run, "failure": d.failure, "at": d.at,
            })),
        })
    }
}

impl PlanChange {
    /// As the contract's `PlanChange` shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "kind": self.kind.key(), "itemId": self.item, "title": self.title })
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
        let order: Vec<(&str, &str)> = s
            .order
            .iter()
            .map(|o| (o.item.as_str(), o.reason.as_str()))
            .collect();
        assert_eq!(
            order,
            [
                ("b222", NO_DEPENDENCY),
                ("c333", NO_DEPENDENCY),
                ("a111", "after item 3"),
                ("g777", "after item 4"),
                ("e555", "in a cycle: items 5 and 6"),
                ("f666", "in a cycle: items 5 and 6"),
            ]
        );
        assert_eq!(s.cycles, [vec!["e555".to_owned(), "f666".to_owned()]]);
        // Each names an open item written after it, or one the plan does not hold.
        let unmet: Vec<(&str, &str)> = s
            .unmet
            .iter()
            .map(|(i, m)| (i.as_str(), m.as_str()))
            .collect();
        assert_eq!(
            unmet,
            [("a111", "3"), ("e555", "6"), ("e555", "7"), ("g777", "9")]
        );
    }

    #[test]
    fn moving_an_item_moves_its_whole_block_keeps_every_line_and_flags_what_it_now_breaks() {
        let plan = "# Punch List — n\n\n## Items\n\n- [ ] **1. Fetch.** <!-- id: f111 -->\n  - Worker: codex\n\n- [ ] **2. Build.** <!-- id: b222 -->\n  - After item 1.\n\n- [x] **3. Done.** <!-- id: d333 -->\n\n- [ ] **4. Ship.** <!-- id: s444 -->\n  - After item 2.\n\n## Notes\n\nkept\n";
        assert_eq!(sequence(plan).unmet, []);
        let moved = move_item(plan, "b222", 0).expect("moved");
        assert_eq!(moved, "# Punch List — n\n\n## Items\n\n- [ ] **2. Build.** <!-- id: b222 -->\n  - After item 1.\n\n- [ ] **1. Fetch.** <!-- id: f111 -->\n  - Worker: codex\n\n- [x] **3. Done.** <!-- id: d333 -->\n\n- [ ] **4. Ship.** <!-- id: s444 -->\n  - After item 2.\n\n## Notes\n\nkept\n");
        let s = sequence(&moved);
        assert_eq!(s.unmet, [("b222".to_owned(), "1".to_owned())]);
        let order: Vec<(&str, &str)> = s
            .order
            .iter()
            .map(|o| (o.item.as_str(), o.reason.as_str()))
            .collect();
        assert_eq!(
            order,
            [
                ("f111", NO_DEPENDENCY),
                ("b222", "after item 1"),
                ("s444", "after item 2")
            ]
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
