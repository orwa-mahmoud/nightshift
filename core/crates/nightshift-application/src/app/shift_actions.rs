//! Starting a plan, stopping a shift and messaging it, checked and then done by the plugin's own
//! `start-shift`, `stop-shift` and `send-message`.

mod changing;
mod closing;
mod deleting;
mod filing;
mod reviewing;
mod watching;

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use crate::host::hosts;
use crate::project::site::Site;
use crate::record::said::Said;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::punch::ItemState;
use nightshift_domain::shift_records::ShiftState;
use nightshift_domain::team::Team;
use regex::Regex;
use serde_json::{Map, Value};

use super::shifts::{Role, Shift};
use super::verbs;
use super::verbs::VerbError;
use crate::verbs::start_shift::goes_on_with;

pub use changing::{
    answer_change, change, deadline, parse_extend, parse_rule, waiting_changes, ChangeError,
    Changed,
};
pub use closing::{mark, parse_take_back, take_back};
pub use deleting::{delete, parse_delete, preview, preview_json};
pub use filing::{
    archivable, closing_word, file, leaves, parse_file, Choices, Filed, Leaves, LeftOpen,
};
pub use reviewing::{choose_candidate, parse_choice, parse_review, review, Choice};
pub use watching::{
    arm_watchman, brought_back, damaged, parse_watch, watch_state, watchman_of, NotArmed,
};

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
            "worktrees" => {
                "a list of a worktree's path with whether it stays, and what may be done when it goes: programs, commits and approval; or the paths of the worktrees to delete"
            }
            "keepDecisions" => "a list of the ids of the decisions to keep open in the project",
            "takeBack" => "true to take back the owner's mark, or false to mark the item",
            "name" => "the shift's folder name, typed to confirm the delete",
            "uncommitted" => "the paths of the worktrees whose uncommitted work may go",
            "branches" => "the names of the branches to delete",
            "shownUncommitted" => {
                "a list of a worktree's path with the uncommitted files the window showed"
            }
            "host" | "connection" | "model" | "effort" => "a name as `ns hosts` prints it",
            "profile" => "a profile key from the catalog, or null for no profile",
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
    /// What Start was told of a profile: left out, none, or a catalog key to copy.
    pub profile: ProfileAsk,
}

/// What a start request says of a profile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ProfileAsk {
    /// The field was left out: start the plan as it stands.
    #[default]
    Unset,
    /// No profile: none is laid over the shift, and what the owner set on the plan itself stays.
    None,
    /// Copy this catalog entry into the plan, then start.
    Key(String),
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
            "profile",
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
        profile: profile_of(&f)?,
    })
}

/// The profile a start request names.
fn profile_of(fields: &Map<String, Value>) -> Result<ProfileAsk, Invalid> {
    match fields.get("profile") {
        None => Ok(ProfileAsk::Unset),
        Some(Value::Null) => Ok(ProfileAsk::None),
        Some(Value::String(s)) => {
            let key = s.trim();
            if key.is_empty() || key.contains('\0') {
                Err(Invalid("profile".into()))
            } else {
                Ok(ProfileAsk::Key(key.to_owned()))
            }
        }
        Some(_) => Err(Invalid("profile".into())),
    }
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

/// An order to stop a shift or one of its agents.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StopOrder {
    pub reason: Option<String>,
    /// Whether what runs is cut off, where a running command is left to finish otherwise.
    pub now: bool,
}

