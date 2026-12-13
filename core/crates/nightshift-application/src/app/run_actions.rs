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
/// The longest stop reason.
const REASON_MAX: usize = 200;
/// The longest message.
const MESSAGE_MAX: usize = 20_000;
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
        Some(Value::String(r))
            if r.chars().count() <= REASON_MAX
                && !r.trim().is_empty()
                && !r.contains(['\r', '\n', '\0']) =>
        {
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
        Some(Value::String(t))
            if t.chars().count() <= MESSAGE_MAX && !t.trim().is_empty() && !t.contains('\0') =>
        {
            Ok(t.clone())
        }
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
            Some(Value::String(t))
                if t.chars().count() <= MESSAGE_MAX
                    && !t.contains('\0')
                    && (!required || !t.trim().is_empty()) =>
            {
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
    }
}
