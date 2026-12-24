//! Starting a plan, stopping a shift and messaging it, checked and then done by the plugin's own
//! `start-shift`, `stop-shift` and `send-message`.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use nightshift_domain::item_closing::Closing;
use nightshift_domain::plan_records::HostSeat;
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_records::ShiftState;
use nightshift_domain::team::Team;
use nightshift_infra::hosts;
use nightshift_infra::owner_request::{self, InApp};
use nightshift_infra::said::Said;
use nightshift_infra::site::Site;
use nightshift_infra::watchman_start::NothingToWatch;

use crate::verbs::start_shift::goes_on_with;
use crate::verbs::start_watchman;

use super::shifts::{Role, Shift};
use super::verbs::{self, VerbError};

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]*$").expect("compiles"));
static HOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9-]*$").expect("compiles"));
/// The longest name an option takes.
const NAME_MAX: usize = 200;
/// `stop-shift` exits 2 when it wrote the stop-work order but could not confirm the watchman; the
/// order is on disk, which is what was asked.
const STOP_UNCONFIRMED: i32 = 2;
/// The line `start-shift` prints once the shift's folder exists.
const STARTED_PREFIX: &str = "ok shift ";

/// A field of a request that cannot take its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub String);

impl Invalid {
    /// What the field takes, for whoever sent something else.
    #[must_use]
    pub fn says(&self) -> String {
        let field = &self.0;
        let takes = match field.as_str() {
            "body" => return "the request is an object of named fields".to_owned(),
            "hours" => "a whole number of hours to add, 1 or more",
            "until" => {
                "a time with its offset, such as 2026-12-31T18:00:00+04:00, or seconds since 1970, without hours beside it"
            }
            "scope" => "shift or project",
            "rule" => "the full name of a setting, such as elevation.daemons.policy",
            "value" => "the setting's new value; to take its value out, send unset as true in its place",
            "take" => "the number of one candidate",
            "with" => "the numbers of other candidates than the one taken",
            "place" => "a whole number, 1 or more",
            "action" => "comment, accept or send-back",
            "why" | "text" => "words, and cannot be empty",
            "reason" => "words, on one line for a stop, and cannot be empty",
            "trustFolder" => "true or false",
            "items" => {
                "a list of an item's id with what becomes of it: drafts, already-done or not-needed"
            }
            "keepDecisions" => "a list of the ids of the decisions to keep open in the project",
            "host" | "connection" | "model" | "effort" => "a name as `ns hosts` prints it",
            _ => return format!("{field} is no field of this request, or its value does not fit"),
        };
        format!("{field} takes {takes}")
    }
}

/// What a start is asked to work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A waiting plan, by name.
    Plan(String),
    /// A paused shift, by its own name.
    Shift(String),
}

/// A checked request to start a plan, or to go on with a paused shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub target: Target,
    pub host: String,
    /// The provider connection the agent starts on; `None` is the host's default one.
    pub connection: Option<String>,
    pub background: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub settings: Option<String>,
    /// The branch to work on, as written; `None` leaves its name to the Coordinator.
    pub branch: Option<String>,
    /// How the Coordinator should name it, in the person's words.
    pub branch_instruction: Option<String>,
    /// The person trusts the project's folder, for an agent that asks before it works in one.
    pub trust_folder: bool,
}

fn object(body: &Value, allowed: &[&str]) -> Result<Map<String, Value>, Invalid> {
    let fields = body.as_object().ok_or_else(|| Invalid("body".into()))?;
    if let Some(unknown) = fields.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(Invalid(unknown.clone()));
    }
    Ok(fields.clone())
}

fn optional_name(
    fields: &Map<String, Value>,
    name: &str,
    pattern: &Regex,
) -> Result<Option<String>, Invalid> {
    match fields.get(name) {
        None => Ok(None),
        Some(Value::String(s))
            if s.chars().count() <= NAME_MAX && !s.contains("..") && pattern.is_match(s) =>
        {
            Ok(Some(s.clone()))
        }
        Some(_) => Err(Invalid(name.into())),
    }
}

fn connection_of(fields: &Map<String, Value>) -> Result<Option<String>, Invalid> {
    match fields.get("connection") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(c)) if nightshift_domain::agent_identity::connection_id_ok(c) => {
            Ok(Some(c.clone()))
        }
        Some(_) => Err(Invalid("connection".into())),
    }
}

fn model_of(fields: &Map<String, Value>) -> Result<Option<String>, Invalid> {
    match fields.get("model") {
        None => Ok(None),
        Some(Value::String(m)) if nightshift_domain::worker_choice::name_ok(m) => {
            Ok(Some(m.clone()))
        }
        Some(_) => Err(Invalid("model".into())),
    }
}

fn flag(fields: &Map<String, Value>, name: &str) -> Result<bool, Invalid> {
    match fields.get(name) {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(Invalid(name.into())),
    }
}

/// A start request, checked.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_start(body: &Value) -> Result<Start, Invalid> {
    let f = object(
        body,
        &[
            "plan",
            "host",
            "connection",
            "background",
            "model",
            "effort",
            "settings",
            "branch",
            "branchInstruction",
            "trustFolder",
        ],
    )?;
    let text = |name: &str, pattern: &Regex| match f.get(name) {
        Some(Value::String(s)) if pattern.is_match(s) => Ok(s.clone()),
        _ => Err(Invalid(name.into())),
    };
    let said = |name: &str| match f.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.contains('\0') => Err(Invalid(name.into())),
        Some(Value::String(s)) => Ok(Some(s.clone()).filter(|s| !s.trim().is_empty())),
        Some(_) => Err(Invalid(name.into())),
    };
    let (branch, branch_instruction) = (said("branch")?, said("branchInstruction")?);
    if branch.is_some() && branch_instruction.is_some() {
        return Err(Invalid("branchInstruction".into()));
    }
    Ok(Start {
        target: Target::Plan(match f.get("plan") {
            Some(Value::String(s)) if nightshift_domain::layout::shift_name_ok(s) => s.clone(),
            _ => return Err(Invalid("plan".into())),
        }),
        host: text("host", &HOST)?,
        connection: connection_of(&f)?,
        background: flag(&f, "background")?,
        model: model_of(&f)?,
        effort: optional_name(&f, "effort", &NAME)?,
        settings: optional_name(&f, "settings", &NAME)?,
        branch,
        branch_instruction,
        trust_folder: flag(&f, "trustFolder")?,
    })
}

