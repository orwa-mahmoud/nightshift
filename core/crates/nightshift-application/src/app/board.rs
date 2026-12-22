//! A plan's proposal board in the Plan Room, beside editing the plan and talking to its council.
//! The board is kept in the person's app store, by project and plan; it routes a proposal's
//! latest revision to council participants through the council, writes an accepted proposal into
//! the plan through the council's own locked, revision-checked plan write, and dispatches an
//! approved revision once through the plan's own Start. A representative's dispatch runs only
//! under a delegation that runs it; the person's own click needs none.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use serde_json::{json, Value};

use nightshift_domain::board::{
    self as domain, Board, Change, Made, Markers, Mode, Refusal, Request, Scope, Stage, State,
};
use nightshift_domain::council::{Action, Pace};
use nightshift_domain::delegation::{self as delegation, ActionKind, Authority};
use nightshift_infra::app_store::Lazy;

use super::catalog::Sink;
use super::contract::{text, value};
use super::council::{Consult, CouncilError, Councils, Heard, PlanFiles, PlanText, Written};
use super::delegations::Delegations;
use super::shift_actions::{self, Start};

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
    fn start(&self, project: &Path, request: &Start) -> Result<String, String>;
}

/// The plan's own Start: `ns start-shift`, once its agent is known to start a worker.
pub struct NsStarts;

impl Starts for NsStarts {
    fn start(&self, project: &Path, request: &Start) -> Result<String, String> {
        shift_actions::checked_start(project, request)
            .map(|started| started.shift)
            .map_err(|e| e.to_string())
    }
}

fn now() -> String {
    nightshift_infra::clock::utc_millis()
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
        let id = nightshift_infra::ids::random_id();
        if !taken.contains(&id) {
            return id;
        }
    }
}

