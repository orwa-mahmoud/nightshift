//! The health of the projects: what `ns doctor --json` finds in each, and the repairs its findings
//! name. Doctor is run for one project at a time, so one that cannot be read leaves the others
//! answering, and a repair is run only when the project's own findings name it, by the same `ns`
//! command a person would type.

use std::path::Path;

use serde_json::{json, Value};

use super::contract::value;
use super::plugin::NoCopy;
use super::projects::{self, State, Summary};
use super::verbs::{self, VerbError};
use crate::verbs::clean::Logged;

/// Why a health or retention request was not answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealthError {
    /// No such project.
    NotFound,
    /// The request does not read, or names no fix the project's findings offer.
    Invalid(String),
    /// No copy of the plugin can do it.
    NoCopy(NoCopy),
    /// Nightshift would not do it: why in English, and what a page words that from when it is told.
    Refused { why: String, words: Option<Value> },
    /// The project list, or what a command printed, cannot be read.
    Unreadable(String),
}

impl From<VerbError> for HealthError {
    fn from(e: VerbError) -> Self {
        match e {
            VerbError::NoCopy(why) => Self::NoCopy(why),
            VerbError::Refused { stderr, .. } => Self::Unreadable(stderr),
        }
    }
}

fn failed(p: &Summary, why: &str) -> Value {
    eprintln!("ns ui: the health of {} could not be read: {why}", p.path);
    json!({ "projectId": p.id, "name": p.name, "state": value("HEALTH_STATES", "failed"), "reports": [], "detail": why })
}

/// One project's health: Doctor's reports, or that it is not set up, or why Doctor did not run.
/// Doctor also reads a project whose records folder cannot be used, and says what is wrong with it.
#[must_use]
pub fn of(p: &Summary) -> Value {
    if matches!(p.state, State::NotSetUp | State::Missing) {
        return json!({ "projectId": p.id, "name": p.name, "state": value("HEALTH_STATES", "notSetUp"), "reports": [], "detail": null });
    }
    let folder = Path::new(&p.path);
    let args: Vec<String> = ["doctor", "--project", &p.path, "--json"]
        .map(str::to_owned)
        .into();
    match verbs::run(folder, &args, &[]) {
        Ok(ran) if ran.code == Some(0) => match serde_json::from_str::<Value>(ran.stdout.trim()) {
            Ok(reports) if reports.is_array() => json!({
                "projectId": p.id, "name": p.name, "state": value("HEALTH_STATES", "read"),
                "reports": reports, "detail": null,
            }),
            _ => failed(
                p,
                "ns doctor --json printed something that is not its report",
            ),
        },
        Ok(ran) => failed(p, ran.stderr.trim()),
        Err(VerbError::NoCopy(why)) => failed(p, &why.to_string()),
        Err(VerbError::Refused { stderr, .. }) => failed(p, &stderr),
    }
}

/// Every listed project's health, each read on its own.
///
/// # Errors
/// The project list cannot be read.
pub fn all() -> Result<Value, HealthError> {
    let (_, listed) = projects::list().map_err(HealthError::Unreadable)?;
    Ok(
        json!({ "projects": listed.iter().filter(|p| p.state != State::Missing).map(of).collect::<Vec<_>>() }),
    )
}

fn project(id: &str) -> Result<Summary, HealthError> {
    projects::by_id(id)
        .map_err(HealthError::Unreadable)?
        .filter(|p| p.state != State::Missing)
        .ok_or(HealthError::NotFound)
}

/// One project's health.
///
/// # Errors
/// No such project, or the project list cannot be read.
pub fn one(id: &str) -> Result<Value, HealthError> {
    project(id).map(|p| of(&p))
}

