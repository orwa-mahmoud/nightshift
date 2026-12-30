//! The files an agent wrote with its host's tools for files, kept where they are in a folder with the
//! name of build output. Git ignores such folders, so nothing else tells what was written there by
//! hand from what a build made.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use nightshift_domain::events::{Event, Kind};
use nightshift_domain::layout::{AGENTS_FOLDER, RUNTIME_FOLDER};
use nightshift_domain::made_again::{filled, Filled};
use serde_json::Value;

use crate::checkout::session_worktrees;
use crate::checkout::worktree_release::resolved;
use crate::host::hardhat::{only_reads_files, Guard};
use crate::host::hook_io::HookInput;
use crate::project::site::Site;
use crate::record::records::field;
use crate::shift::events;

/// The field of an activity event that names the file a tool wrote.
const WROTE: &str = "wrote";
/// The folder of a shift's event logs, beside its other records.
const EVENTS: &str = "events";

/// Whether `path` lies in a folder with a name builds use that people use too.
fn in_build_output(path: &Path) -> bool {
    path.parent().is_some_and(|dir| {
        dir.components().any(|part| {
            let name = part.as_os_str().to_string_lossy();
            matches!(filled(&name), Some(Filled::Output | Filled::Packages))
        })
    })
}

/// Keep which files the tool call `input` wrote into a folder with the name of build output.
pub fn note(site: &Site, host: &str, input: &HookInput) {
    let tool = input.tool.as_str();
    let guard = Guard::new(site, &input.cwd, host);
    if tool.is_empty() || only_reads_files(tool) || guard.shell_tool(tool) {
        return;
    }
    let wrote = RefCell::new(Vec::<PathBuf>::new());
    let seen = guard.payload_any(tool, &input.raw, &input.command, &|target| {
        // A patch names its files in its own headers.
        let path = target.strip_prefix("*** ").map_or(target, |header| {
            header.split_once(": ").map_or("", |(_, path)| path)
        });
        let path = Path::new(&input.cwd).join(path.trim());
        if in_build_output(&path) && path.holds_file() {
            wrote.borrow_mut().push(resolved(&path));
        }
        false
    });
    if seen.is_err() {
        return;
    }
    let mut wrote = wrote.into_inner();
    wrote.sort();
    wrote.dedup();
    let writer = events::writer(&format!("session-{}", input.session_id));
    for path in wrote {
        let mut note = events::note(Kind::Activity, &input.session_id, "", "");
        note.data
            .insert(WROTE.to_owned(), Value::from(path.display().to_string()));
        events::record(site, &writer, note);
    }
}

/// The folders with the event logs of the agent whose worktree `record` names, and of its shift, for
/// which a subagent works in the shift's own session. A worktree of no known shift may be of any, so
/// it has the logs of every one.
fn logs(record: &Path) -> Vec<PathBuf> {
    if let Some(runs) = session_worktrees::could_be_of(record) {
        return runs.iter().map(|run| run.runtime.join(EVENTS)).collect();
    }
    let named = |dir: &&Path, name: &str| dir.file_name().is_some_and(|n| n == name);
    let Some(runtime) = record.ancestors().find(|d| named(d, RUNTIME_FOLDER)) else {
        return Vec::new();
    };
    let shift = runtime
        .ancestors()
        .find(|d| named(d, AGENTS_FOLDER))
        .and_then(Path::parent)
        .map(|shift| shift.join(RUNTIME_FOLDER));
    [Some(runtime.to_path_buf()), shift]
        .into_iter()
        .flatten()
        .map(|dir| dir.join(EVENTS))
        .collect()
}

/// The files written so in the worktree `record` names, by their path in it.
#[must_use]
pub fn of(record: &Path) -> HashSet<String> {
    let Some(home) = field(record, "path") else {
        return HashSet::new();
    };
    let home = resolved(Path::new(&home));
    let mark = format!("\"{WROTE}\"");
    logs(record)
        .iter()
        .flat_map(|dir| {
            fs::read_dir(dir)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
        })
        .filter_map(|stream| fs::read_to_string(stream.path()).ok())
        .flat_map(|text| {
            text.lines()
                .filter(|line| line.contains(&mark))
                .filter_map(Event::parse)
                .filter_map(|e| e.data.get(WROTE)?.as_str().map(PathBuf::from))
                .collect::<Vec<_>>()
        })
        .filter_map(|path| {
            let inside = path.strip_prefix(&home).ok()?;
            Some(crate::project::paths::shown(inside))
        })
        .collect()
}
