//! History retention from the app: the same `ns retain-history` a person types, run for one
//! project, its JSON answered as it prints it. The app removes only the candidates the person
//! approved from a preview, each `path` and `fingerprint` as the preview showed it.

use std::path::Path;

use serde_json::Value;

use super::folders;
use super::health::HealthError;
use super::projects::{self, State};
use crate::verbs::retain_history::REFUSED;

fn project_path(id: &str) -> Result<String, HealthError> {
    projects::by_id(id)
        .map_err(HealthError::Unreadable)?
        .filter(|p| p.state == State::Ready)
        .map(|p| p.path)
        .ok_or(HealthError::NotFound)
}

/// The `--approve` arguments for each `{ path, fingerprint }` of `body.approved`.
fn approvals(body: &Value, required: bool) -> Result<Vec<String>, HealthError> {
    let Some(list) = body.get("approved").and_then(Value::as_array) else {
        return if required {
            Err(HealthError::Invalid(
                "the request names no approved candidate".into(),
            ))
        } else {
            Ok(Vec::new())
        };
    };
    let mut out = Vec::new();
    for c in list {
        let (Some(path), Some(fp)) = (
            c.get("path").and_then(Value::as_str),
            c.get("fingerprint").and_then(Value::as_str),
        ) else {
            return Err(HealthError::Invalid(
                "each approved candidate needs its path and fingerprint".into(),
            ));
        };
        out.extend(["--approve".to_owned(), format!("{fp}:{path}")]);
    }
    if required && out.is_empty() {
        return Err(HealthError::Invalid(
            "the request names no approved candidate".into(),
        ));
    }
    Ok(out)
}

fn text(body: &Value, field: &str) -> Result<String, HealthError> {
    body.get(field)
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| HealthError::Invalid(format!("the request needs a text field {field}")))
}

/// The path a person typed in `field`, whole: one from `~` is in their home folder, and one without
/// its top is refused, since nothing says which folder it starts from.
fn typed_path(body: &Value, field: &str) -> Result<String, HealthError> {
    let home = nightshift_infra::paths::home().unwrap_or_default();
    folders::resolve(&text(body, field)?, &home)
        .map(|path| path.display().to_string())
        .map_err(|why| HealthError::Refused { why, words: None })
}

fn retain(id: &str, rest: Vec<String>) -> Result<Value, HealthError> {
    let path = project_path(id)?;
    let mut args = vec![
        "retain-history".to_owned(),
        "--project".to_owned(),
        path.clone(),
        "--json".to_owned(),
    ];
    args.extend(rest);
    let ran = super::verbs::run(Path::new(&path), &args, &[])?;
    // The dispatcher names the workspace a writing verb changes on a line of its own first.
    let printed = ran.stdout.lines().find(|l| l.starts_with('{'));
    let told: Option<Value> = printed
        .map(serde_json::from_str)
        .transpose()
        .map_err(|e| {
            HealthError::Unreadable(format!("ns retain-history printed no JSON: {e}: {printed:?}"))
        })?;
    match (ran.code, told) {
        (Some(1..=3), Some(refusal)) if refusal.get(REFUSED).is_some() => {
            Err(HealthError::Refused {
                why: refusal[REFUSED].as_str().unwrap_or_default().to_owned(),
                words: refusal.get("words").cloned(),
            })
        }
        (Some(0 | 3), Some(done)) => Ok(done),
        (Some(1..=3), _) => Err(HealthError::Refused {
            why: ran
                .stderr
                .trim()
                .trim_start_matches("retain-history: ")
                .to_owned(),
            words: None,
        }),
        _ => Err(HealthError::Unreadable(format!(
            "ns retain-history answered {:?}: {}",
            ran.code,
            ran.stderr.trim()
        ))),
    }
}

/// What the project's retention rules would expire, keep and protect; with `condensed`, the filed
/// shifts the condensed history stands for, whatever the rules say. Writes nothing.
///
/// # Errors
/// No such project, or the verb did not answer.
pub fn preview(id: &str, condensed: bool) -> Result<Value, HealthError> {
    retain(id, basis(condensed))
}

/// The argument that makes condensed shifts the candidates, in place of what the policies expire.
fn basis(condensed: bool) -> Vec<String> {
    if condensed {
        vec!["--condensed".to_owned()]
    } else {
        Vec::new()
    }
}

/// Remove the approved candidates `body.approved` names.
///
/// # Errors
/// No such project, no approved candidate, or the verb refused: a shift is armed, the rules do not
/// read, or another program changes the records.
pub fn apply(id: &str, body: &Value) -> Result<Value, HealthError> {
    let mut rest = basis(body.get("condensed").and_then(Value::as_bool) == Some(true));
    rest.push("--apply".to_owned());
    rest.extend(approvals(body, true)?);
    retain(id, rest)
}

/// Export the candidates `body.approved` names, every candidate when it names none, to
/// `body.dir`.
///
/// # Errors
/// No such project, no whole path of a folder, or the export did not verify.
pub fn export(id: &str, body: &Value) -> Result<Value, HealthError> {
    let mut rest = vec!["--export".to_owned(), typed_path(body, "dir")?];
    rest.extend(approvals(body, false)?);
    retain(id, rest)
}

/// Restore the export `body.archive` into the project.
///
/// # Errors
/// No such project, no whole path of an archive, or it did not match its manifest.
pub fn restore(id: &str, body: &Value) -> Result<Value, HealthError> {
    retain(
        id,
        vec!["--restore".to_owned(), typed_path(body, "archive")?],
    )
}