/// Run the fix `body` names, when one of the project's findings names exactly that, and answer
/// what it said with the project's health after it.
///
/// # Errors
/// No such project, or a fix none of its findings offers.
pub fn repair(id: &str, body: &Value) -> Result<Value, HealthError> {
    let p = project(id)?;
    let asked: Vec<String> = body
        .get("fix")
        .and_then(Value::as_array)
        .and_then(|words| {
            words
                .iter()
                .map(|w| w.as_str().map(str::to_owned))
                .collect()
        })
        .filter(|words: &Vec<String>| !words.is_empty())
        .ok_or_else(|| HealthError::Invalid("the request names no fix".into()))?;
    // Only what Doctor itself offers for this project, as it stands now, is ever run.
    let before = of(&p);
    let offered = before["reports"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|r| r["findings"].as_array().into_iter().flatten())
        .any(|f| {
            let choices = f["choices"].as_array().into_iter().flatten();
            std::iter::once(&f["fix"])
                .chain(choices.map(|c| &c["fix"]))
                .filter_map(Value::as_array)
                .any(|fix| {
                    fix.iter()
                        .map(|w| w.as_str().unwrap_or(""))
                        .eq(asked.iter().map(String::as_str))
                })
        });
    if !offered {
        return Err(HealthError::Invalid(
            "none of the project's findings offers that fix; read its health again".into(),
        ));
    }
    let mut args = asked;
    args.extend(["--project".to_owned(), p.path.clone()]);
    let (code, said) = match verbs::run(Path::new(&p.path), &args, &[]) {
        Ok(ran) => (
            ran.code,
            format!("{}{}", ran.stdout, ran.stderr)
                .lines()
                .filter(|l| !l.starts_with("workspace "))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        Err(VerbError::NoCopy(why)) => (None, why.to_string()),
        Err(VerbError::Refused { stderr, .. }) => (None, stderr),
    };
    let held = crate::verbs::archive_final::held_by(&said);
    let outcome = outcome(code);
    Ok(json!({
        "done": outcome == value("REPAIR_OUTCOMES", "done"),
        "outcome": outcome,
        "said": said,
        "heldBy": held,
        "health": of(&p),
    }))
}

/// How a repair that exited with `code` ended, as the app words it.
fn outcome(code: Option<i32>) -> &'static str {
    use crate::verbs::{
        archive_final::INCOMPLETE,
        repair::{CHOOSE, REFUSED},
    };
    let key = match code {
        Some(0) => "done",
        Some(c) if c == i32::from(REFUSED) => "refused",
        Some(c) if c == i32::from(CHOOSE) => "choose",
        Some(c) if c == i32::from(INCOMPLETE) => "incomplete",
        _ => "failed",
    };
    value("REPAIR_OUTCOMES", key)
}

/// Every worktree the project's shifts left: the ones that can go, and why each other one stays.
///
/// # Errors
/// No such project, or its shifts cannot be read.
pub fn worktrees(id: &str) -> Result<Value, HealthError> {
    let p = project(id)?;
    let all = crate::left_worktrees::all(Path::new(&p.path)).map_err(HealthError::Unreadable)?;
    let keys = super::contract::list("WORKTREE_STAYS");
    Ok(json!({ "worktrees": all.iter().map(|w| json!({
        "path": w.path.display().to_string(), "branch": w.branch, "shift": w.shift,
        "stays": w.stays.as_ref().map(|(why, _)| *why).filter(|why| keys.iter().any(|k| k == why)),
        "files": w.stays.as_ref().map_or(&[][..], |(_, files)| files),
    })).collect::<Vec<_>>() }))
}

