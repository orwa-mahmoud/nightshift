//! The health of the projects: what `ns doctor --json` finds in each, and the repairs its findings
//! name. Doctor is run for one project at a time, so one that cannot be read leaves the others
//! answering, and a repair is run only when the project's own findings name it, by the same `ns`
//! command a person would type.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use crate::at_once;
use crate::checkout::project_disk::{self, Gives, Known};
use crate::project::site::Site;
use crate::rules::rules_loader;
use nightshift_domain::disk::{self, DEFAULT_ALERT_AT, DEFAULT_WARN_AT};
use nightshift_domain::freed::Freed;
use nightshift_domain::shift_records::ShiftState;
use serde_json::{json, Value};

use super::contract::value;
use super::plugin::NoCopy;
use super::projects::{self, State, Summary};
use super::shifts::{self, Shift};
use super::verbs::{self, VerbError};
use crate::left_worktrees;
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
    let there: Vec<&Summary> = listed
        .iter()
        .filter(|p| p.state != State::Missing)
        .collect();
    Ok(json!({ "projects": at_once::each(&there, |p| of(p)) }))
}

pub(super) fn project(id: &str) -> Result<Summary, HealthError> {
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

/// How much room the project's Nightshift folder takes: the last figure at once, its parts, and
/// the colour against the project's limits. Measuring never holds the answer.
///
/// # Errors
/// No such project, or the project list cannot be read.
pub fn storage(id: &str) -> Result<Value, HealthError> {
    storage_as(&project(id)?, project_disk::ask)
}

/// The room every listed project's Nightshift folder takes, each as [`storage`] tells it. What was
/// measured once stands until something was removed; with `again`, all that is out of date is measured.
///
/// # Errors
/// The project list cannot be read.
pub fn storage_of_all(again: bool) -> Result<Value, HealthError> {
    let look = if again {
        project_disk::ask
    } else {
        project_disk::last
    };
    let (_, all) = projects::list().map_err(HealthError::Unreadable)?;
    let there: Vec<Summary> = all
        .into_iter()
        .filter(|p| p.state == State::Ready)
        .collect();
    let rooms = at_once::each(&there, |p| {
        let storage = storage_as(p, look).unwrap_or_else(|e| {
            eprintln!("ns: the room of {} could not be told: {e:?}", p.path);
            empty_storage("failed", DEFAULT_WARN_AT, DEFAULT_ALERT_AT)
        });
        json!({ "projectId": p.id, "name": p.name, "storage": storage })
    });
    Ok(json!({ "projects": rooms }))
}

fn storage_as(p: &Summary, look: fn(&Site) -> Known) -> Result<Value, HealthError> {
    if matches!(p.state, State::NotSetUp) {
        return Ok(empty_storage("notSetUp", DEFAULT_WARN_AT, DEFAULT_ALERT_AT));
    }
    let site = Site::open(Path::new(&p.path), None)
        .map_err(|e| {
            HealthError::Unreadable(format!("the records of {} cannot be read: {e}", p.path))
        })?
        .of_project();
    let (warn_at, alert_at) = limits(&site);
    let known = look(&site);
    let shifts = shifts::recorded(Path::new(&p.path)).map_err(|e| {
        HealthError::Unreadable(format!("the shifts of {} cannot be read: {e:?}", p.path))
    })?;
    Ok(storage_json(&known, warn_at, alert_at, &shifts))
}

fn limits(site: &Site) -> (u64, u64) {
    let rules = rules_loader::in_force(site);
    let of = |key: &str, default: u64| {
        rules
            .as_ref()
            .and_then(|r| r.get_in("disk", key))
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    (
        of("warnAt", DEFAULT_WARN_AT),
        of("alertAt", DEFAULT_ALERT_AT),
    )
}

fn empty_storage(state: &str, warn_at: u64, alert_at: u64) -> Value {
    json!({
        "state": value("STORAGE_STATES", state),
        "bytes": null,
        "at": null,
        "due": false,
        "colour": value("STORAGE_COLOURS", "none"),
        "warnAt": warn_at,
        "alertAt": alert_at,
        "parts": null,
        "trees": [],
        "gives": [],
    })
}

fn storage_json(known: &Known, warn_at: u64, alert_at: u64, shifts: &[Shift]) -> Value {
    match known {
        Known::Unmeasured => empty_storage("unmeasured", warn_at, alert_at),
        Known::Failed(_) => empty_storage("failed", warn_at, alert_at),
        Known::Measured {
            bytes,
            at,
            parts,
            trees,
            gives,
            due,
        } => {
            let colour = disk::colour(*bytes, warn_at, alert_at);
            json!({
                "state": value("STORAGE_STATES", "measured"),
                "bytes": bytes,
                "at": at,
                "due": due,
                "colour": value("STORAGE_COLOURS", colour.word()),
                "warnAt": warn_at,
                "alertAt": alert_at,
                "parts": parts.map(|parts| json!({
                    "worktrees": parts.worktrees,
                    "build": parts.build,
                    "logs": parts.logs,
                    "records": parts.records,
                })),
                "trees": trees.iter().map(|tree| tree_json(tree, shifts)).collect::<Vec<_>>(),
                "gives": gives.iter().map(gives_json).collect::<Vec<_>>(),
            })
        }
    }
}

fn gives_json(gives: &Gives) -> Value {
    json!({
        "pieces": gives.pieces.iter().map(|piece| json!({
            "path": piece.path.display().to_string(), "build": piece.build,
        })).collect::<Vec<_>>(),
        "freed": gives.freed.json(),
    })
}

fn tree_json(tree: &project_disk::Tree, shifts: &[Shift]) -> Value {
    let found = shifts
        .iter()
        .find(|shift| left_worktrees::is_named(shift, &tree.shift));
    let standing = found.map_or("noShift", |shift| match shift.standing() {
        _ if shift.archive.is_some() => "archived",
        ShiftState::Armed => "atWork",
        ShiftState::Ended => "finished",
        ShiftState::Stopped | ShiftState::NotArmed => "open",
    });
    json!({
        "path": tree.path.display().to_string(),
        "bytes": tree.bytes,
        "build": tree.build,
        "clearing": is_clearing(&tree.path),
        "shift": found.map_or(&tree.shift, |shift| &shift.title),
        "shiftId": found.map(|shift| &shift.id),
        "standing": value("STORAGE_STANDING", standing),
    })
}

/// Clear the build output of the worktree the body names, and answer what that did.
///
/// # Errors
/// No such project, a body that names no worktree of it, or its records cannot be read.
pub fn clear_build(id: &str, body: &Value) -> Result<Value, HealthError> {
    let p = project(id)?;
    let path = named_worktree(body)?;
    let clear = Arc::clone(
        CLEARS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(path.to_owned())
            .or_default(),
    );
    // Asked for again while it goes on, as by a page that was loaded again, it is the one clear.
    let done = clear.get_or_init(|| clear_once(&p.path, path)).clone();
    CLEARS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(path);
    done
}

/// What a clear answers whoever asks for it while it goes on.
type Clear = Arc<OnceLock<Result<Value, HealthError>>>;
/// The clears that go on now, by their worktree.
static CLEARS: LazyLock<Mutex<HashMap<String, Clear>>> = LazyLock::new(Mutex::default);

/// Whether the build output of the worktree at `path` is being cleared now.
fn is_clearing(path: &Path) -> bool {
    CLEARS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains_key(&*path.to_string_lossy())
}

fn clear_once(project: &str, path: &str) -> Result<Value, HealthError> {
    let keys = super::contract::list("WORKTREE_STAYS");
    let done = left_worktrees::clear_build(Path::new(project), Path::new(path))
        .map_err(HealthError::Unreadable)?;
    Ok(match done {
        Ok(done) => json!({
            "stays": null, "freed": done.freed.json(), "removed": done.removed, "kept": done.kept, "failed": done.failed,
        }),
        Err(why) => json!({
            "stays": keys.iter().find(|k| **k == why.key()).map_or("unknown", |k| k),
            "freed": Freed::default().json(), "removed": 0, "kept": [], "failed": [],
        }),
    })
}

/// The worktree a request's body names.
fn named_worktree(body: &Value) -> Result<&str, HealthError> {
    body.get("path")
        .and_then(Value::as_str)
        .filter(|w| !w.is_empty() && !w.contains('\n'))
        .ok_or_else(|| HealthError::Invalid("path names the worktree".into()))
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
    let site = Site::open(Path::new(&p.path), None)
        .map_err(|e| {
            HealthError::Unreadable(format!("the records of {} cannot be read: {e}", p.path))
        })?
        .of_project();
    let (measured, mut gives) = match project_disk::ask(&site) {
        Known::Measured { trees, gives, .. } => (trees, gives),
        _ => (Vec::new(), Vec::new()),
    };
    let rooms: Vec<Option<u64>> = all
        .iter()
        .map(|w| {
            let known = measured.iter().find(|tree| tree.path == w.path);
            known.map(|tree| tree.bytes).or_else(|| {
                let (bytes, whole) = room_now(&w.path)?;
                gives.push(whole);
                Some(bytes)
            })
        })
        .collect();
    let shifts = shifts::recorded(Path::new(&p.path)).map_err(|e| {
        HealthError::Unreadable(format!("the shifts of {} cannot be read: {e:?}", p.path))
    })?;
    let keys = super::contract::list("WORKTREE_STAYS");
    Ok(
        json!({ "worktrees": all.iter().zip(rooms).map(|(w, bytes)| json!({
        "path": w.path.display().to_string(), "branch": w.branch, "shift": w.shift,
        "shiftId": shifts.iter().find(|s| left_worktrees::is_named(s, &w.folder)).map(|s| &s.id),
        "archived": w.archived,
        "bytes": bytes,
        "stays": w.stays.as_ref().map(|(why, _)| why).filter(|why| keys.iter().any(|k| k == *why)),
        "files": w.stays.as_ref().map_or(&[][..], |(_, files)| files),
        "loss": w.loss.as_ref().map(|loss| json!({ "files": loss.files, "approval": loss.approval })),
    })).collect::<Vec<_>>(), "gives": gives.iter().map(gives_json).collect::<Vec<_>>() }),
    )
}

/// What only the shift's own worktrees hold, and whether they go when it is archived.
///
/// # Errors
/// The project's records or the owner's setting cannot be read.
pub fn worktree_checks(path: &Path, shift: &Shift) -> Result<Value, String> {
    let (goes, checks) = left_worktrees::before_archive(path, shift)?;
    let keys = super::contract::list("WORKTREE_STAYS");
    let told = |check: &left_worktrees::Check| {
        let (commits, loss, stays) = match &check.holds {
            Ok((commits, loss)) => (&commits[..], Some(loss), None),
            Err(why) => (&[][..], None, Some(why.key())),
        };
        json!({
            "path": check.path.display().to_string(),
            "branch": check.branch,
            "stays": stays.map(|key| keys.iter().find(|k| **k == key).map_or("unknown", |k| k)),
            "commits": commits.iter().map(|one| json!({
                "commit": one.commit, "short": one.short(), "subject": one.subject,
            })).collect::<Vec<_>>(),
            "loss": loss.map(|loss| json!({ "files": loss.files, "approval": loss.approval })),
        })
    };
    Ok(json!({ "goes": goes, "worktrees": checks.iter().map(told).collect::<Vec<_>>() }))
}

/// The room of a worktree that the last figure does not hold, taken now.
fn room_now(path: &Path) -> Option<(u64, Gives)> {
    project_disk::tree_now(path)
        .inspect_err(|e| eprintln!("ns ui: the room {} takes is not known: {e}", path.display()))
        .ok()
}

/// Take away the worktree the body names, by `ns release-worktrees`, and answer whether it went,
/// the command's own words and the worktrees as they stand then.
///
/// # Errors
/// No such project, a body that names none, or its shifts cannot be read.
pub fn remove_worktree(id: &str, body: &Value) -> Result<Value, HealthError> {
    let p = project(id)?;
    let path = named_worktree(body)?;
    let args = [
        "release-worktrees",
        "--project",
        &p.path,
        "--worktree",
        path,
    ];
    let mut args = args.map(str::to_owned).to_vec();
    if let Some(approval) = body.get("approval") {
        let approval = approval
            .as_str()
            .filter(|a| !a.is_empty() && a.chars().all(|c| c.is_ascii_hexdigit()))
            .ok_or_else(|| HealthError::Invalid("approval is the one the worktree has".into()))?;
        args.extend(["--losing".to_owned(), approval.to_owned()]);
    }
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
    let shifts = shifts::recorded(Path::new(&p.path))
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