/// What a request to resume a shift may change: the agent that goes on with it, and whether the
/// person trusts the project's folder for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resume {
    pub host: Option<String>,
    pub connection: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub trust_folder: bool,
}

/// A resume request, checked.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_resume(body: &Value) -> Result<Resume, Invalid> {
    let f = object(
        body,
        &["host", "connection", "model", "effort", "trustFolder"],
    )?;
    Ok(Resume {
        host: optional_name(&f, "host", &HOST)?,
        connection: connection_of(&f)?,
        model: model_of(&f)?,
        effort: optional_name(&f, "effort", &NAME)?,
        trust_folder: flag(&f, "trustFolder")?,
    })
}

/// A stop request's reason, checked; an empty body names none.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_stop(body: Option<&Value>) -> Result<Option<String>, Invalid> {
    let Some(body) = body.filter(|b| !b.is_null()) else {
        return Ok(None);
    };
    let f = object(body, &["reason"])?;
    match f.get("reason") {
        None => Ok(None),
        Some(Value::String(r)) if !r.trim().is_empty() && !r.contains(['\r', '\n', '\0']) => {
            Ok(Some(r.clone()))
        }
        Some(_) => Err(Invalid("reason".into())),
    }
}

/// A message's text, checked.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_message(body: &Value) -> Result<String, Invalid> {
    let f = object(body, &["text"])?;
    match f.get("text") {
        Some(Value::String(t)) if !t.trim().is_empty() && !t.contains('\0') => Ok(t.clone()),
        _ => Err(Invalid("text".into())),
    }
}

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|&p| p.to_owned()).collect()
}

/// What `ns` is asked to start the request's plan.
fn start_args(project: &Path, request: &Start) -> Vec<String> {
    let path = project.to_string_lossy();
    let (flag, name) = match &request.target {
        Target::Plan(name) => ("--plan", name),
        Target::Shift(name) => ("--shift", name),
    };
    let mut a = args(&[
        "start-shift",
        "--project",
        &path,
        flag,
        name,
        "--host",
        &request.host,
    ]);
    if request.background {
        a.push("--background".into());
    }
    for (flag, v) in [
        ("--model", &request.model),
        ("--effort", &request.effort),
        ("--settings", &request.settings),
        ("--branch", &request.branch),
        ("--branch-instruction", &request.branch_instruction),
    ] {
        if let Some(v) = v {
            a.extend([flag.to_owned(), v.clone()]);
        }
    }
    // What follows `--` goes to the agent's own command line.
    if let Some(trust) = hosts::field(&request.host, "TRUST_FLAG")
        .filter(|flag| request.trust_folder && !flag.is_empty())
    {
        a.extend(["--".to_owned(), trust]);
    }
    a
}

/// A shift a start started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub shift: String,
    /// Why its watchman did not arm, so nothing revives its agent; `None` when it did.
    pub unwatched: Option<Said>,
}

/// Start the plan; the shift it became.
///
/// # Errors
/// No plugin, or the verb refused or printed no shift.
pub fn start(
    project: &Path,
    request: &Start,
    env: &[(String, String)],
) -> Result<Started, VerbError> {
    let stdout = verbs::run_accepted_for(
        &request.host,
        project,
        &start_args(project, request),
        env,
        |c| c == 0,
    )?;
    let shift = stdout
        .lines()
        .find_map(|l| {
            l.strip_prefix(STARTED_PREFIX)
                .map(str::trim)
                .filter(|n| !n.is_empty())
        })
        .map(str::to_owned)
        .ok_or_else(|| {
            eprintln!(
                "ns ui: start-shift in {} printed no shift name",
                project.display()
            );
            VerbError::Refused {
                code: Some(0),
                stderr: String::new(),
            }
        })?;
    let unwatched = crate::verbs::start_shift::unarmed(&stdout);
    if let Some(why) = &unwatched {
        eprintln!(
            "ns ui: the shift {shift} in {} started without a watchman: {}",
            project.display(),
            why.text
        );
    }
    Ok(Started { shift, unwatched })
}

/// What is wrong with a branch name: the contract's key for it, and the sentence that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchProblem {
    pub kind: &'static str,
    pub said: String,
}

/// What keeps a shift of `project` from starting on the branch `name`; `None` when nothing does.
///
/// # Errors
/// Git could not be asked.
pub fn branch_problem(project: &Path, name: &str) -> Result<Option<BranchProblem>, String> {
    let wrong = crate::verbs::name_branch::start_problem(project, name)?;
    Ok(wrong.map(|w| BranchProblem {
        kind: super::contract::value("BRANCH_PROBLEMS", w.key()),
        said: w.of_name(name),
    }))
}

/// Why a checked start did not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// The branch it names cannot be used.
    Branch(BranchProblem),
    /// The request's agent or connection cannot start a shift, in words a person reads.
    Unavailable(String),
    /// The project's plan room is open, and a shift never starts over it.
    PlanRoomOpen,
    /// The agent asks whether the person trusts the project's folder, and nobody said so yet.
    Untrusted,
    /// The verb did not start it.
    Verb(VerbError),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Branch(wrong) => f.write_str(&wrong.said),
            Self::Unavailable(why) => f.write_str(why),
            Self::PlanRoomOpen => {
                f.write_str("the plan room is open, and a shift never starts over it")
            }
            Self::Untrusted => f.write_str(
                "the agent works only in folders the person trusts, and this one is not trusted yet",
            ),
            Self::Verb(VerbError::NoCopy(why)) => write!(f, "{why}"),
            Self::Verb(VerbError::Refused { code, stderr }) => {
                let code =
                    code.map_or_else(|| "no exit status".to_owned(), |c| format!("exit {c}"));
                let said = stderr.trim();
                if said.is_empty() {
                    write!(f, "ns start-shift refused ({code})")
                } else {
                    write!(f, "ns start-shift refused ({code}): {said}")
                }
            }
        }
    }
}

