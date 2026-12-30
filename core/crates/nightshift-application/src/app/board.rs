//! A plan's proposal board in the Plan Room, beside editing the plan and talking to its council.
//! The board is kept in the person's app store, by project and the plan's identity, so it stays
//! with the plan through every name the plan gets; it routes a proposal's
//! latest revision to council participants through the council, writes an accepted proposal into
//! the plan through the council's own locked, revision-checked plan write, and dispatches an
//! approved revision once through the plan's own Start. A representative's dispatch runs only
//! under a delegation that runs it; the person's own click needs none.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use serde_json::{json, Value};

use crate::system::app_store::Lazy;
use nightshift_domain::board::{
    self as domain, Board, Change, Made, Markers, Mode, Refusal, Request, Scope, Stage, State,
};
use nightshift_domain::council::{Action, Pace};
use nightshift_domain::delegation::{self as delegation, ActionKind, Authority};

use super::catalog::Sink;
use super::contract::{text, value};
use super::council::{Consult, CouncilError, Councils, Heard, PlanFiles, PlanText, Written};
use super::delegations::Delegations;
use super::shift_actions::{self, Start};
use crate::attestation::{self, Did, Presence};
use crate::planning::plan_record;
use crate::project::person;
use crate::project::site::Site;
use nightshift_domain::attestation::{Role, PLAN_APPROVED};

/// Why a board request did not do what was asked.
#[derive(Debug, Clone, PartialEq)]
pub enum BoardError {
    /// No such project, plan or proposal.
    Unknown(String),
    /// The change cannot be made as asked, in words a person reads.
    Invalid(String),
    /// A record cannot be read or written.
    Store(String),
    /// The change was made from an older board revision; the board as it stands.
    Stale(Value),
    /// The change named a plan revision the plan moved on from; the board and the plan now.
    PlanChanged { board: Value, plan: PlanText },
    /// The plan changed since the revision approved for launch; the board and what changed.
    ApprovalOutdated { board: Value, changes: Vec<Value> },
    /// No delegation lets the representative run this; the board, and why.
    NotAuthorized { board: Value, reason: String },
}

fn from_council(e: CouncilError) -> BoardError {
    match e {
        CouncilError::Unknown(id) => BoardError::Unknown(id),
        CouncilError::Invalid(why) => BoardError::Invalid(why),
        CouncilError::Busy => BoardError::Invalid("the council is busy".to_owned()),
        CouncilError::Store(why) => BoardError::Store(why),
    }
}

/// What starts an approved plan.
pub trait Starts: Send + Sync {
    /// Start `request` in `project`; the started shift's name.
    ///
    /// # Errors
    /// Why it did not start, in words a person reads.
    fn start(&self, project: &Path, request: &Start, by_person: bool) -> Result<String, String>;
}

/// The plan's own Start: `ns start-shift`, once its agent is known to start a worker.
pub struct NsStarts;

impl Starts for NsStarts {
    fn start(&self, project: &Path, request: &Start, by_person: bool) -> Result<String, String> {
        shift_actions::checked_start(project, request, by_person)
            .map(|started| started.shift)
            .map_err(|e| e.to_string())
    }
}

fn markers() -> Markers {
    Markers {
        find: value("BOARD_EDIT_MARKERS", "find").to_owned(),
        replace: value("BOARD_EDIT_MARKERS", "replace").to_owned(),
        end: value("BOARD_EDIT_MARKERS", "end").to_owned(),
    }
}

/// How a route's mode asks the council: alone or not, with one exchange or none, at which pace.
fn asking(mode: Mode) -> (bool, bool, Pace) {
    match mode {
        Mode::Independent => (true, false, Pace::Together),
        Mode::Together => (false, true, Pace::Together),
        Mode::Ordered => (false, false, Pace::Sequential),
    }
}

fn action_of(stage: Stage) -> Action {
    match stage {
        Stage::Challenge => Action::Challenge,
        Stage::Verify => Action::Verify,
        _ => Action::Ask,
    }
}

/// A fresh id that `taken` does not hold.
fn fresh(taken: &[String]) -> String {
    loop {
        let id = crate::record::ids::random_id();
        if !taken.contains(&id) {
            return id;
        }
    }
}

/// The plan a board is of.
#[derive(Debug, Clone)]
struct Key {
    project_id: String,
    project: PathBuf,
    /// The plan's identity, or the name of a plan that has none.
    plan: String,
    /// The name of the plan's folder when the board was asked for.
    called: String,
}

