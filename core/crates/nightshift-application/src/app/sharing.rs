//! A project's sharing and the person's room, for the app: every answer is what `ns share`,
//! `ns room` or `ns conversation` prints with `--json`, run for the project by the same code a
//! person's `ns` runs, so the app changes sharing only the way the plugin and the CLI do.

use std::path::Path;

use serde_json::Value;

use super::projects::{self, State, Summary};
use super::verbs::{self, VerbError};

/// Why a sharing request was not answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharingError {
    /// No such project, or it is not set up.
    NotFound,
    /// The request does not read, or the verb refused it; the words say why.
    Invalid(String),
    /// The project list, the runtime or the verb's answer cannot be read.
    Unreadable(String),
}

fn project(id: &str) -> Result<Summary, SharingError> {
    projects::by_id(id)
        .map_err(SharingError::Unreadable)?
        .filter(|p| p.state == State::Ready)
        .ok_or(SharingError::NotFound)
}

/// Run `ns <verb> --project <project> --json <rest>` and read its answer.
fn ask(id: &str, verb: &str, rest: &[String]) -> Result<Value, SharingError> {
    let p = project(id)?;
    let mut args = vec![
        verb.to_owned(),
        "--project".to_owned(),
        p.path.clone(),
        "--json".to_owned(),
    ];
    args.extend(rest.iter().cloned());
    let out =
        verbs::run_accepted(Path::new(&p.path), &args, &[], |c| c == 0).map_err(|e| match e {
            VerbError::PluginMissing => {
                SharingError::Unreadable("no Nightshift runtime is installed for the app".into())
            }
            VerbError::Refused { stderr, .. } => SharingError::Invalid(
                stderr
                    .trim()
                    .strip_prefix(&format!("{verb}: "))
                    .unwrap_or(stderr.trim())
                    .to_owned(),
            ),
        })?;
    // The dispatcher names the workspace a writing verb changes on a line of its own first.
    let printed = out.lines().find(|l| l.starts_with('{')).unwrap_or_default();
    serde_json::from_str(printed).map_err(|e| {
        SharingError::Unreadable(format!("ns {verb} printed no JSON answer: {e}: {out}"))
    })
}

fn text_list(body: &Value, field: &str) -> Result<Vec<String>, SharingError> {
    body.get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| SharingError::Invalid(format!("the request needs a list {field}")))?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| SharingError::Invalid(format!("{field} holds only text")))
        })
        .collect()
}

fn apply(body: &Value) -> Result<bool, SharingError> {
    body.get("apply")
        .and_then(Value::as_bool)
        .ok_or_else(|| SharingError::Invalid("the request needs a true or false apply".into()))
}

/// Whether a request body asks to carry its change out, not only to preview it.
#[must_use]
pub fn applies(body: &Value) -> bool {
    body.get("apply").and_then(Value::as_bool) == Some(true)
}

/// The project's sharing as it stands: a `SharingState`.
///
/// # Errors
/// No such project, or the verb refused or printed no answer.
pub fn state(id: &str) -> Result<Value, SharingError> {
    ask(id, "share", &[])
}

/// A `SharingChange` previewed, or carried out with `apply`: a `SharingChangeAnswer`.
///
/// # Errors
/// No such project, a change that does not read, or the verb refused it.
pub fn change(id: &str, body: &Value) -> Result<Value, SharingError> {
    let set = body
        .get("set")
        .and_then(Value::as_array)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| SharingError::Invalid("the request needs a non-empty list set".into()))?;
    let mut args = Vec::new();
    for one in set {
        let (Some(target), Some(choice)) = (
            one.get("target").and_then(Value::as_str),
            one.get("choice").and_then(Value::as_str),
        ) else {
            return Err(SharingError::Invalid(
                "each set entry needs a text target and choice".into(),
            ));
        };
        args.extend(["--set".to_owned(), format!("{target}={choice}")]);
    }
    if apply(body)? {
        args.push("--apply".to_owned());
    }
    ask(id, "share", &args)
}

/// Accept the pulled instructions a `PulledAcceptance` names, every one when it names none, and
/// answer the `SharingState` after.
///
/// # Errors
/// No such project, a path that is not a pulled instruction, or the room cannot be written.
pub fn accept(id: &str, body: &Value) -> Result<Value, SharingError> {
    let mut args = vec!["--accept".to_owned()];
    args.extend(text_list(body, "paths")?);
    ask(id, "share", &args)
}

/// Write the records a `Cleaning` names without what names this computer: a `CleaningAnswer`.
///
/// # Errors
/// No such project, a path that is no record, one that is not to be written again, or a record
/// that cannot be read or written.
pub fn clean(id: &str, body: &Value) -> Result<Value, SharingError> {
    let mut args = vec!["--clean".to_owned()];
    args.extend(text_list(body, "paths")?);
    args.push("--apply".to_owned());
    ask(id, "share", &args)
}

/// How to open the conversation a shared record names `label`: a `ConversationWays`.
///
/// # Errors
/// No such project, or the verb printed no answer.
pub fn conversation(id: &str, label: &str) -> Result<Value, SharingError> {
    ask(id, "conversation", &[label.to_owned()])
}

/// The person's room: a `Room`.
///
/// # Errors
/// No such project, or the room's layout file cannot be read.
pub fn room(id: &str) -> Result<Value, SharingError> {
    ask(id, "room", &[])
}

/// A `PromoteRequest` previewed, or copied with `apply`: a `PromoteAnswer`.
///
/// # Errors
/// No such project, a record that is not in the room, or a destination holding other content.
pub fn promote(id: &str, body: &Value) -> Result<Value, SharingError> {
    let path = body
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| SharingError::Invalid("the request needs a text path".into()))?;
    let mut args = vec!["--promote".to_owned(), path.to_owned()];
    if apply(body)? {
        args.push("--apply".to_owned());
    }
    ask(id, "room", &args)
}

/// Make the room its own local Git repository, and answer the `Room`.
///
/// # Errors
/// No such project, or Git cannot start a repository there.
pub fn room_history(id: &str) -> Result<Value, SharingError> {
    ask(id, "room", &["--init-git".to_owned()])
}
