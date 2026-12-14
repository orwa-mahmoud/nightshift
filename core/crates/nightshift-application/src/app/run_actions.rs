//! Starting a plan, stopping a shift and messaging it, checked and then done by the plugin's own
//! `start-run`, `stop-shift` and `send-message`.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::verbs::{self, VerbError};

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]*$").expect("compiles"));
static HOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9-]*$").expect("compiles"));
static BRANCH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._/-]*$").expect("compiles"));
/// The longest name an option takes.
const NAME_MAX: usize = 200;
/// `stop-shift` exits 2 when it wrote the stop-work order but could not confirm the watchman; the
/// order is on disk, which is what was asked.
const STOP_UNCONFIRMED: i32 = 2;
/// The line `start-run` prints once the run's folder exists.
const STARTED_PREFIX: &str = "ok run ";

/// A field of a request that cannot take its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub String);

/// A checked request to start a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub plan: String,
    pub host: String,
    /// The provider connection the worker starts on; `None` is the host's default one.
    pub connection: Option<String>,
    pub background: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub settings: Option<String>,
    pub branch: Option<String>,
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
        ],
    )?;
    let text = |name: &str, pattern: &Regex| match f.get(name) {
        Some(Value::String(s)) if pattern.is_match(s) => Ok(s.clone()),
        _ => Err(Invalid(name.into())),
    };
    let background = match f.get("background") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(Invalid("background".into())),
    };
    Ok(Start {
        plan: text("plan", &NAME)?,
        host: text("host", &HOST)?,
        connection: match f.get("connection") {
            None | Some(Value::Null) => None,
            Some(Value::String(c)) if nightshift_domain::agent_identity::connection_id_ok(c) => {
                Some(c.clone())
            }
            Some(_) => return Err(Invalid("connection".into())),
        },
        background,
        model: match f.get("model") {
            None => None,
            Some(Value::String(m)) if nightshift_domain::worker_choice::name_ok(m) => {
                Some(m.clone())
            }
            Some(_) => return Err(Invalid("model".into())),
        },
        effort: optional_name(&f, "effort", &NAME)?,
        settings: optional_name(&f, "settings", &NAME)?,
        branch: optional_name(&f, "branch", &BRANCH)?,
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

/// Start the plan; the started run's name.
///
/// # Errors
/// No plugin, or the verb refused or printed no run.
pub fn start(
    project: &Path,
    request: &Start,
    env: &[(String, String)],
) -> Result<String, VerbError> {
    let path = project.to_string_lossy();
    let mut a = args(&[
        "start-run",
        "--project",
        &path,
        "--plan",
        &request.plan,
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
    ] {
        if let Some(v) = v {
            a.extend([flag.to_owned(), v.clone()]);
        }
    }
    let stdout = verbs::run_accepted(project, &a, env, |c| c == 0)?;
    stdout
        .lines()
        .find_map(|l| {
            l.strip_prefix(STARTED_PREFIX)
                .map(str::trim)
                .filter(|n| !n.is_empty())
        })
        .map(str::to_owned)
        .ok_or_else(|| {
            eprintln!(
                "ns ui: start-run in {} printed no run name",
                project.display()
            );
            VerbError::Refused {
                code: Some(0),
                stderr: String::new(),
            }
        })
}

/// Why a checked start did not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// The request's agent or connection cannot start a worker, in words a person reads.
    Unavailable(String),
    /// The project's plan room is open, and a shift never starts over it.
    PlanRoomOpen,
    /// The verb did not start it.
    Verb(VerbError),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(why) => f.write_str(why),
            Self::PlanRoomOpen => {
                f.write_str("the plan room is open, and a shift never starts over it")
            }
            Self::Verb(VerbError::PluginMissing) => {
                f.write_str("no Nightshift plugin with a core is installed")
            }
            Self::Verb(VerbError::Refused { code, stderr }) => {
                let code =
                    code.map_or_else(|| "no exit status".to_owned(), |c| format!("exit {c}"));
                let said = stderr.trim();
                if said.is_empty() {
                    write!(f, "ns start-run refused ({code})")
                } else {
                    write!(f, "ns start-run refused ({code}): {said}")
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
    let site = nightshift_infra::site::Site::open(project, None).map_err(|e| e.to_string())?;
    if !nightshift_infra::plan_room::is_open(&site) {
        return Ok(false);
    }
    nightshift_infra::plan_room::leave(&site, "left it in the app")
        .map(|()| true)
        .map_err(|e| format!("leaving the plan room of {}: {e}", project.display()))
}

/// Start the plan once its agent is known to start a worker, with the environment its
/// connection needs; the started run's name.
///
/// # Errors
/// The agent or its connection cannot start a worker, or the verb did not start it.
pub fn checked_start(project: &Path, request: &Start) -> Result<String, StartError> {
    if nightshift_infra::site::Site::open(project, None)
        .is_ok_and(|site| nightshift_infra::plan_room::is_open(&site))
    {
        return Err(StartError::PlanRoomOpen);
    }
    if let Some(why) = crate::host_registry::worker_unavailable(&request.host) {
        return Err(StartError::Unavailable(why));
    }
    let env = super::agents::environment_for(&request.host, request.connection.as_deref())
        .map_err(StartError::Unavailable)?;
    start(project, request, &env).map_err(StartError::Verb)
}

/// Stop the shift `run`.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn stop(project: &Path, run: &str, reason: Option<&str>) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let mut a = args(&["stop-shift", "--project", &path, "--run", run]);
    if let Some(r) = reason {
        a.extend(["--reason".to_owned(), r.to_owned()]);
    }
    verbs::run_accepted(project, &a, &[], |c| c == 0 || c == STOP_UNCONFIRMED).map(drop)
}

/// Send the shift `run` a message.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn message(project: &Path, run: &str, text: &str) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let a = args(&[
        "send-message",
        "--project",
        &path,
        "--run",
        run,
        "--text",
        text,
    ]);
    verbs::run_accepted(project, &a, &[], |c| c == 0).map(drop)
}