/// The person leaves `project`'s plan room from the app; whether it was open.
///
/// # Errors
/// The project's records cannot be read, or the room's marker cannot be removed.
pub fn leave_plan_room(project: &Path) -> Result<bool, String> {
    let site = Site::open(project, None).map_err(|e| e.to_string())?;
    if !nightshift_infra::plan_room::is_open(&site) {
        return Ok(false);
    }
    nightshift_infra::plan_room::leave(&site, "left it in the app")
        .map(|renamed| {
            for line in renamed {
                eprintln!("ns ui: plan {line}");
            }
            true
        })
        .map_err(|e| format!("leaving the plan room of {}: {e}", project.display()))
}

/// Start the plan once its agent is known to start a shift, with the environment its
/// connection needs; the shift it became.
///
/// # Errors
/// The agent or its connection cannot start a shift, or the verb did not start it.
pub fn checked_start(project: &Path, request: &Start) -> Result<Started, StartError> {
    if let Some(name) = &request.branch {
        if let Some(wrong) = branch_problem(project, name).map_err(StartError::Unavailable)? {
            return Err(StartError::Branch(wrong));
        }
    }
    if Site::open(project, None).is_ok_and(|site| nightshift_infra::plan_room::is_open(&site)) {
        return Err(StartError::PlanRoomOpen);
    }
    if let Some(why) = crate::host_registry::worker_unavailable(&request.host) {
        return Err(StartError::Unavailable(why));
    }
    let env = super::agents::worker_environment(&request.host, request.connection.as_deref())
        .map_err(StartError::Unavailable)?;
    start(project, request, &env).map_err(|e| match &e {
        VerbError::Refused { stderr, .. }
            if hosts::trust_asked(&request.host, stderr).is_some() =>
        {
            StartError::Untrusted
        }
        _ => StartError::Verb(e),
    })
}

/// A request to arm a shift's watchman, checked: the provider connection a revived agent runs
/// on; an empty body is the one the shift was started on.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_watch(body: Option<&Value>) -> Result<Option<String>, Invalid> {
    let Some(body) = body.filter(|b| !b.is_null()) else {
        return Ok(None);
    };
    connection_of(&object(body, &["connection"])?)
}

/// How the running `shift` is watched, by the contract's word; `None` for any other shift, and while
/// a Start is still on its way to arming its watchman.
#[must_use]
pub fn watch_state(project: &Path, shift: &Shift) -> Option<&'static str> {
    if shift.role != Role::Shift || shift.state != ShiftState::Armed {
        return None;
    }
    let site = nightshift_infra::site::Site::open(project, None)
        .ok()?
        .for_shift(&shift.live_name);
    let state = if nightshift_infra::watchman_start::watching(&site).at_work() {
        "watched"
    } else if nightshift_infra::watchman_start::turned_off(&site) {
        "off"
    } else if nightshift_infra::starting::under_way(&site) {
        return None;
    } else {
        "unwatched"
    };
    Some(super::contract::value("SHIFT_WATCH", state))
}

/// The watchman of the running `shift`: the host whose sessions it starts again, which is the one
/// that works the shift, and how many minutes pass between its looks. `None` when nothing watches.
#[must_use]
pub fn watchman_of(project: &Path, shift: &Shift) -> Option<(String, u64)> {
    if shift.role != Role::Shift || shift.state != ShiftState::Armed {
        return None;
    }
    let site = Site::open(project, None).ok()?.for_shift(&shift.live_name);
    if !nightshift_infra::watchman_start::watching(&site).at_work() {
        return None;
    }
    let host = nightshift_infra::shift_records::recorded_host(&site)?;
    let minutes = nightshift_infra::shift_end::rule(&site, "watchMinutes", "NIGHTSHIFT_WATCH");
    Some((host, minutes.parse().ok()?))
}

/// Whether the runtime state of a live `shift` is damaged, so that only Reset takes it further.
#[must_use]
pub fn damaged(project: &Path, shift: &Shift) -> bool {
    shift.role == Role::Shift
        && !shift.live_name.is_empty()
        && Site::open(project, None)
            .is_ok_and(|s| nightshift_infra::stuck_state::damaged(&s.for_shift(&shift.live_name)))
}

/// Since when the running `shift` is at work in the background because the watchman brought its
/// stopped conversation back; `None` when it is not.
#[must_use]
pub fn brought_back(project: &Path, shift: &Shift) -> Option<i64> {
    if shift.role != Role::Shift || shift.state != ShiftState::Armed {
        return None;
    }
    let site = Site::open(project, None).ok()?.for_shift(&shift.live_name);
    nightshift_infra::handover::in_background(&site)
        .filter(nightshift_infra::handover::is_revival)?;
    let since = std::fs::metadata(site.path("lease")?)
        .and_then(|m| m.modified())
        .ok()?;
    since
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
}

/// Why the watchman of a shift did not arm when the app was asked to start it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotArmed {
    /// The shift has nothing to watch, or its watchman did not begin to watch.
    Because(Said),
    /// The verb that starts it did not run, or refused.
    Verb(VerbError),
}

