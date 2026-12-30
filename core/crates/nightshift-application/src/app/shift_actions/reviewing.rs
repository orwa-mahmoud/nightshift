//! A person's word on finished work: accepting it, sending it back, and picking a competition's winner.

use std::path::Path;

use serde_json::Value;

use super::{args, object, Invalid};
use crate::app::verbs;
use crate::app::verbs::VerbError;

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
pub fn review(
    project: &Path,
    shift: &str,
    item: &str,
    action: &[String],
    by_person: bool,
) -> Result<Option<String>, VerbError> {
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
    let env = crate::attestation::app_env(by_person);
    let ran = verbs::ran_on(shift, project, &a, &env)?;
    let warning = crate::attestation::warning_in(&ran.stderr);
    verbs::accepted(project, &a, ran, |c| c == 0)?;
    Ok(warning)
}
