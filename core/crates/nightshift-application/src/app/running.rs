//! What runs from the worktrees of a project's shifts, and shutting one program down.

use crate::system::fs::OnDisk as _;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use crate::checkout::project_worktrees;
use crate::host::running_programs::{self, Address, Ended, Kind, Running};
use crate::project::site::Site;
use serde_json::{json, Value};

use super::contract::value;
use super::health::{project, HealthError};
use super::shifts::{self, Shift};
use crate::left_worktrees::is_named;

/// One thing that runs, with the worktree it runs from.
pub(super) struct At {
    pub worktree: PathBuf,
    /// The shift the worktree was made for, by the name its folder has.
    folder: String,
    pub running: Running,
}

/// Everything that runs from the worktrees of the shifts of the project at `path`.
///
/// # Errors
/// The records or the computer's processes cannot be read.
pub(super) fn all(path: &Path) -> Result<Vec<At>, String> {
    let site = Site::open(path, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", path.display()))?;
    let mut trees = project_worktrees::made(&site)
        .map_err(|e| format!("the worktrees of {} cannot be read: {e}", path.display()))?;
    trees.retain(|tree| tree.shown.holds_folder());
    trees.sort_by(|a, b| a.shown.cmp(&b.shown));
    trees.dedup_by(|a, b| a.shown == b.shown);
    let folders: Vec<PathBuf> = trees.iter().map(|tree| tree.shown.clone()).collect();
    let found = running_programs::of(&folders)?;
    Ok(trees
        .into_iter()
        .zip(found)
        .flat_map(|(tree, all)| {
            all.into_iter().map(move |running| At {
                worktree: tree.shown.clone(),
                folder: tree.shift.clone(),
                running,
            })
        })
        .collect())
}

fn kind(kind: Kind) -> &'static str {
    let key = match kind {
        Kind::Program => "program",
        Kind::Agent => "agent",
        Kind::Terminal => "terminal",
        Kind::Other => "other",
    };
    value("RUNNING_KINDS", key)
}

/// An address as a person reads it. A browser that is given a name instead of `::1` finds it too.
fn address(one: &Address) -> Value {
    let host = match one.ip {
        IpAddr::V6(ip) if ip.is_loopback() => "localhost".to_owned(),
        IpAddr::V6(ip) => format!("[{ip}]"),
        IpAddr::V4(ip) => ip.to_string(),
    };
    let at = format!("{host}:{}", one.port);
    let url = one.page.map(|path| format!("http://{at}{path}"));
    json!({ "at": at, "url": url })
}

fn told(all: &[At], shifts: &[Shift]) -> Vec<Value> {
    all.iter()
        .map(|one| {
            let shift = shifts.iter().find(|s| is_named(s, &one.folder));
            json!({
                "id": one.running.id,
                "kind": kind(one.running.kind),
                "name": one.running.name,
                "worktree": one.worktree.display().to_string(),
                "shiftId": shift.map(|s| &s.id),
                "addresses": one.running.addresses.iter().map(address).collect::<Vec<_>>(),
            })
        })
        .collect()
}

/// What runs from the worktrees of the project's shifts.
///
/// # Errors
/// No such project, or what runs cannot be read.
pub fn of(id: &str) -> Result<Value, HealthError> {
    let p = project(id)?;
    let path = Path::new(&p.path);
    let found = all(path).map_err(HealthError::Unreadable)?;
    Ok(json!({ "running": told(&found, &shifts_of(path)?) }))
}

fn shifts_of(path: &Path) -> Result<Vec<Shift>, HealthError> {
    shifts::recorded(path).map_err(|e| {
        let at = path.display();
        HealthError::Unreadable(format!("the shifts of {at} cannot be read: {e:?}"))
    })
}

/// Shut down the program the body names, and answer whether something of it still runs, with what
/// runs then. One that ended meanwhile is shut down.
///
/// # Errors
/// No such project, a body that names no program, or what runs cannot be read.
pub fn stop(id: &str, body: &Value) -> Result<Value, HealthError> {
    let p = project(id)?;
    let path = Path::new(&p.path);
    let wanted = body
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| HealthError::Invalid("id names the program".into()))?;
    let force = match body.get("force") {
        None => false,
        Some(force) => force
            .as_bool()
            .ok_or_else(|| HealthError::Invalid("force is true or false".into()))?,
    };
    let found = all(path).map_err(HealthError::Unreadable)?;
    let ended = match found.iter().find(|one| one.running.id == wanted) {
        None => Ended::Yes,
        Some(one) => {
            running_programs::shut_down(&one.running, force).map_err(HealthError::Invalid)?
        }
    };
    let now = all(path).map_err(HealthError::Unreadable)?;
    let refused = match &ended {
        Ended::Yes => None,
        Ended::Refused(pids) => now.iter().find(|one| one.running.holds(pids)),
    };
    Ok(json!({
        "refused": refused.map(|one| &one.running.id),
        "running": told(&now, &shifts_of(path)?),
    }))
}