/// Where a route sends a proposal.
#[derive(Clone, Copy)]
struct Routing<'a> {
    id: &'a str,
    stage: Stage,
    to: &'a [String],
    mode: Mode,
}

/// Every proposal board of the app.
pub struct Boards {
    me: Weak<Boards>,
    councils: Arc<Councils>,
    delegations: Arc<Delegations>,
    plans: Arc<dyn PlanFiles>,
    starts: Arc<dyn Starts>,
    sink: Arc<dyn Sink>,
    store: Lazy,
    /// The boards read so far, as they stand, by project and plan.
    live: Mutex<BTreeMap<(String, String), Board>>,
    /// Held through each change and each answer kept, so none is lost to another.
    changing: Mutex<()>,
}

/// The parts of the app a board works with.
pub struct Parts {
    pub councils: Arc<Councils>,
    pub delegations: Arc<Delegations>,
    pub plans: Arc<dyn PlanFiles>,
    pub starts: Arc<dyn Starts>,
    pub sink: Arc<dyn Sink>,
}

/// One route's answers, kept on the proposal as they come.
struct Listener {
    boards: Weak<Boards>,
    key: Key,
    proposal: String,
    route: usize,
}

impl Heard for Listener {
    fn answer(&self, participant: &str, said: &str) {
        if let Some(boards) = self.boards.upgrade() {
            boards.update(&self.key, |b| {
                b.answered(
                    &self.proposal,
                    self.route,
                    participant,
                    said,
                    &crate::system::clock::utc_millis(),
                );
            });
        }
    }

    fn ended(&self) {
        if let Some(boards) = self.boards.upgrade() {
            boards.update(&self.key, |b| b.route_ended(&self.proposal, self.route));
        }
    }
}