/// One review action on a finished item's receipt, as a request's body asks for it: `comment`
/// (with `kind`, `on` and `text`), `accept`, or `send-back` (with `reason`, and `to`, `plan` and
/// `place` for where its revision goes). `by` names who acts; left out, the Git user name does.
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

/// A person's choice among an item's attempts: the attempt taken, the attempts whose parts go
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
    let lane = |v: &Value| v.as_u64().filter(|n| (1..=999).contains(n));
    let take = f
        .get("take")
        .and_then(lane)
        .ok_or_else(|| Invalid("take".into()))?;
    let with = match f.get("with") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(all)) => all
            .iter()
            .map(|v| lane(v).filter(|n| *n != take))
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

/// Record a person's choice among the attempts at the item `item` of the run `run`.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn choose_attempt(
    project: &Path,
    run: &str,
    item: &str,
    choice: &Choice,
) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let mut a = args(&[
        "attempts",
        "judge",
        "--project",
        &path,
        "--run",
        run,
        "--item",
        item,
        "--by",
        "the person",
        "--take",
        &choice.take.to_string(),
        "--why",
        &choice.why,
    ]);
    if !choice.with.is_empty() {
        let with: Vec<String> = choice.with.iter().map(u64::to_string).collect();
        a.extend(["--with".to_owned(), with.join(",")]);
    }
    verbs::run_accepted(project, &a, &[], |c| c == 0).map(drop)
}

/// Do one review action on the item `item` of the run `run`.
///
/// # Errors
/// No plugin, or the verb refused.
pub fn review(project: &Path, run: &str, item: &str, action: &[String]) -> Result<(), VerbError> {
    let path = project.to_string_lossy();
    let mut a = args(&["review"]);
    a.push(action.first().cloned().unwrap_or_default());
    a.extend(args(&["--project", &path, "--run", run, "--item", item]));
    a.extend(action.iter().skip(1).cloned());
    verbs::run_accepted(project, &a, &[], |c| c == 0).map(drop)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{parse_message, parse_start, parse_stop, Invalid};

    #[test]
    fn a_start_names_a_plan_and_a_host_and_nothing_else() {
        assert_eq!(
            parse_start(&json!({ "plan": "label-the-folders", "host": "claude" }))
                .unwrap()
                .plan,
            "label-the-folders"
        );
        assert_eq!(
            parse_start(&json!({ "plan": "../x", "host": "claude" })),
            Err(Invalid("plan".into()))
        );
        assert_eq!(
            parse_start(&json!({ "plan": "p", "host": "claude", "branch": "a/../b" })),
            Err(Invalid("branch".into()))
        );
        assert_eq!(
            parse_start(&json!({ "plan": "p", "host": "claude", "extra": 1 })),
            Err(Invalid("extra".into()))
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