/// Take away the worktree the body names, by `ns release-worktrees`, and answer whether it went,
/// the command's own words and the worktrees as they stand then.
///
/// # Errors
/// No such project, a body that names none, or its shifts cannot be read.
pub fn remove_worktree(id: &str, body: &Value) -> Result<Value, HealthError> {
    let p = project(id)?;
    let path = body
        .get("path")
        .and_then(Value::as_str)
        .filter(|w| !w.is_empty() && !w.contains('\n'))
        .ok_or_else(|| HealthError::Invalid("path names the worktree".into()))?;
    let args = [
        "release-worktrees",
        "--project",
        &p.path,
        "--worktree",
        path,
    ]
    .map(str::to_owned);
    let ran = verbs::run(Path::new(&p.path), &args, &[])?;
    let mut answer = worktrees(id)?;
    answer["removed"] = json!(ran.code == Some(0));
    answer["said"] = json!(format!("{}{}", ran.stdout, ran.stderr).trim());
    Ok(answer)
}

/// Save a support file in the project, by `ns export-support`, and answer where it is.
///
/// # Errors
/// No such project, or the verb refused.
pub fn support_file(id: &str) -> Result<Value, HealthError> {
    let p = project(id)?;
    let args = [
        "export-support".to_owned(),
        "--project".to_owned(),
        p.path.clone(),
    ];
    let said = verbs::run_accepted(Path::new(&p.path), &args, &[], |c| c == 0)?;
    said.lines()
        .find_map(|l| l.strip_prefix("Support bundle: "))
        .map(
            |file| json!({ "path": super::records::relative(Path::new(&p.path), Path::new(file)) }),
        )
        .ok_or_else(|| HealthError::Unreadable("ns export-support named no file".into()))
}

/// What Cleaner would take in a project, or in one shift of it, as `ns clean --json` prints it.
///
/// # Errors
/// No such project, or the verb refused.
pub fn clean_preview(id: &str, shift: Option<&str>) -> Result<Value, HealthError> {
    clean(id, shift, false)
}

/// Take what Cleaner finds, as `ns clean --apply --json` does: the pass and what it removed.
///
/// # Errors
/// No such project, or the verb refused.
pub fn clean_apply(id: &str, shift: Option<&str>) -> Result<Value, HealthError> {
    clean(id, shift, true)
}

fn clean(id: &str, shift: Option<&str>, apply: bool) -> Result<Value, HealthError> {
    let p = project(id)?;
    let path = std::path::Path::new(&p.path);
    let mut args = vec![
        "clean".to_owned(),
        "--project".to_owned(),
        p.path.clone(),
        "--json".to_owned(),
    ];
    if let Some(r) = shift {
        args.extend(["--shift".to_owned(), r.to_owned()]);
    }
    if apply {
        args.push("--apply".to_owned());
    }
    // A pass with a removal that failed still answers what it did.
    let out = verbs::run_accepted(path, &args, &[], |c| c == 0 || c == 3)?;
    // The dispatcher names the workspace a writing verb changes on a line of its own first.
    let printed = out.lines().find(|l| l.starts_with('{')).unwrap_or_default();
    serde_json::from_str(printed)
        .map_err(|e| HealthError::Unreadable(format!("ns clean printed no JSON: {e}: {out}")))
}

/// Every Cleaner pass the project's shifts recorded in their shift logs, newest first.
///
/// # Errors
/// No such project, or its shifts cannot be read.
pub fn clean_history(id: &str) -> Result<Value, HealthError> {
    let p = project(id)?;
    let shifts = super::shifts::all(std::path::Path::new(&p.path))
        .map_err(|e| HealthError::Unreadable(format!("{e:?}")))?;
    let mut entries: Vec<(String, String, String)> = Vec::new();
    for shift in &shifts {
        for line in shift.shift_log.iter().flat_map(|log| log.lines.iter()) {
            if let Some((at, text)) = line.split_once(" · ") {
                if Logged::is_pass(text) {
                    entries.push((at.to_owned(), shift.live_name.clone(), text.to_owned()));
                }
            }
        }
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(serde_json::json!({
        "entries": entries.into_iter().map(|(at, shift, text)| serde_json::json!({
            "shift": shift, "at": at, "did": Logged::read(&text).map(Logged::json), "text": text,
        })).collect::<Vec<_>>(),
    }))
}