impl Boards {
    /// The boards kept in `app_folder`.
    #[must_use]
    pub fn new(parts: Parts, app_folder: PathBuf) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            councils: parts.councils,
            delegations: parts.delegations,
            plans: parts.plans,
            starts: parts.starts,
            sink: parts.sink,
            store: Lazy::new(app_folder),
            live: Mutex::new(BTreeMap::new()),
            changing: Mutex::new(()),
        })
    }

    /// Read the boards kept from earlier runs of the app, so one kept by its plan's folder is the
    /// plan's own before the folder gets another name.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn load(&self) -> Result<(), BoardError> {
        for (project_id, plan) in self
            .store
            .with(|store| store.boards())
            .map_err(BoardError::Store)?
        {
            let read = self
                .key(&project_id, &plan)
                .and_then(|key| self.board(&key, false));
            match read {
                // A project taken off the list keeps its boards.
                Ok(_) | Err(BoardError::Unknown(_)) => {}
                Err(e) => eprintln!(
                    "ns ui: the board of the plan {plan} in {project_id} could not be read: {e:?}"
                ),
            }
        }
        Ok(())
    }

    fn live(&self) -> MutexGuard<'_, BTreeMap<(String, String), Board>> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn held(&self) -> MutexGuard<'_, ()> {
        self.changing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn key(&self, project_id: &str, plan_key: &str) -> Result<Key, BoardError> {
        let listed = super::projects::by_id(project_id)
            .map_err(BoardError::Store)?
            .ok_or_else(|| BoardError::Unknown(project_id.to_owned()))?;
        let project = PathBuf::from(listed.path);
        let plan = self
            .plans
            .identity(&project, plan_key)
            .map_err(BoardError::Store)?;
        Ok(Key {
            project_id: listed.id,
            project,
            plan: plan.unwrap_or_else(|| plan_key.to_owned()),
            called: plan_key.to_owned(),
        })
    }

    /// The name of the plan's folder now; the last one for a plan that no longer waits.
    fn plan_key(&self, key: &Key) -> Result<String, BoardError> {
        self.plans
            .key_of(&key.project, &key.plan)
            .map(|now| now.unwrap_or_else(|| key.called.clone()))
            .map_err(BoardError::Store)
    }

    /// The board as it stands: read once from the store, where a round that was going on when
    /// the app closed waits no more; created with the default workflow on its first read while
    /// the plan waits.
    fn board(&self, key: &Key, plan_waits: bool) -> Result<Board, BoardError> {
        let at = (key.project_id.clone(), key.plan.clone());
        if let Some(b) = self.live().get(&at) {
            return Ok(b.clone());
        }
        let kept = self
            .store
            .with(|store| {
                let kept = store.board(&key.project_id, &key.plan)?;
                if kept.is_some() || key.plan == key.called {
                    return Ok(kept);
                }
                // A board kept by its plan's folder is the plan's own from now on.
                store.move_board(&key.project_id, &key.called, &key.plan)?;
                store.board(&key.project_id, &key.plan)
            })
            .map_err(BoardError::Store)?;
        let board = match kept {
            Some(text) => {
                let mut b = serde_json::from_str::<Value>(&text)
                    .map_err(|e| e.to_string())
                    .and_then(|v| Board::from_json(&v))
                    .map_err(|e| {
                        BoardError::Store(format!(
                            "the board of the plan {} in {}: {e}",
                            key.called, key.project_id
                        ))
                    })?;
                b.reopened();
                b
            }
            None if plan_waits => {
                let b = Board::default();
                self.keep(key, &b)?;
                b
            }
            None => return Err(BoardError::Unknown(key.called.clone())),
        };
        self.live().insert(at, board.clone());
        Ok(board)
    }

    /// Keep the board as it stands and tell the screens it changed.
    fn keep(&self, key: &Key, board: &Board) -> Result<(), BoardError> {
        let record = board.to_json().to_string();
        let plan_key = self.plan_key(key)?;
        self.store
            .with(|store| store.put_board(&key.project_id, &key.plan, &record))
            .map_err(BoardError::Store)?;
        self.live()
            .insert((key.project_id.clone(), key.plan.clone()), board.clone());
        self.sink.publish(&json!({
            "type": value("EVENT_TYPES", "boardChanged"),
            "projectId": key.project_id, "planKey": plan_key, "at": crate::system::clock::utc_millis(),
        }));
        Ok(())
    }

    /// Change the board outside a request: an answer that came, or a round that ended.
    fn update(&self, key: &Key, work: impl FnOnce(&mut Board)) {
        let _held = self.held();
        let mut board = match self.board(key, false) {
            Ok(b) => b,
            Err(e) => {
                eprintln!(
                    "ns ui: the board of the plan {} in {} could not be read to keep an answer: {e:?}",
                    key.called, key.project_id
                );
                return;
            }
        };
        work(&mut board);
        if let Err(e) = self.keep(key, &board) {
            eprintln!(
                "ns ui: keeping the board of the plan {} in {} failed: {e:?}",
                key.called, key.project_id
            );
        }
    }

    /// The council working on the plan, the newest of several; `None` for a board worked alone.
    fn council_of(&self, key: &Key) -> Option<String> {
        self.councils.on_plan(&key.project_id, &key.plan)
    }

    fn detail_of(&self, key: &Key, board: &Board, plan: Option<&PlanText>) -> Value {
        let mut v = board.detail_json(plan.map(|p| p.text.as_str()), &markers());
        v["projectId"] = json!(key.project_id);
        v["planKey"] = json!(key.called);
        v["councilId"] = json!(self.council_of(key));
        v["planRevision"] = json!(plan.map(|p| p.revision.clone()));
        v
    }

    /// The board of `project_id`'s plan `plan_key`, as the screens show it.
    ///
    /// # Errors
    /// No such project, or no such plan and no board kept for it.
    pub fn detail(&self, project_id: &str, plan_key: &str) -> Result<Value, BoardError> {
        let key = self.key(project_id, plan_key)?;
        let plan = self.plans.read(&key.project, &key.plan).ok();
        let board = self.board(&key, plan.is_some())?;
        Ok(self.detail_of(&key, &board, plan.as_ref()))
    }

    /// Make one change, as the contract's `BoardChange` shapes it; `by_person` says the person
    /// clicked it themselves. Answers the board after it.
    ///
    /// # Errors
    /// No such project, plan or proposal; a change that cannot be made as asked; one made from an
    /// older board or plan revision; a dispatch of a plan changed since its approval, or one a
    /// representative has no delegation to run.
    pub fn change(
        &self,
        project_id: &str,
        plan_key: &str,
        body: &Value,
        by_person: bool,
    ) -> Result<Value, BoardError> {
        let request = Request::from_json(body).map_err(BoardError::Invalid)?;
        let _held = self.held();
        let key = self.key(project_id, plan_key)?;
        let plan = self.plans.read(&key.project, &key.plan).ok();
        let mut board = self.board(&key, plan.is_some())?;
        if let Change::Dispatch { .. } = &request.change {
            return self.dispatch(&key, board, plan, &request, by_person);
        }
        let refused = |board: &Board, plan: Option<&PlanText>, r: Refusal| match r {
            Refusal::Stale => BoardError::Stale(self.detail_of(&key, board, plan)),
            Refusal::Unknown(id) => BoardError::Unknown(id),
            Refusal::Invalid(why) => BoardError::Invalid(why),
        };
        board
            .current(request.board_revision)
            .map_err(|r| refused(&board, plan.as_ref(), r))?;
        let by = delegation_requester();
        let taken: Vec<String> = board.proposals.iter().map(|p| p.id.clone()).collect();
        let made = Made {
            by: by.clone(),
            at: crate::system::clock::utc_millis(),
            plan_revision: plan.as_ref().map(|p| p.revision.clone()),
            new_id: fresh(&taken),
        };
        let mut warning = None;
        let plan = match &request.change {
            Change::Route {
                id,
                stage,
                to,
                mode,
            } => {
                let routing = Routing {
                    id,
                    stage: *stage,
                    to,
                    mode: *mode,
                };
                self.route(&key, &mut board, plan.as_ref(), &routing)?;
                plan
            }
            Change::Accept { id, plan_revision } => {
                Some(self.accept(&key, &mut board, plan, id, plan_revision)?)
            }
            Change::MoveItem {
                item,
                to,
                plan_revision,
            } => {
                let base = self.current_plan(&key, &board, plan, plan_revision)?;
                let next = domain::move_item(&base.text, item, *to).map_err(BoardError::Invalid)?;
                let saved = self.write_plan(&key, &board, &base, next)?;
                board.plan_moved();
                self.keep(&key, &board)?;
                Some(saved)
            }
            Change::Approve { plan_revision } => {
                let now_plan = self.current_plan(&key, &board, plan, plan_revision)?;
                ready_approval(&key, by_person)?;
                board.approve(
                    &now_plan.revision,
                    &now_plan.text,
                    &by,
                    &crate::system::clock::utc_millis(),
                );
                self.keep(&key, &board)?;
                warning = record_approval(&key, &now_plan, by_person)?;
                Some(now_plan)
            }
            other => {
                let change = match &plan {
                    Some(now) => other.on_plan(&now.text).map_err(BoardError::Invalid)?,
                    None => other.clone(),
                };
                board
                    .apply(&change, &made)
                    .map_err(|r| refused(&board, plan.as_ref(), r))?;
                self.keep(&key, &board)?;
                plan
            }
        };
        let mut detail = self.detail_of(&key, &board, plan.as_ref());
        if let Some(w) = warning {
            detail["warning"] = json!(w);
        }
        Ok(detail)
    }

    /// The plan, when it is at the revision a change names; otherwise the refusal that carries
    /// it as it stands.
    fn current_plan(
        &self,
        key: &Key,
        board: &Board,
        plan: Option<PlanText>,
        named: &str,
    ) -> Result<PlanText, BoardError> {
        let plan = plan.ok_or_else(|| BoardError::Unknown(key.called.clone()))?;
        if plan.revision == named {
            Ok(plan)
        } else {
            Err(BoardError::PlanChanged {
                board: self.detail_of(key, board, Some(&plan)),
                plan,
            })
        }
    }

    fn route(
        &self,
        key: &Key,
        board: &mut Board,
        plan: Option<&PlanText>,
        routing: &Routing<'_>,
    ) -> Result<(), BoardError> {
        let Routing {
            id,
            stage,
            to,
            mode,
        } = *routing;
        let council = self.council_of(key).ok_or_else(|| {
            BoardError::Invalid(
                "start a planning council on this plan to send proposals to its participants"
                    .to_owned(),
            )
        })?;
        let reached = self.councils.reach(&council, to).map_err(from_council)?;
        let route = board
            .proposal(id)
            .map(|p| p.routes.len())
            .map_err(|_| BoardError::Unknown(id.to_owned()))?;
        board
            .route(
                id,
                stage,
                &reached,
                mode,
                &crate::system::clock::utc_millis(),
            )
            .map_err(|r| match r {
                Refusal::Unknown(id) => BoardError::Unknown(id),
                Refusal::Invalid(why) => BoardError::Invalid(why),
                Refusal::Stale => BoardError::Stale(self.detail_of(key, board, plan)),
            })?;
        let (independent, exchange, pace) = asking(mode);
        let asked = board
            .proposal(id)
            .map(|p| domain::ask(stage, p, independent))
            .map_err(|_| BoardError::Unknown(id.to_owned()))?;
        // The route is kept before anyone is asked, so no answer comes before it.
        self.keep(key, board)?;
        let heard: Arc<dyn Heard> = Arc::new(Listener {
            boards: self.me.clone(),
            key: key.clone(),
            proposal: id.to_owned(),
            route,
        });
        let consulted = self.councils.consult(
            &council,
            Consult {
                to: reached,
                text: asked,
                action: action_of(stage),
                by: delegation_requester(),
                independent,
                exchange: exchange.then(domain::ask_stance),
                pace,
                heard,
            },
        );
        if let Err(e) = consulted {
            board.route_ended(id, route);
            self.keep(key, board)?;
            return Err(from_council(e));
        }
        Ok(())
    }

    fn accept(
        &self,
        key: &Key,
        board: &mut Board,
        plan: Option<PlanText>,
        id: &str,
        named: &str,
    ) -> Result<PlanText, BoardError> {
        let p = board
            .proposal(id)
            .map_err(|_| BoardError::Unknown(id.to_owned()))?
            .clone();
        if p.state == State::Accepted {
            return Err(BoardError::Invalid(format!(
                "{} is in the plan already",
                p.title
            )));
        }
        if let Some(into) = &p.combined_into {
            let into = board
                .proposal(into)
                .map_err(|_| BoardError::Unknown(into.clone()))?;
            return Err(BoardError::Invalid(format!(
                "{} was combined into {}; accept that one",
                p.title, into.title
            )));
        }
        let plan = self.current_plan(key, board, plan, named)?;
        let item = fresh(&nightshift_domain::punch::item_ids(&plan.text));
        let next =
            domain::into_plan(&plan.text, &p, &item, &markers()).map_err(BoardError::Invalid)?;
        let saved = self.write_plan(key, board, &plan, next)?;
        let idea = (p.scope == Scope::Idea).then_some(item);
        board
            .accepted(id, &saved.revision, idea)
            .map_err(|_| BoardError::Unknown(id.to_owned()))?;
        self.keep(key, board)?;
        Ok(saved)
    }

    /// Write `next` over the plan at `base`, through the locked, revision-checked write; a plan
    /// that moved on meanwhile is refused with the plan as it stands.
    fn write_plan(
        &self,
        key: &Key,
        board: &Board,
        base: &PlanText,
        next: String,
    ) -> Result<PlanText, BoardError> {
        match self
            .plans
            .write(&key.project, &key.plan, &base.revision, &next)
            .map_err(BoardError::Store)?
        {
            Written::Saved(revision) => Ok(PlanText {
                text: next,
                revision,
            }),
            Written::Stale(now_plan) => Err(BoardError::PlanChanged {
                board: self.detail_of(key, board, Some(&now_plan)),
                plan: now_plan,
            }),
        }
    }

    /// Dispatch the approved revision once. A representative's dispatch needs a delegation that
    /// runs it; a dispatch of an approval that already started answers its shift; a plan changed
    /// since its approval is refused with what changed.
    fn dispatch(
        &self,
        key: &Key,
        mut board: Board,
        plan: Option<PlanText>,
        request: &Request,
        by_person: bool,
    ) -> Result<Value, BoardError> {
        let Change::Dispatch {
            plan_revision,
            host,
            connection,
            model,
            effort,
            representative,
        } = &request.change
        else {
            return Err(BoardError::Invalid("not a dispatch".to_owned()));
        };
        if !by_person {
            let asked = delegation::Request {
                representative: representative.clone(),
                action: text("BOARD_DISPATCH_ACTION").to_owned(),
                project_id: Some(key.project_id.clone()),
                session_ids: Vec::new(),
                conversation: None,
            };
            let answer = self
                .delegations
                .authority_of(&asked, ActionKind::Write)
                .map_err(|e| BoardError::Store(format!("{e:?}")))?;
            if answer.authority != Authority::Run {
                return Err(BoardError::NotAuthorized {
                    board: self.detail_of(key, &board, plan.as_ref()),
                    reason: answer.reason,
                });
            }
        }
        if board.started_shift().is_some() {
            return Ok(self.detail_of(key, &board, plan.as_ref()));
        }
        if board.current(request.board_revision).is_err() {
            return Err(BoardError::Stale(self.detail_of(
                key,
                &board,
                plan.as_ref(),
            )));
        }
        let approved = board.approved.clone().ok_or_else(|| {
            BoardError::Invalid("approve a revision of the plan before dispatching it".to_owned())
        })?;
        let Some(now_plan) = plan else {
            return Err(BoardError::Invalid(format!(
                "the plan {} no longer waits to start",
                key.called
            )));
        };
        if now_plan.revision != approved.revision {
            return Err(BoardError::ApprovalOutdated {
                board: self.detail_of(key, &board, Some(&now_plan)),
                changes: domain::changes(&approved.text, &now_plan.text)
                    .iter()
                    .map(domain::PlanChange::to_json)
                    .collect(),
            });
        }
        self.current_plan(key, &board, Some(now_plan), plan_revision)?;
        let mut asked = json!({ "plan": key.called, "host": host, "background": true });
        for (part, said) in [
            ("connection", connection),
            ("model", model),
            ("effort", effort),
        ] {
            if let Some(said) = said {
                asked[part] = json!(said);
            }
        }
        let start = shift_actions::parse_start(&asked)
            .map_err(|f| BoardError::Invalid(format!("the dispatch's {} is not one", f.0)))?;
        let started = self.starts.start(&key.project, &start, by_person);
        if let Err(why) = &started {
            eprintln!(
                "ns ui: dispatching the plan {} in {} did not start: {why}",
                key.called,
                key.project.display()
            );
        }
        board.dispatch(
            &approved.revision,
            started,
            &crate::system::clock::utc_millis(),
        );
        self.keep(key, &board)?;
        let after = self.plans.read(&key.project, &key.plan).ok();
        Ok(self.detail_of(key, &board, after.as_ref()))
    }
}