/// Arm the watchman of the running `shift`, on the host that works it.
///
/// # Errors
/// No plugin copy serves that host, the shift has nothing to watch, or the watchman did not arm.
pub fn arm_watchman(
    project: &Path,
    shift: &Shift,
    connection: Option<&str>,
) -> Result<(), NotArmed> {
    let nothing = |why: NothingToWatch| NotArmed::Because(why.said());
    if shift.role != Role::Shift || shift.state != ShiftState::Armed {
        return Err(nothing(NothingToWatch::NotRunning));
    }
    let site = Site::open(project, None)
        .map_err(|e| nothing(NothingToWatch::Unreadable(e.to_string())))?
        .for_shift(&shift.live_name);
    if nightshift_infra::watchman_start::turned_off(&site) {
        return Err(nothing(NothingToWatch::TurnedOff));
    }
    let Some(host) = nightshift_infra::shift_records::recorded_host(&site) else {
        return Err(nothing(NothingToWatch::NobodyWorks));
    };
    // The shift's own record names the connection it was started on; a request may name another.
    let mut env = match connection {
        Some(named) => super::agents::worker_environment(&host, Some(named)),
        None => Ok(Vec::new()),
    }
    .map_err(|why| NotArmed::Because(start_watchman::not_armed(why)))?;
    env.push(("NIGHTSHIFT_SHIFT".to_owned(), shift.live_name.clone()));
    let path = project.to_string_lossy();
    let a = args(&["start-watchman", "--project", &path, "--host", &host]);
    verbs::run_accepted_for(&host, project, &a, &env, |c| c == 0)
        .map(drop)
        .map_err(|e| match e {
            VerbError::Refused { stderr, .. } if verbs::reason(&stderr).is_none() => {
                let why = start_watchman::why_not_armed(&stderr);
                NotArmed::Because(start_watchman::not_armed(why))
            }
            other => NotArmed::Verb(other),
        })
}

/// Whether `shift` can be started where it stands: it is paused, or it never started and has items
/// to do, as after a start whose agent did not come up, or evidence to add.
fn startable(shift: &Shift) -> bool {
    match shift.state {
        ShiftState::Stopped => true,
        ShiftState::NotArmed => {
            shift.count(ItemState::Open) > 0 || !shift.evidence_missing.is_empty()
        }
        ShiftState::Armed | ShiftState::Ended => false,
    }
}

/// Go on with the paused `shift`, or one that never started, in the background, on the agent its
/// list names, else the one that worked it with the model and the effort it had, unless the request
/// names another. An agent that worked it before keeps the provider connection it had.
///
/// # Errors
/// The shift runs or is over, no agent is known for it, or the start itself was refused.
pub fn resume(project: &Path, shift: &Shift, request: Resume) -> Result<Started, StartError> {
    let refused = |why: &str| StartError::Unavailable(why.to_owned());
    if shift.role != Role::Shift || shift.archive.is_some() || !startable(shift) {
        return Err(refused(
            "only a paused shift, or one that never started, can be started",
        ));
    }
    let site = Site::open(project, None)
        .map_err(|e| refused(&format!("the project's records cannot be read: {e}")))?
        .for_shift(&shift.live_name);
    let of_host = |host: String| HostSeat {
        host,
        model: None,
        effort: None,
    };
    // The shift's own list says who works it, as its owner last wrote it; its records say who did.
    let goes_on = || {
        let said = site
            .path("punch-list")
            .and_then(|list| std::fs::read_to_string(list).ok())
            .and_then(|list| Team::of(&list).coordinator?.seat);
        goes_on_with(
            said,
            nightshift_infra::shift_records::coordinator_seat(&site),
        )
        .or_else(|| shift.models.first().map(|(host, _)| of_host(host.clone())))
    };
    let as_before = || {
        let seat = goes_on()?;
        let connection = nightshift_infra::worker::connection(&site, &seat.host);
        Some((seat, connection))
    };
    let named = request.host.map(|host| (of_host(host), None));
    let Some((seat, had)) = named.or_else(as_before) else {
        return Err(refused(
            "the records do not say which agent worked this shift; choose one",
        ));
    };
    checked_start(
        project,
        &Start {
            target: Target::Shift(shift.live_name.clone()),
            host: seat.host,
            connection: request.connection.or(had),
            background: true,
            model: request.model.or(seat.model),
            effort: request.effort.or(seat.effort),
            settings: None,
            branch: None,
            branch_instruction: None,
            trust_folder: request.trust_folder,
        },
    )
}

/// Stop `shift`.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn stop(project: &Path, shift: &str, reason: Option<&str>) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let mut a = args(&["stop-shift", "--project", &path, "--shift", shift]);
    if let Some(r) = reason {
        a.extend(["--reason".to_owned(), r.to_owned()]);
    }
    verbs::run_accepted_on(shift, project, &a, |c| c == 0 || c == STOP_UNCONFIRMED).map(drop)
}

/// How archiving a shift went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filed {
    /// The shift is in the Archive, under this id.
    As(String),
    /// Something is still where it was: what, why, and the command that goes on.
    Incomplete(String),
    /// Nothing moved, because a file of the shift is open in this program, when it is known.
    Held(Option<String>),
}

/// An open item or decision of a shift: what a choice names it by, and its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOpen {
    pub id: String,
    pub title: String,
}

/// What a shift leaves open when it is archived: the unfinished items and the open decisions its
/// owner chooses about, and how many open findings go to the project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leaves {
    pub items: Vec<LeftOpen>,
    pub decisions: Vec<LeftOpen>,
    pub findings: usize,
}

/// What the owner chose about the open work of a shift to archive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// Each item by its id, with how it is closed; `None` for one that becomes a draft.
    pub items: Vec<(String, Option<Closing>)>,
    /// The decisions that stay open in the project, by id. One that is answered needs no choice.
    pub keep: Vec<String>,
}

impl Choices {
    /// The open work of `left` nothing was chosen about, as a sentence names it.
    fn missing(&self, left: &Leaves) -> Vec<String> {
        let items = left
            .items
            .iter()
            .filter(|one| !self.items.iter().any(|(id, _)| *id == one.id))
            .map(|one| format!("item {} ({})", one.title, one.id));
        let decisions = left
            .decisions
            .iter()
            .filter(|one| !self.keep.contains(&one.id))
            .map(|one| format!("decision {} ({})", one.title, one.id));
        items.chain(decisions).collect()
    }
}

