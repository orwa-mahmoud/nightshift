//! A person's changes to a shift at work: its deadline and its rules, and the ones that wait for a yes.

use std::path::Path;

use nightshift_domain::shift_records::ShiftState;
use nightshift_infra::owner_request;
use nightshift_infra::owner_request::InApp;
use nightshift_infra::site::Site;
use serde_json::Value;

use super::{args, object, Invalid};
use crate::app::shifts::{Role, Shift};
use crate::app::verbs;
use crate::app::verbs::VerbError;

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
/// The records could not be written, or the change could not be made.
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