/// Who a change made on the board's screen is recorded as.
fn delegation_requester() -> String {
    text("REQUESTER").to_owned()
}

fn who_approved(by_person: bool) -> Did {
    if by_person {
        Did::Person(Presence::Clicked)
    } else {
        let (session, host) = attestation::session_here();
        Did::Agent { session, host }
    }
}

/// Refuse the approval when the rules require the person's own signature and this click is not theirs.
fn ready_approval(key: &Key, by_person: bool) -> Result<(), BoardError> {
    let site = Site::open(&key.project, None)
        .map_err(|e| BoardError::Store(format!("the project's records cannot be read: {e}")))?;
    let did = who_approved(by_person);
    attestation::before_verb(&site, &did, PLAN_APPROVED).map_err(BoardError::Invalid)
}

/// Write the plan-record approval if it is missing, then sign it.
fn record_approval(
    key: &Key,
    plan: &PlanText,
    by_person: bool,
) -> Result<Option<String>, BoardError> {
    let site = Site::open(&key.project, None)
        .map_err(|e| BoardError::Store(format!("the project's records cannot be read: {e}")))?;
    if let Some(record) = plan_record::file(&site, &key.called) {
        let text = match crate::system::fs::read_to_string(&record) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                return Err(BoardError::Store(format!(
                    "the plan's record cannot be read: {e}"
                )))
            }
        };
        if !plan_record::is_approved(&text, &plan.revision) {
            let who = person::acting(&site, "").unwrap_or_else(|_| {
                nightshift_domain::person::Actor::new(plan_record::UNKNOWN, "")
            });
            plan_record::append(&record, &plan.text, "approved", &who, &[]).map_err(|e| {
                BoardError::Store(format!(
                    "the approval could not be written to the plan's record: {e}"
                ))
            })?;
        }
    }
    let req = attestation::request(
        PLAN_APPROVED,
        &format!("plan:{}", key.called),
        "approved",
        Role::Approved,
    );
    match attestation::after_verb(&site, who_approved(by_person), req) {
        Ok(done) => {
            attestation::tell(&done);
            Ok(done.warning)
        }
        Err(why) => Err(BoardError::Invalid(why)),
    }
}

#[cfg(test)]
mod tests {
    use nightshift_domain::board::{ChangeKind, Mode, Scope, Stage, State};

    use super::super::contract::values;

    #[test]
    fn the_domain_names_stages_states_scopes_modes_and_changes_as_the_contract_does() {
        assert_eq!(values("PROPOSAL_STAGES"), Stage::ALL.map(Stage::key));
        assert_eq!(values("PROPOSAL_STATES"), State::ALL.map(State::key));
        assert_eq!(values("PROPOSAL_SCOPES"), Scope::ALL.map(Scope::key));
        assert_eq!(values("ROUTE_MODES"), Mode::ALL.map(Mode::key));
        assert_eq!(
            values("PLAN_CHANGE_KINDS"),
            ChangeKind::ALL.map(ChangeKind::key)
        );
    }
}