/// The contract's word for how an item was closed.
#[must_use]
pub fn closing_word(closing: Closing) -> &'static str {
    let key = match closing {
        Closing::AlreadyDone => "alreadyDone",
        Closing::NotNeeded => "notNeeded",
    };
    super::contract::value("ITEM_CLOSINGS", key)
}

/// What becomes of one open item, as a request names it.
fn parse_item_choice(choice: &Value) -> Option<(String, Option<Closing>)> {
    let f = object(choice, &["id", "becomes"]).ok()?;
    let id = f.get("id")?.as_str()?.to_owned();
    let becomes = f.get("becomes")?.as_str()?;
    if becomes == super::contract::value("ITEM_BECOMES", "drafts") {
        return Some((id, None));
    }
    let closing = Closing::ALL
        .into_iter()
        .find(|c| closing_word(*c) == becomes)?;
    Some((id, Some(closing)))
}

/// A request to archive a shift, checked; an empty body chooses nothing.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_file(body: Option<&Value>) -> Result<Choices, Invalid> {
    let Some(body) = body.filter(|b| !b.is_null()) else {
        return Ok(Choices::default());
    };
    let f = object(body, &["items", "keepDecisions"])?;
    let list = |name: &str| match f.get(name) {
        None => Ok(Vec::new()),
        Some(Value::Array(all)) => Ok(all.clone()),
        Some(_) => Err(Invalid(name.into())),
    };
    let items = list("items")?
        .iter()
        .map(|choice| parse_item_choice(choice).ok_or_else(|| Invalid("items".into())))
        .collect::<Result<_, _>>()?;
    let keep = list("keepDecisions")?
        .iter()
        .map(|id| {
            id.as_str()
                .map(str::to_owned)
                .ok_or_else(|| Invalid("keepDecisions".into()))
        })
        .collect::<Result<_, _>>()?;
    Ok(Choices { items, keep })
}

/// Whether `shift` can be archived where it stands: a live shift, not an agent's, that is finished
/// or paused. One at work is stopped first.
#[must_use]
pub fn archivable(shift: &Shift) -> bool {
    shift.role == Role::Shift
        && shift.archive.is_none()
        && matches!(shift.state, ShiftState::Stopped | ShiftState::Ended)
}

/// What archiving `shift` carries to the project, read from its records the way the filing reads
/// them; `None` for a shift that cannot be archived where it stands.
///
/// # Errors
/// A record that cannot be read, so what it leaves open is unknown.
pub fn leaves(project: &Path, shift: &Shift) -> Result<Option<Leaves>, String> {
    use nightshift_domain::carry::Kind;
    if !archivable(shift) {
        return Ok(None);
    }
    let site = Site::open(project, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.display()))?
        .for_shift(&shift.live_name);
    let begun = nightshift_infra::archive_journal::of(&site, &shift.live_name).filter(|j| j.whole);
    let id = crate::verbs::archive_receipts::filing_id(&site, true, begun.as_ref());
    let source = crate::verbs::archive_final::source_of(&site, &id, &shift.live_name);
    let open = nightshift_infra::carry_forward::Shift {
        site: &site,
        id: &source,
        name: &shift.live_name,
        live: &shift.dir,
        filed: &shift.dir,
        date: "",
    }
    .open_records()
    .map_err(|e| format!("what {} leaves open cannot be read: {e}", shift.live_name))?;
    let mut left = Leaves::default();
    for one in open {
        let named = LeftOpen {
            id: one.id,
            title: one.title,
        };
        match one.kind {
            Kind::Item => left.items.push(as_shown(shift, named)),
            Kind::Decision => left.decisions.push(named),
            Kind::Snag => left.findings += 1,
        }
    }
    Ok(Some(left))
}

/// The open item `one` with the title the shift's page shows, which leaves out its number.
fn as_shown(shift: &Shift, one: LeftOpen) -> LeftOpen {
    match shift.items.iter().find(|item| item.id == one.id) {
        Some(item) => LeftOpen {
            title: item.title.clone(),
            ..one
        },
        None => one,
    }
}

/// The `ns` arguments that close the items `choices` closes, of those still open in `left`.
fn close_args(choices: &Choices, left: &Leaves) -> Vec<String> {
    choices
        .items
        .iter()
        .filter(|(id, _)| left.items.iter().any(|one| one.id == *id))
        .filter_map(|(id, closing)| Some(format!("{id}={}", (*closing)?.key())))
        .flat_map(|closing| ["--close".to_owned(), closing])
        .collect()
}

