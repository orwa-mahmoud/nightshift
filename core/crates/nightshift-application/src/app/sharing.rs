//! A project's sharing and the person's room, for the app: every answer is what `ns share`,
//! `ns room` or `ns conversation` prints with `--json`, run for the project by the same code a
//! person's `ns` runs, so the app changes sharing only the way the plugin and the CLI do.

use std::path::Path;

use serde_json::{json, Value};

use super::chat::{Chat, ChatError};
use super::plugin::{self, NoCopy};
use super::projects::{self, State, Summary};
use super::verbs::{self, VerbError};
use crate::system::fs::OnDisk as _;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::out_of_git;

/// Why a sharing request was not answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharingError {
    /// No such project, or it is not set up.
    NotFound,
    /// The request does not read, or the verb refused it; the words say why.
    Invalid(String),
    /// No copy of the plugin can do it.
    NoCopy(NoCopy),
    /// The project list or the verb's answer cannot be read.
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
            VerbError::NoCopy(why) => SharingError::NoCopy(why),
            // It did not start or ran past its time: nothing in the request was refused.
            VerbError::Refused { code: None, stderr } => SharingError::Unreadable(stderr),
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
    if body.get("declineSigning").and_then(Value::as_bool) == Some(true) {
        return ask(id, "share", &["--offer".to_owned(), "declined".to_owned()]);
    }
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

/// Write the records a `Cleaning` names without what names this computer, and without a password,
/// key or token: a `CleaningAnswer`.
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

fn optional_text(body: &Value, field: &str) -> Result<Option<String>, SharingError> {
    nightshift_domain::json::optional_text_field(body, field)
        .map(|text| text.filter(|s| !s.is_empty()))
        .map_err(|_| SharingError::Invalid(format!("{field} must be text")))
}

fn chat_failed(e: ChatError) -> SharingError {
    match e {
        ChatError::Unknown(_) => SharingError::NotFound,
        ChatError::Invalid(why) => SharingError::Invalid(why),
        ChatError::Answering => SharingError::Invalid(
            "the conversation is answering: wait until it is idle, then try again".into(),
        ),
        ChatError::Store(why) => SharingError::Unreadable(why),
        ChatError::Stale(_) => {
            SharingError::Unreadable("the conversation's waiting messages changed".into())
        }
        ChatError::Refused(_) | ChatError::TooLarge(_) => SharingError::Invalid(
            "the conversation could not take its first message: try again".into(),
        ),
    }
}

/// The page on taking files out of Git, in the folder of the plugin.
const OUT_OF_GIT: &str = "skills/nightshift/references/setup/out-of-git.md";

/// Where an agent on `host` finds the page on taking files out of Git and Nightshift's own command.
///
/// # Errors
/// No copy of the plugin serves the host, or the one that does has no such page.
pub(super) fn places_for(host: &str) -> Result<String, SharingError> {
    let root = plugin::found_for(host).map_err(SharingError::NoCopy)?.root;
    let page = root.join(OUT_OF_GIT);
    if !page.holds_file() {
        return Err(SharingError::Invalid(format!(
            "the Nightshift installed in {} cannot take files out of Git yet: update it, then try again",
            crate::host_registry::title(host)
        )));
    }
    Ok(out_of_git::places(
        &page.display().to_string(),
        &crate::installed::plugin::ns_command(Some(&root)),
    ))
}

/// Start the conversation that takes the named files out of Git, and answer its id.
///
/// # Errors
/// No such project, the request does not read, the repository cannot be named, or the
/// conversation cannot start.
pub fn take_out(chat: &Chat, id: &str, body: &Value) -> Result<Value, SharingError> {
    let p = project(id)?;
    let files = text_list(body, "files")?;
    if files.is_empty() {
        return Err(SharingError::Invalid(
            "the request needs the files to take out of Git".into(),
        ));
    }
    let host = body
        .get("host")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| SharingError::Invalid("host is required".into()))?;
    let seat = Seat {
        host: host.to_owned(),
        connection: optional_text(body, "connection")?,
        model: optional_text(body, "model")?,
        effort: optional_text(body, "effort")?,
    };
    places_for(host)?;
    let title = optional_text(body, "title")?.unwrap_or_else(|| out_of_git::TITLE.to_owned());
    let asked = optional_text(body, "repository")?;
    let repo = crate::checkout::out_of_git::repository(
        Path::new(&p.path),
        asked.as_deref().map(Path::new),
    )
    .map_err(SharingError::Invalid)?;
    let files = crate::checkout::out_of_git::names_as_git(Path::new(&p.path), Some(&repo), &files)
        .map_err(SharingError::Invalid)?;
    let session = chat
        .start_untrack(&seat, Some(id.to_owned()), &title)
        .map_err(chat_failed)?;
    chat.send(
        &session.id,
        &out_of_git::request(&files, &repo.display().to_string()),
    )
    .map_err(chat_failed)?;
    Ok(json!({ "sessionId": session.id }))
}