type Key = (String, String);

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
    /// The boards read so far, as they stand.
    live: Mutex<BTreeMap<Key, Board>>,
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
                b.answered(&self.proposal, self.route, participant, said, &now());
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

    fn live(&self) -> MutexGuard<'_, BTreeMap<Key, Board>> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn held(&self) -> MutexGuard<'_, ()> {
        self.changing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn project(project_id: &str) -> Result<PathBuf, BoardError> {
        super::projects::by_id(project_id)
            .map_err(BoardError::Store)?
            .map(|p| PathBuf::from(p.path))
            .ok_or_else(|| BoardError::Unknown(project_id.to_owned()))
    }

    /// The board as it stands: read once from the store, where a round that was going on when
    /// the app closed waits no more; created with the default workflow on its first read while
    /// the plan waits.
    fn board(&self, key: &Key, plan_waits: bool) -> Result<Board, BoardError> {
        if let Some(b) = self.live().get(key) {
            return Ok(b.clone());
        }
        let kept = self
            .store
            .with(|store| store.board(&key.0, &key.1))
            .map_err(BoardError::Store)?;
        let board = match kept {
            Some(text) => {
                let mut b = serde_json::from_str::<Value>(&text)
                    .map_err(|e| e.to_string())
                    .and_then(|v| Board::from_json(&v))
                    .map_err(|e| {
                        BoardError::Store(format!(
                            "the board of the plan {} in {}: {e}",
                            key.1, key.0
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
            None => return Err(BoardError::Unknown(key.1.clone())),
        };
        self.live().insert(key.clone(), board.clone());
        Ok(board)
    }

    /// The plan `from` of the project is called `to` now: its board goes with it.
    pub fn plan_renamed(&self, project_id: &str, from: &str, to: &str) {
        let _held = self.held();
        let old = (project_id.to_owned(), from.to_owned());
        // A plan nobody proposed a change to has no board to take along.
        let Ok(board) = self.board(&old, false) else {
            return;
        };
        if let Err(e) = self.keep(&(project_id.to_owned(), to.to_owned()), &board) {
            eprintln!(
                "ns ui: the proposal board of the plan {from} did not follow it to {to}: {e:?}"
            );
        }
    }

    /// Keep the board as it stands and tell the screens it changed.
    fn keep(&self, key: &Key, board: &Board) -> Result<(), BoardError> {
        let record = board.to_json().to_string();
        self.store
            .with(|store| store.put_board(&key.0, &key.1, &record))
            .map_err(BoardError::Store)?;
        self.live().insert(key.clone(), board.clone());
        self.sink.publish(&json!({
            "type": value("EVENT_TYPES", "boardChanged"),
            "projectId": key.0, "planKey": key.1, "at": now(),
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
                    key.1, key.0
                );
                return;
            }
        };
        work(&mut board);
        if let Err(e) = self.keep(key, &board) {
            eprintln!(
                "ns ui: keeping the board of the plan {} in {} failed: {e:?}",
                key.1, key.0
            );
        }
    }

    /// The council working on the plan, newest first; `None` for a board worked alone.
    fn council_of(&self, key: &Key) -> Option<String> {
        self.councils
            .list(Some(&key.0))
            .into_iter()
            .find(|c| c.get("planKey").and_then(Value::as_str) == Some(key.1.as_str()))
            .and_then(|c| c.get("id").and_then(Value::as_str).map(str::to_owned))
    }

    fn detail_of(&self, key: &Key, board: &Board, plan: Option<&PlanText>) -> Value {
        let mut v = board.detail_json(plan.map(|p| p.text.as_str()), &markers());
        v["projectId"] = json!(key.0);
        v["planKey"] = json!(key.1);
        v["councilId"] = json!(self.council_of(key));
        v["planRevision"] = json!(plan.map(|p| p.revision.clone()));
        v
    }

    /// The board of `project_id`'s plan `plan_key`, as the screens show it.
    ///
    /// # Errors
    /// No such project, or no such plan and no board kept for it.
    pub fn detail(&self, project_id: &str, plan_key: &str) -> Result<Value, BoardError> {
        let project = Self::project(project_id)?;
        let plan = self.plans.read(&project, plan_key).ok();
        let key = (project_id.to_owned(), plan_key.to_owned());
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
        let project = Self::project(project_id)?;
        let key = (project_id.to_owned(), plan_key.to_owned());
        let plan = self.plans.read(&project, plan_key).ok();
        let mut board = self.board(&key, plan.is_some())?;
        if let Change::Dispatch { .. } = &request.change {
            return self.dispatch(&key, &project, board, plan, &request, by_person);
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
            at: now(),
            plan_revision: plan.as_ref().map(|p| p.revision.clone()),
            new_id: fresh(&taken),
        };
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
                Some(self.accept(&key, &project, &mut board, plan, id, plan_revision)?)
            }
            Change::MoveItem {
                item,
                to,
                plan_revision,
            } => {
                let base = self.current_plan(&key, &board, plan, plan_revision)?;
                let next = domain::move_item(&base.text, item, *to).map_err(BoardError::Invalid)?;
                let saved = self.write_plan(&key, &project, &board, &base, next)?;
                board.plan_moved();
                self.keep(&key, &board)?;
                Some(saved)
            }
            Change::Approve { plan_revision } => {
                let now_plan = self.current_plan(&key, &board, plan, plan_revision)?;
                board.approve(&now_plan.revision, &now_plan.text, &by, &now());
                self.keep(&key, &board)?;
                Some(now_plan)
            }
            other => {
                board
                    .apply(other, &made)
                    .map_err(|r| refused(&board, plan.as_ref(), r))?;
                self.keep(&key, &board)?;
                plan
            }
        };
        Ok(self.detail_of(&key, &board, plan.as_ref()))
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
        let plan = plan.ok_or_else(|| BoardError::Unknown(key.1.clone()))?;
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
            .route(id, stage, &reached, mode, &now())
            .map_err(|r| match r {
                Refusal::Unknown(id) => BoardError::Unknown(id),
                Refusal::Invalid(why) => BoardError::Invalid(why),
                Refusal::Stale => BoardError::Stale(self.detail_of(key, board, plan)),
            })?;
        let (independent, exchange, pace) = asking(mode);
        let asked = board
            .proposal(id)
            .map(|p| domain::ask(stage, p, plan.map(|p| p.revision.as_str()), independent))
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
        project: &Path,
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
        let saved = self.write_plan(key, project, board, &plan, next)?;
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
        project: &Path,
        board: &Board,
        base: &PlanText,
        next: String,
    ) -> Result<PlanText, BoardError> {
        match self
            .plans
            .write(project, &key.1, &base.revision, &next)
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
        project: &Path,
        mut board: Board,
        plan: Option<PlanText>,
        request: &Request,
        by_person: bool,
    ) -> Result<Value, BoardError> {
        let Change::Dispatch {
            plan_revision,
            host,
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
                project_id: Some(key.0.clone()),
                session_id: None,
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
                key.1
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
        let mut asked = json!({ "plan": key.1, "host": host, "background": true });
        if let Some(m) = model {
            asked["model"] = json!(m);
        }
        if let Some(e) = effort {
            asked["effort"] = json!(e);
        }
        let start = shift_actions::parse_start(&asked)
            .map_err(|f| BoardError::Invalid(format!("the dispatch's {} is not one", f.0)))?;
        let started = self.starts.start(project, &start);
        if let Err(why) = &started {
            eprintln!(
                "ns ui: dispatching the plan {} in {} did not start: {why}",
                key.1,
                project.display()
            );
        }
        board.dispatch(&approved.revision, started, &now());
        self.keep(key, &board)?;
        let after = self.plans.read(project, &key.1).ok();
        Ok(self.detail_of(key, &board, after.as_ref()))
    }
}

/// Who a change made on the board's screen is recorded as.
fn delegation_requester() -> String {
    text("REQUESTER").to_owned()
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