/// Archive the finished or paused `shift` whole, once `choices` say what becomes of each item and
/// decision it leaves open.
///
/// # Errors
/// The shift is at work, an agent's or archived already, something open has no choice or cannot be
/// read, no plugin is installed, or the verb refused.
pub fn file(project: &Path, shift: &Shift, choices: &Choices) -> Result<Filed, VerbError> {
    let refused = |stderr: String| VerbError::Refused { code: None, stderr };
    if !archivable(shift) {
        let why = match shift.state {
            _ if shift.role != Role::Shift => "only a shift is archived, never one of its agents",
            _ if shift.archive.is_some() => "the shift is in the Archive already",
            ShiftState::Armed => "the shift is at work; stop it first",
            _ => "only a finished or paused shift is archived",
        };
        return Err(refused(format!("refuse archive {why}")));
    }
    let left = leaves(project, shift)
        .map_err(|why| refused(format!("refuse archive {why}")))?
        .unwrap_or_default();
    let missing = choices.missing(&left);
    if !missing.is_empty() {
        return Err(refused(format!(
            "refuse archive nothing was moved: first choose what becomes of {}",
            missing.join("; ")
        )));
    }
    let path = project.to_string_lossy();
    let filed = || -> Vec<(String, String)> {
        let all = super::shifts::all(project).unwrap_or_else(|e| {
            eprintln!("ns ui: the filed shifts of {path} cannot be listed: {e:?}");
            Vec::new()
        });
        all.into_iter()
            .filter(|s| s.archive.is_some() && s.role == Role::Shift)
            .map(|s| (s.id, s.live_name))
            .collect()
    };
    let before = filed();
    let verb = crate::verbs::archive_receipts::VERB;
    let mut a = args(&[
        verb,
        "--project",
        &path,
        "--shift",
        &shift.live_name,
        "--carry-forward",
    ]);
    a.extend(close_args(choices, &left));
    let ran = verbs::run(project, &a, &[])?;
    let said: Vec<&str> = ran
        .stderr
        .lines()
        .map(|l| {
            l.strip_prefix(verb)
                .map_or(l, |l| l.trim_start_matches(": "))
        })
        .map(|l| l.strip_prefix("incomplete: ").unwrap_or(l).trim())
        .filter(|l| !l.is_empty())
        .collect();
    let said = said.join("\n");
    match ran.code {
        // Its id names its place in the Archive now: the one that was not there before, else the one
        // an earlier copy of its closed records already had.
        Some(0) => {
            let now = filed();
            let new = now.iter().find(|one| !before.contains(one));
            let same = || now.iter().find(|(_, name)| *name == shift.live_name);
            let id = new.or_else(same).map(|(id, _)| id);
            Ok(Filed::As(id.unwrap_or(&shift.id).clone()))
        }
        Some(c) if c == i32::from(crate::verbs::archive_final::INCOMPLETE) => {
            eprintln!(
                "ns ui: filing {} in {path} is incomplete: {said}",
                shift.live_name
            );
            Ok(Filed::Incomplete(said))
        }
        Some(c) if c == i32::from(crate::verbs::archive_final::HELD) => {
            eprintln!(
                "ns ui: filing {} in {path} moved nothing: {said}",
                shift.live_name
            );
            let by = crate::verbs::archive_final::held_by(&ran.stdout);
            Ok(Filed::Held(by.filter(|program| !program.is_empty())))
        }
        code => {
            eprintln!(
                "ns ui: filing {} in {path} was refused (exit {code:?}): {said}",
                shift.live_name
            );
            Err(VerbError::Refused {
                code,
                stderr: format!("refuse archive {said}"),
            })
        }
    }
}

/// When the running `shift` stops, in seconds since the epoch; `None` for one with no deadline, for
/// one not at work and for an agent, whose shift keeps the deadline.
#[must_use]
pub fn deadline(project: &Path, shift: &Shift) -> Option<i64> {
    if shift.role != Role::Shift || shift.state != ShiftState::Armed {
        return None;
    }
    let site = Site::open(project, None).ok()?.for_shift(&shift.live_name);
    nightshift_infra::fence::deadline_file(&site)
}

/// A later deadline for a shift, as a request's body asks for it: `hours` to add, or `until` as a
/// time with its offset or an epoch in text.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_extend(body: &Value) -> Result<Vec<String>, Invalid> {
    let f = object(body, &["hours", "until"])?;
    match (f.get("hours"), f.get("until")) {
        (Some(hours), None) => hours
            .as_u64()
            .filter(|n| *n > 0)
            .map(|n| vec!["--hours".to_owned(), n.to_string()])
            .ok_or(Invalid("hours".into())),
        (None, Some(Value::String(until)))
            if nightshift_infra::clock::parse_moment(until).is_ok() =>
        {
            Ok(vec!["--until".to_owned(), until.clone()])
        }
        _ => Err(Invalid("until".into())),
    }
}

/// One rule's change, as a request's body asks for it: `rule`, its `value` or `unset`, and the
/// `scope`, `shift` or `project`.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_rule(body: &Value) -> Result<Vec<String>, Invalid> {
    let f = object(body, &["rule", "value", "unset", "scope"])?;
    let text = |name: &str| match f.get(name) {
        Some(Value::String(s)) if !s.is_empty() && !s.starts_with("--") => Ok(s.clone()),
        _ => Err(Invalid(name.into())),
    };
    let rule = text("rule")?;
    let value = match (f.get("value"), f.get("unset")) {
        (None, Some(Value::Bool(true))) => "--unset".to_owned(),
        (Some(Value::String(s)), None) if !s.starts_with("--") && !s.contains('\0') => s.clone(),
        (Some(other), None) if !other.is_string() => other.to_string(),
        _ => return Err(Invalid("value".into())),
    };
    let scope = text("scope")?;
    if !["shift", "project"].contains(&scope.as_str()) {
        return Err(Invalid("scope".into()));
    }
    Ok(vec![rule, value, "--scope".to_owned(), scope])
}

/// What became of a change of a shift's deadline or rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    Made,
    /// It waits in the app for the person's click.
    Waiting(Box<InApp>),
}

/// Why a change was neither made nor asked about.
#[derive(Debug)]
pub enum ChangeError {
    /// Only the person's own click makes it: no shift it reaches is armed, so nothing waits.
    NotByPerson,
    Verb(VerbError),
}

fn change_refused(verb: &str, why: &str) -> VerbError {
    VerbError::Refused {
        code: None,
        stderr: format!("refuse {verb} {why}"),
    }
}

/// The command `verb` with `change` on `shift`, as its records name it.
fn change_call(shift: &str, verb: &str, change: &[String]) -> Vec<String> {
    let mut call = vec![verb.to_owned()];
    call.extend(change.iter().cloned());
    call.extend(args(&["--shift", shift]));
    call
}

