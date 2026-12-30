//! What still works in a shift's folder, and the runtime markers that go when nothing does.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use nightshift_domain::agent_line;
use nightshift_domain::layout::{shift_dir, shift_tail, LAYOUT_VERSION, RUNTIME_FOLDER};
use nightshift_domain::lifecycle::{Lifecycle, Release};

use super::{file_name, members, remove_empty};
use crate::crew::agents;
use crate::filing::carry_forward::Unfiled;
use crate::filing::filing_links::link_on_the_way;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::watchman_start;
use crate::system::lock;
use crate::system::process;
use crate::system::write;

/// The keys of the markers that name a process or a conversation at work, beside the temporary
/// ones: each means nothing once the shift is filed and none of them runs.
const PROCESS_MARKERS: [&str; 6] = [
    "armed",
    "cursor-launch",
    "lease",
    "pending-filing",
    "session",
    "watchman",
];

/// Where the per-shift `key` is inside a shift's folder; `None` for a shared key or a pattern.
pub(crate) fn tail<'a>(site: &'a Site, key: &str) -> Option<&'a str> {
    site.table()
        .path_at(LAYOUT_VERSION, key)
        .and_then(shift_tail)
        .filter(|t| !t.contains('*'))
}

/// What still works on the shift in the folder `live`: a process that holds a lease or a lock there
/// or in the folder of one of its agents, a watchman, or an agent that may still write.
#[must_use]
pub fn at_work(site: &Site, live: &Path) -> Option<String> {
    let shift = file_name(live);
    let site = &site.for_shift(&shift);
    let agents = agents::of(site, &shift);
    let mut dirs = members(live);
    // An agent may still be kept beside the shift it is of.
    for agent in &agents {
        let dir = shift_dir(site.state(), agent).map(|rel| site.state().root().join(rel));
        dirs.extend(dir.filter(|d| !dirs.contains(d)));
    }
    let unseen = || watchman_start::unseen(site).map(|said| said.text);
    process_in(site, &dirs).or_else(unseen).or_else(|| {
        agents
            .iter()
            .find(|agent| agents::may_write(site, agent))
            .map(|agent| format!("{} is still at work", agent_line::words(agent)))
    })
}

/// The process that works in one of `dirs`.
fn process_in(site: &Site, dirs: &[PathBuf]) -> Option<String> {
    dirs.iter().find_map(|dir| {
        let whose =
            |what: &str, pid: &str| format!("{what} {pid} still runs for {}", dir.display());
        let at = |key: &str| tail(site, key).map(|t| dir.join(t));
        if let Some(pid) = at("watchman").and_then(|f| watchman_start::holder(&f)) {
            return Some(whose("the watchman", &pid));
        }
        let lease = at("lease")
            .filter(|f| is_plain_file(f))
            .and_then(|f| fs::read_to_string(f).ok())
            .unwrap_or_default();
        let lines: Vec<&str> = lease.lines().collect();
        if let [_, _, _, _, pid, start] = lines.as_slice() {
            if !pid.is_empty() && process::recorded(pid, start) == process::Alive::Yes {
                let who = whose("process", pid);
                return Some(format!(
                    "{who} (a conversation holds its shift until its turn ends)"
                ));
            }
            if crate::host::hosts::hidden(pid, start) {
                return Some(format!(
                    "process {pid} of {} cannot be checked from inside the agent's sandbox, only from a terminal outside it",
                    dir.display()
                ));
            }
        }
        let held = fs::read_to_string(at("lease-lock")?.join("pid")).ok()?;
        let pid = held.trim();
        pid.parse()
            .is_ok_and(lock::alive)
            .then(|| whose("process", pid))
    })
}

/// The runtime markers in the shift's folder and its agents' that mean nothing once it is filed:
/// each is one the lifecycle table names, never a file told by how it looks. The caller has seen
/// that nothing works there.
///
/// # Errors
/// The lifecycle table cannot be read.
pub fn markers(site: &Site, live: &Path) -> Result<Vec<PathBuf>, String> {
    let classes = crate::project::tables::lifecycle_table().map_err(|e| e.to_string())?;
    let open_provision = tail(site, "provision-transaction").map(|t| live.join(t));
    let open_provision = open_provision.is_some_and(|f| f.is_named());
    let goes = |key: &str, lifecycle: Lifecycle, release: Release| {
        PROCESS_MARKERS.contains(&key)
            || lifecycle == Lifecycle::Temporary
                && match release {
                    Release::ShiftEnded | Release::HolderExited | Release::WatchmanGone => true,
                    Release::ProvisionSettled => !open_provision,
                    Release::Kept => false,
                }
    };
    let mut out = Vec::new();
    for dir in members(live) {
        for class in classes.values() {
            if !goes(&class.key, class.lifecycle, class.release) {
                continue;
            }
            let Some(path) = tail(site, &class.key).map(|t| dir.join(t)) else {
                continue;
            };
            // A link is nobody's marker: the runtime never makes one.
            if link_on_the_way(live, &path).is_none() && path.is_named() {
                out.push(path);
            }
        }
        // The copies of the rules the runtime reads by, which it writes again at every read.
        let copies =
            crate::rules::rules_loader::COPIES.map(|name| dir.join(RUNTIME_FOLDER).join(name));
        out.extend(
            copies
                .into_iter()
                .filter(|f| link_on_the_way(live, f).is_none() && is_plain_file(f)),
        );
    }
    out.sort();
    Ok(out)
}

/// Remove `markers`, a folder with what it holds.
pub(super) fn retire(markers: &[PathBuf]) -> Vec<Unfiled> {
    markers
        .iter()
        .filter_map(|m| {
            let e = write::drop_path(m).err()?;
            Some(Unfiled::new(
                m.display().to_string(),
                format!("this runtime marker could not be removed: {e}"),
            ))
        })
        .collect()
}

/// A folder of a shift that only held runtime markers: they go, and the folder once it is empty.
///
/// # Errors
/// The markers cannot be told, or the folder cannot be read.
pub fn retire_markers_of(site: &Site, live: &Path) -> Result<Vec<Unfiled>, String> {
    let left = retire(&markers(site, live)?);
    remove_empty(live).map_err(|e| format!("{} could not be removed: {e}", live.display()))?;
    Ok(left)
}