/// A stop request's reason, checked; an empty body names none.
///
/// # Errors
/// The field that cannot take its value.
pub fn parse_stop(body: Option<&Value>) -> Result<StopOrder, Invalid> {
    let Some(body) = body.filter(|b| !b.is_null()) else {
        return Ok(StopOrder::default());
    };
    let f = object(body, &["reason", "now"])?;
    let reason = match f.get("reason") {
        None => None,
        Some(Value::String(r)) if !r.trim().is_empty() && !r.contains(['\r', '\n', '\0']) => {
            Some(r.clone())
        }
        Some(_) => return Err(Invalid("reason".into())),
    };
    let now = match f.get("now") {
        None => false,
        Some(Value::Bool(now)) => *now,
        Some(_) => return Err(Invalid("now".into())),
    };
    Ok(StopOrder { reason, now })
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
    /// Why the start was not signed, when it still stands.
    pub warning: Option<String>,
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
    let ran = verbs::ran_for(&request.host, project, &start_args(project, request), env)?;
    let warning = crate::attestation::warning_in(&ran.stderr);
    let stdout = verbs::accepted(project, &start_args(project, request), ran, |c| c == 0)?;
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
    Ok(Started {
        shift,
        unwatched,
        warning,
    })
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

/// Copies the profile a start named into the waiting plan, when the plan has none of its own,
/// and puts that profile's skills on the Coordinator's line. Left out starts the plan as it
/// stands. `null` lays no profile over the shift: when a copy or a name lies in the plan, it is
/// taken off, and what the owner set on the plan itself stays. A plan that already has a profile
/// ignores a key. Returns what `null` took off, so a start that fails can put it back.
///
/// # Errors
/// The plan is not there, the profile is not in the catalog, or the copy or the plan's list
/// cannot be written.
pub fn keep_profile_for_start(
    project: &Path,
    plan: &str,
    asked: &ProfileAsk,
) -> Result<Option<(PathBuf, crate::rules::profile::OwnHeld)>, StartError> {
    if matches!(asked, ProfileAsk::Unset) {
        return Ok(None);
    }
    let refused = |why: String| StartError::Unavailable(why);
    let site = Site::open(project, None)
        .map_err(|e| refused(format!("the project's records cannot be read: {e}")))?;
    let waiting = crate::planning::plans::named(&site, plan).map_err(refused)?;
    if matches!(asked, ProfileAsk::None) {
        let held = crate::rules::profile::take_own_off(&waiting.dir).map_err(refused)?;
        return Ok(held.map(|own| (waiting.dir, own)));
    }
    let ProfileAsk::Key(key) = asked else {
        return Ok(None);
    };
    if crate::planning::plan_choice::profile(&site, &waiting.key).is_some()
        || crate::rules::profile::read_copy(&waiting.dir)
            .map_err(refused)?
            .is_some()
    {
        return Ok(None);
    }
    crate::planning::plan_choice::choose_profile(&site, &waiting.key, Some(key))
        .map_err(refused)?;
    crate::planning::plan_choice::take_profile_gates(&site, &waiting.key).map_err(refused)?;
    Ok(None)
}

/// Start the plan once its agent is known to start a shift, with the environment its
/// connection needs; the shift it became.
///
/// # Errors
/// The agent or its connection cannot start a shift, the profile cannot be copied, or the verb
/// did not start it.
pub fn checked_start(
    project: &Path,
    request: &Start,
    by_person: bool,
) -> Result<Started, StartError> {
    if let Some(name) = &request.branch {
        if let Some(wrong) = branch_problem(project, name).map_err(StartError::Unavailable)? {
            return Err(StartError::Branch(wrong));
        }
    }
    if let Some(why) = crate::host_registry::worker_unavailable(&request.host) {
        return Err(StartError::Unavailable(why));
    }
    let mut env = super::agents::worker_environment(&request.host, request.connection.as_deref())
        .map_err(StartError::Unavailable)?;
    env.extend(crate::attestation::app_env(by_person));
    let taken = if let Target::Plan(plan) = &request.target {
        keep_profile_for_start(project, plan, &request.profile)?
    } else {
        None
    };
    match start(project, request, &env) {
        Ok(started) => Ok(started),
        Err(e) => {
            if let Some((folder, held)) = taken {
                if let Err(why) = crate::rules::profile::put_own_back(&folder, &held) {
                    eprintln!("ns ui: the plan's profile was not put back: {why}");
                }
            }
            Err(match &e {
                VerbError::Refused { stderr, .. }
                    if hosts::trust_asked(&request.host, stderr).is_some() =>
                {
                    StartError::Untrusted
                }
                _ => StartError::Verb(e),
            })
        }
    }
}

/// Whether `shift` can be started where it stands: it is paused, or it never started and has items
/// to do, as after a start whose agent did not come up, or evidence to add.
fn startable(shift: &Shift) -> bool {
    match shift.state {
        // Whoever works on it still leaves first.
        ShiftState::Stopped => shift.stopping.is_empty(),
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
pub fn resume(
    project: &Path,
    shift: &Shift,
    request: Resume,
    by_person: bool,
) -> Result<Started, StartError> {
    let refused = |why: &str| StartError::Unavailable(why.to_owned());
    if !shift.stopping.is_empty() {
        return Err(refused(
            "the shift is still stopping: it can go on once everyone who works on it has left",
        ));
    }
    if shift.role != Role::Shift || shift.archive.is_some() || !startable(shift) {
        return Err(refused(
            "only a paused shift, or one that never started, can be started",
        ));
    }
    let site = Site::open(project, None)
        .map_err(|e| refused(&format!("the project's records cannot be read: {e}")))?
        .for_shift(&shift.live_name);
    let of_host = |host: String| Seat::legacy(&host, None, None);
    // The shift's own list says who works it, as its owner last wrote it; its records say who did.
    let goes_on = || {
        let said = site
            .path("punch-list")
            .and_then(|list| crate::shift::punch_file::read(&list).ok())
            .and_then(|list| Team::of(&list).coordinator?.seat);
        goes_on_with(said, crate::shift::shift_records::coordinator_seat(&site))
            .or_else(|| shift.models.first().map(|ran| of_host(ran.host.clone())))
    };
    let as_before = || {
        let seat = goes_on()?;
        let connection = seat
            .connection
            .clone()
            .or_else(|| crate::crew::worker::connection(&site, &seat.host));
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
            profile: ProfileAsk::Unset,
        },
        by_person,
    )
}

/// Stop `shift`; an empty name is the one shift an early version kept.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn stop(project: &Path, shift: &str, order: &StopOrder) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let mut a = args(&["stop-shift", "--project", &path]);
    if !shift.is_empty() {
        a.extend(args(&["--shift", shift]));
    }
    if let Some(r) = &order.reason {
        a.extend(["--reason".to_owned(), r.clone()]);
    }
    if order.now {
        a.push("--now".to_owned());
    }
    verbs::run_accepted_on(shift, project, &a, |c| c == 0 || c == STOP_UNCONFIRMED).map(drop)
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use std::path::Path;

    use super::{
        parse_extend, parse_message, parse_rule, parse_start, parse_stop, start_args, Invalid,
        ProfileAsk, StopOrder, Target,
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
        assert_eq!(
            parse_start(&json!({ "plan": "p", "host": "claude" }))
                .unwrap()
                .profile,
            ProfileAsk::Unset
        );
        assert_eq!(
            parse_start(&json!({ "plan": "p", "host": "claude", "profile": null }))
                .unwrap()
                .profile,
            ProfileAsk::None
        );
        assert_eq!(
            parse_start(&json!({ "plan": "p", "host": "claude", "profile": "no-push" }))
                .unwrap()
                .profile,
            ProfileAsk::Key("no-push".into())
        );
        assert_eq!(
            parse_start(&json!({ "plan": "p", "host": "claude", "profile": "" })),
            Err(Invalid("profile".into()))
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
        assert_eq!(parse_stop(None), Ok(StopOrder::default()));
        assert_eq!(
            parse_stop(Some(&json!({ "now": true }))),
            Ok(StopOrder {
                reason: None,
                now: true
            })
        );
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
            Ok(StopOrder {
                reason: Some(reason.clone()),
                now: false
            })
        );
    }
}