/// Run one of the owner's two commands on `shift`. The person's click, `by_person`, is its
/// proof; asked for by anyone else, the change waits for that click, shown with the shift.
///
/// # Errors
/// Nothing waits without an armed shift; no plugin; or the change cannot be made, with its reason.
pub fn change(
    project: &Path,
    shift: &str,
    verb: &str,
    change: &[String],
    by_person: bool,
) -> Result<Changed, ChangeError> {
    let call = change_call(shift, verb, change);
    if by_person {
        return make(project, shift, &call, "the owner changed it in the app")
            .map(|()| Changed::Made)
            .map_err(ChangeError::Verb);
    }
    let refused = |why: String| ChangeError::Verb(change_refused(verb, &why));
    let asked = crate::verbs::owner_change(&call, project)
        .map_err(refused)?
        .ok_or(ChangeError::NotByPerson)?;
    if asked.settled {
        return Ok(Changed::Made);
    }
    Site::open(project, None)
        .map_err(|e| refused(e.to_string()))
        .and_then(|site| {
            owner_request::wait_in_app(&site, shift, &call, &asked)
                .map_err(|e| refused(format!("the change could not be put to the owner: {e}")))
        })
        .map(|waiting| Changed::Waiting(Box::new(waiting)))
}

/// The changes that wait for the person's click with `shift`.
#[must_use]
pub fn waiting_changes(project: &Path, shift: &str) -> Vec<InApp> {
    let Ok(site) = Site::open(project, None) else {
        return Vec::new();
    };
    let mut all = owner_request::waiting_in_app(&site);
    all.retain(|w| w.shift == shift);
    all
}

/// The person accepts the waiting change `id` of `shift`, or turns it down; false when it
/// no longer waits.
///
/// # Errors
/// The records could not be written, or the change could not be made and still waits.
pub fn answer_change(
    project: &Path,
    shift: &str,
    id: &str,
    accept: bool,
) -> Result<bool, VerbError> {
    let failed = |why: String| change_refused("change", &why);
    let site = Site::open(project, None).map_err(|e| failed(e.to_string()))?;
    let found = owner_request::answered_in_app(&site, shift, id)
        .map_err(|e| failed(format!("the waiting change could not be read: {e}")))?;
    let Some(waiting) = found else {
        return Ok(false);
    };
    if accept {
        let mut call = vec![waiting.verb.clone()];
        call.extend(waiting.args.iter().cloned());
        let said = format!(
            "confirmed: the owner was asked in the app \"{}\" and accepted",
            waiting.waiting.question
        );
        if let Err(refused) = make(project, shift, &call, &said) {
            // What kept it from being made may pass, so the person can accept it again.
            if let Err(e) = owner_request::put_in_app(&site, &waiting) {
                eprintln!("ns ui: the change was not made, and no longer waits: {e}");
            }
            return Err(refused);
        }
    }
    Ok(true)
}

/// Run `call` on `shift`, the person's click being its proof, as `said` puts it.
fn make(project: &Path, shift: &str, call: &[String], said: &str) -> Result<(), VerbError> {
    let verb = call.first().map_or("", String::as_str);
    let refused = |why: &str| change_refused(verb, why);
    let asked = crate::verbs::owner_change(call, project).map_err(|why| refused(&why))?;
    if let Some(asked) = asked {
        Site::open(project, None)
            .map_err(|e| e.to_string())
            .and_then(|site| {
                owner_request::clicked(&site, &asked.change, said).map_err(|e| e.to_string())
            })
            .map_err(|e| refused(&format!("the request could not be recorded: {e}")))?;
    }
    let mut a = call.to_vec();
    a.extend(args(&["--project", &project.to_string_lossy()]));
    verbs::run_accepted_on(shift, project, &a, |c| c == 0)
        .map(drop)
        .map_err(|e| match e {
            VerbError::Refused { stderr, .. } if verbs::reason(&stderr).is_none() => {
                let why = stderr.trim();
                refused(why.strip_prefix(&format!("{verb}: ")).unwrap_or(why))
            }
            other => other,
        })
}

/// Send `shift` a message.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn message(project: &Path, shift: &str, text: &str) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let a = args(&[
        "send-message",
        "--project",
        &path,
        "--shift",
        shift,
        "--text",
        text,
    ]);
    verbs::run_accepted_on(shift, project, &a, |c| c == 0).map(drop)
}

/// One review action on a finished item's receipt, as a request's body asks for it: `comment`
/// (with `kind`, `on` and `text`), `accept`, or `send-back` (with `reason`, and `to`, `plan` and
/// `place` for where its revision goes). `by` names who acts; left out, the person's own name does.
///
/// # Errors
/// The field that is not what the action takes.
pub fn parse_review(body: &Value) -> Result<Vec<String>, Invalid> {
    let f = object(
        body,
        &[
            "action", "kind", "on", "text", "reason", "to", "plan", "place", "by",
        ],
    )?;
    let text = |key: &str, required: bool| -> Result<Option<String>, Invalid> {
        match f.get(key) {
            None if !required => Ok(None),
            Some(Value::String(t)) if !t.contains('\0') && (!required || !t.trim().is_empty()) => {
                Ok(Some(t.clone()))
            }
            _ => Err(Invalid(key.into())),
        }
    };
    let mut out = Vec::new();
    let mut flag = |name: &str, value: Option<String>| {
        if let Some(v) = value {
            out.extend([name.to_owned(), v]);
        }
    };
    let action = text("action", true)?.unwrap_or_default();
    match action.as_str() {
        "comment" => {
            flag("--kind", text("kind", true)?);
            flag("--on", text("on", false)?);
            flag("--text", text("text", true)?);
        }
        "accept" => {}
        "send-back" => {
            flag("--reason", text("reason", true)?);
            flag("--to", text("to", false)?);
            flag("--plan", text("plan", false)?);
            if let Some(place) = f.get("place") {
                let n = place
                    .as_u64()
                    .filter(|n| *n > 0)
                    .ok_or(Invalid("place".into()))?;
                flag("--place", Some(n.to_string()));
            }
        }
        _ => return Err(Invalid("action".into())),
    }
    flag("--by", text("by", false)?);
    out.insert(0, action);
    Ok(out)
}

/// A person's choice among an item's candidates: the candidate taken, the candidates whose parts go
/// with it, and the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub take: u64,
    pub with: Vec<u64>,
    pub why: String,
}

/// The choice a request's body makes.
///
/// # Errors
/// The field that is missing or not what it should be.
pub fn parse_choice(body: &Value) -> Result<Choice, Invalid> {
    let f = body.as_object().ok_or_else(|| Invalid("body".into()))?;
    if let Some(other) = f
        .keys()
        .find(|k| !["take", "with", "why"].contains(&k.as_str()))
    {
        return Err(Invalid(other.clone()));
    }
    let candidate = |v: &Value| v.as_u64().filter(|n| (1..=999).contains(n));
    let take = f
        .get("take")
        .and_then(candidate)
        .ok_or_else(|| Invalid("take".into()))?;
    let with = match f.get("with") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(all)) => all
            .iter()
            .map(|v| candidate(v).filter(|n| *n != take))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| Invalid("with".into()))?,
        Some(_) => return Err(Invalid("with".into())),
    };
    let why = f
        .get("why")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .ok_or_else(|| Invalid("why".into()))?;
    Ok(Choice {
        take,
        with,
        why: why.to_owned(),
    })
}

/// Record a person's choice among the candidates of the item `item` of `shift`.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn choose_candidate(
    project: &Path,
    shift: &str,
    item: &str,
    choice: &Choice,
) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let mut a = args(&[
        "competition",
        "judge",
        "--project",
        &path,
        "--shift",
        shift,
        "--item",
        item,
        "--by",
        "the person",
        "--candidate",
        &choice.take.to_string(),
        "--why",
        &choice.why,
    ]);
    if !choice.with.is_empty() {
        let with: Vec<String> = choice.with.iter().map(u64::to_string).collect();
        a.extend(["--with".to_owned(), with.join(",")]);
    }
    verbs::run_accepted_on(shift, project, &a, |c| c == 0).map(drop)
}

/// Do one review action on the item `item` of `shift`.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn review(project: &Path, shift: &str, item: &str, action: &[String]) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let mut a = args(&["review"]);
    a.push(action.first().cloned().unwrap_or_default());
    a.extend(args(&[
        "--project",
        &path,
        "--shift",
        shift,
        "--item",
        item,
    ]));
    a.extend(action.iter().skip(1).cloned());
    verbs::run_accepted_on(shift, project, &a, |c| c == 0).map(drop)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use std::path::Path;

    use super::{
        parse_extend, parse_message, parse_rule, parse_start, parse_stop, start_args, Invalid,
        Target,
    };

    #[test]
    fn a_start_names_a_plan_and_a_host_and_nothing_else() {
        assert_eq!(
            parse_start(&json!({ "plan": "label-the-folders", "host": "claude" }))
                .unwrap()
                .target,
            Target::Plan("label-the-folders".into())
        );
        assert_eq!(
            parse_start(&json!({ "plan": "../x", "host": "claude" })),
            Err(Invalid("plan".into()))
        );
        assert_eq!(
            parse_start(&json!({ "plan": "p", "host": "claude", "branch": 1 })),
            Err(Invalid("branch".into()))
        );
        assert_eq!(
            parse_start(&json!({ "plan": "p", "host": "claude", "extra": 1 })),
            Err(Invalid("extra".into()))
        );
    }

    #[test]
    fn a_folder_is_trusted_only_when_the_person_says_so_and_the_agent_asks() {
        let ends = |body| {
            start_args(Path::new("/work"), &parse_start(&body).unwrap())
                .ends_with(&["--".to_owned(), "--trust".to_owned()])
        };
        assert!(ends(
            json!({ "plan": "p", "host": "cursor", "trustFolder": true })
        ));
        assert!(!ends(json!({ "plan": "p", "host": "cursor" })));
        assert!(!ends(
            json!({ "plan": "p", "host": "codex", "trustFolder": true })
        ));
        assert_eq!(
            parse_start(&json!({ "plan": "p", "host": "cursor", "trustFolder": "yes" })),
            Err(Invalid("trustFolder".into()))
        );
    }

    #[test]
    fn a_click_asks_for_one_length_or_one_rule() {
        let words = |list: &[&str]| -> Vec<String> { list.iter().map(|w| (*w).into()).collect() };
        assert_eq!(
            parse_extend(&json!({ "hours": 12 })),
            Ok(words(&["--hours", "12"]))
        );
        assert!(parse_extend(&json!({ "hours": 0 })).is_err());
        assert!(parse_extend(&json!({ "until": "later" })).is_err());
        assert!(parse_extend(&json!({ "hours": 1, "until": "2026-12-20T18:00Z" })).is_err());
        assert_eq!(
            parse_rule(&json!({ "rule": "stallMax", "value": 4, "scope": "shift" })),
            Ok(words(&["stallMax", "4", "--scope", "shift"]))
        );
        assert_eq!(
            parse_rule(&json!({ "rule": "stallMax", "unset": true, "scope": "project" })),
            Ok(words(&["stallMax", "--unset", "--scope", "project"]))
        );
        assert_eq!(
            parse_rule(&json!({ "rule": "stallMax", "value": 4, "scope": "all" })),
            Err(Invalid("scope".into()))
        );
    }

    #[test]
    fn a_stop_reason_and_a_message_are_one_clean_text() {
        assert_eq!(parse_stop(None), Ok(None));
        assert_eq!(parse_stop(Some(&json!({}))), Ok(None));
        assert_eq!(
            parse_stop(Some(&json!({ "reason": "a\nb" }))),
            Err(Invalid("reason".into()))
        );
        assert_eq!(
            parse_message(&json!({ "text": " " })),
            Err(Invalid("text".into()))
        );
        assert_eq!(parse_message(&json!({ "text": "hi" })), Ok("hi".into()));
        // The person's words are theirs at any length; only a line break ends a reason.
        let long = "word ".repeat(20_000);
        assert_eq!(parse_message(&json!({ "text": long })), Ok(long.clone()));
        let reason = "why ".repeat(500);
        assert_eq!(
            parse_stop(Some(&json!({ "reason": reason }))),
            Ok(Some(reason.clone()))
        );
    }
}
