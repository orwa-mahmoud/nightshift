//! What an assignment holds beside its files: the ports, databases and caches the owner's
//! preparation command makes in each of its worktrees, under the assignment's own index. Each is on
//! record from before the command runs until the owner's teardown command has taken it away, so a
//! teardown touches what its own assignment made and can be asked for again.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use crate::system::process::{Command, Run as _, Stdio};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nightshift_domain::shift_records::AgentRole;

use crate::crew::agents;
use crate::crew::competition;
use crate::project::scratch::Scratch;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::record::records;
use crate::rules::prefs;
use crate::shift::shift_log;
use crate::system::process;
use crate::system::write;

/// The variable that tells a worker and the owner's commands which Builder they serve: 0 for the
/// Coordinator, and a number of its own for each Builder.
pub const INDEX: &str = "NIGHTSHIFT_BUILDER_INDEX";

/// How long a teardown command may take before it is stopped and tried again later.
const TEARDOWN_TIME: Duration = Duration::from_secs(300);
/// How much of a command's output is kept.
const OUTPUT: usize = 64 * 1024;

const READY: &str = "ready";
/// The preparation began and did not end well, so part of it may be there.
const BEGUN: &str = "begun";
const GONE: &str = "torn down";
const STUCK: &str = "teardown failed";

/// The field of an agent's record that keeps its index.
pub const INDEX_FIELD: &str = "index";

/// The index of the site's shift or Builder; `None` for a Reviewer or a Judge, which read what
/// others prepared.
#[must_use]
pub fn index(site: &Site) -> Option<u32> {
    let shift = site.selected_shift().unwrap_or_default();
    let layout = site.layout();
    if layout.agent_field(&shift, "item").is_none() {
        return Some(0);
    }
    layout.agent_field(&shift, INDEX_FIELD)?.parse().ok()
}

/// An index no agent of `shift` was given yet, so one that goes on keeps its own.
#[must_use]
pub fn free_index(site: &Site, shift: &str) -> u32 {
    let layout = site.layout();
    let taken: Vec<u32> = agents::of(site, shift)
        .iter()
        .filter_map(|name| layout.agent_field(name, INDEX_FIELD)?.parse().ok())
        .collect();
    taken.iter().max().map_or(1, |last| last + 1)
}

/// The resource record of one worktree, by the name of its repository, or of its folder in a
/// project with one.
fn file(site: &Site, repository: &str) -> Option<PathBuf> {
    let name = if repository.is_empty() {
        "worktree"
    } else {
        repository
    };
    site.path("resources").map(|dir| dir.join(name))
}

/// Where the preparation command names what it made, a line for each.
fn list(record: &Path) -> PathBuf {
    let mut name = record.file_name().unwrap_or_default().to_owned();
    name.push(".list");
    record.with_file_name(name)
}

/// What the owner's commands are told of the assignment they serve.
fn told(site: &Site, repository: &str, record: &Path) -> Vec<(&'static str, String)> {
    let shift = site.selected_shift().unwrap_or_default();
    let item = site.layout().agent_field(&shift, "item");
    vec![
        (INDEX, index(site).unwrap_or_default().to_string()),
        ("NIGHTSHIFT_ASSIGNMENT", shift),
        ("NIGHTSHIFT_ITEM", item.unwrap_or_default()),
        ("NIGHTSHIFT_REPOSITORY", repository.to_owned()),
        ("NIGHTSHIFT_RESOURCES", list(record).display().to_string()),
    ]
}

/// The command that prepares a worktree of the site: `shift.prepareBuilder` for a Builder when
/// the owner set one, else `shift.prepare`.
fn command(site: &Site) -> String {
    let builder = matches!(
        competition::role_of(site),
        Some((AgentRole::Builder | AgentRole::Candidate(_), _, _))
    );
    let own = if builder {
        prefs::pref(site, "shift", "prepareBuilder")
    } else {
        String::new()
    };
    if own.is_empty() {
        prefs::pref(site, "shift", "prepare")
    } else {
        own
    }
}

/// The command that failed: its exit status and the end of what it said, on one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub code: i32,
    pub said: String,
}

/// The last three lines on one line, trailing line ends gone and a Windows line end read as one.
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.trim_end_matches(['\n', '\r']).lines().collect();
    lines[lines.len().saturating_sub(3)..].join(" ")
}

/// Run the owner's `command` to its end: its exit status and the end of what it said. What it says
/// goes to a file, since a server it leaves running would hold a pipe open for as long as it runs.
///
/// # Errors
/// It could not be started, or what it said could not be read.
fn ran(mut command: Command) -> Result<(i32, String), String> {
    let scratch = Scratch::new(&crate::system::env::temp_dir())?;
    let output = scratch.path().join("output");
    let kept = fs::File::create(&output).map_err(|e| format!("{}: {e}", output.display()))?;
    let status = command
        .stdin(Stdio::null())
        .stdout(kept)
        .status()
        .map_err(|e| e.to_string())?;
    let said = crate::host::limits::tail_of_lines(&output, OUTPUT as u64).unwrap_or_default();
    Ok((status.code().unwrap_or(1), tail(&said)))
}

/// Run the owner's preparation in the worktree `wt` of `repository`. What a failed one left is
/// taken away again at once.
///
/// # Errors
/// The command failed, or what it is about to make could not be put on record first.
pub fn prepare(site: &Site, repository: &str, wt: &Path) -> Result<(), Failed> {
    let command = command(site);
    if command.is_empty() {
        return Ok(());
    }
    let unwritten = |e: std::io::Error| Failed {
        code: 1,
        said: format!("its resources could not be put on record: {e}"),
    };
    let record = file(site, repository).ok_or_else(|| Failed {
        code: 1,
        said: "this layout keeps no record of resources".to_owned(),
    })?;
    if let Some(dir) = record.parent() {
        fs::create_dir_all(dir).map_err(unwritten)?;
    }
    let index = index(site).unwrap_or_default();
    write::marker(
        &record,
        &format!(
            "repository={repository}\nworktree={}\nindex={index}\nstate={BEGUN}\n",
            wt.display()
        ),
    )
    .and_then(|()| write::drop_path(&list(&record)))
    .map_err(unwritten)?;
    let mut run = process::owner_command_merged(&command);
    run.current_dir(wt).envs(told(site, repository, &record));
    let (code, said) = ran(run).unwrap_or_else(|why| (127, why));
    if code == 0 {
        return records::set(&record, "state", READY).map_err(unwritten);
    }
    take_down(site, &record);
    Err(Failed { code, said })
}

/// Prepare the worktree again when its resources were torn down since it was made.
///
/// # Errors
/// As [`prepare`].
pub fn restore(site: &Site, repository: &str, wt: &Path) -> Result<(), Failed> {
    let gone = file(site, repository)
        .and_then(|record| records::field(&record, "state"))
        .is_some_and(|state| state != READY);
    if gone {
        prepare(site, repository, wt)
    } else {
        Ok(())
    }
}

/// Every resource record of the site's own shift or agent.
fn all(site: &Site) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = site
        .path("resources")
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| is_plain_file(p) && p.extension().is_none_or(|x| x != "list"))
        .collect();
    found.sort();
    found
}

/// Claim the teardown of `record`: false when it is done, or another process is at it.
fn claimed(site: &Site, record: &Path) -> bool {
    let _held = site
        .path("lock")
        .and_then(|lock| crate::system::lock::PidLock::acquire(&lock, 20));
    let field = |name| records::field(record, name).unwrap_or_default();
    let busy = field("by").parse().is_ok_and(crate::system::lock::alive);
    let mine = crate::system::env::process_id().to_string();
    field("state") != GONE && !busy && records::set(record, "by", &mine).is_ok()
}

/// Run the owner's teardown for what `record` names. One that fails stays on record, to be tried
/// again; with no teardown command everything stays as it is.
fn take_down(site: &Site, record: &Path) -> bool {
    let command = prefs::pref(site, "shift", "teardown");
    if command.is_empty() || !claimed(site, record) {
        return true;
    }
    let field = |name| records::field(record, name).unwrap_or_default();
    let (repository, wt) = (field("repository"), PathBuf::from(field("worktree")));
    let dir = if wt.holds_folder() {
        wt
    } else {
        site.workspace().to_path_buf()
    };
    let mut run: Command = process::owner_command_merged(&command);
    run.current_dir(dir).envs(told(site, &repository, record));
    let failed = match process::run_bounded(run, TEARDOWN_TIME, OUTPUT) {
        Ok(done) if done.code == Some(0) => None,
        Ok(done) if done.timed_out => Some("it ran past five minutes".to_owned()),
        Ok(done) => Some(tail(&String::from_utf8_lossy(&done.stdout))),
        Err(e) => Some(e.to_string()),
    };
    let state = if failed.is_some() { STUCK } else { GONE };
    let kept = records::set(record, "state", state).and_then(|()| records::set(record, "by", ""));
    if let Err(e) = kept {
        eprintln!("ns: {} was not written: {e}", record.display());
    }
    if let Some(why) = &failed {
        let who = site.selected_shift().unwrap_or_default();
        shift_log::note(
            site,
            &format!("resources of {who} were not torn down: {why}; it is tried again when the shift ends or is archived"),
        );
    } else if let Err(e) = write::drop_path(&list(record)) {
        eprintln!("ns: {}: {e}", list(record).display());
    }
    failed.is_none()
}

/// The worktrees whose resources a teardown left behind, for a person to read.
fn left(records: &[PathBuf]) -> Result<(), String> {
    if records.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} prepared worktree(s) were not torn down; the shift log says why",
        records.len()
    ))
}

/// Tear down what `site` prepared, and answer the records of what is still held.
fn take_all(site: &Site) -> Vec<PathBuf> {
    let mut held = all(site);
    if held.is_empty() {
        return held;
    }
    if let Err((why, _)) = crate::checkout::worktree_release::ours(site) {
        // The command would run in the original's worktree and take what serves it.
        eprintln!("ns: nothing was torn down: {why}");
        return held;
    }
    held.retain(|record| !take_down(site, record));
    held
}

/// Tear down what the site's own shift or agent prepared and still holds.
///
/// # Errors
/// A teardown failed; what it was for stays on record.
pub fn release(site: &Site) -> Result<(), String> {
    left(&take_all(site))
}

/// Tear down everything `shift` and its agents prepared and still hold.
///
/// # Errors
/// As [`release`].
pub fn release_all(site: &Site, shift: &str) -> Result<(), String> {
    let mut held = Vec::new();
    for name in agents::of(site, shift)
        .iter()
        .map(String::as_str)
        .chain([shift])
    {
        held.extend(take_all(&site.for_shift(name)));
    }
    left(&held)
}

/// One line for each worktree of the site's shift or agent `who` that was prepared: its index, how
/// it stands and what its preparation named.
#[must_use]
pub fn lines(site: &Site, who: &str) -> Vec<String> {
    all(&site.for_shift(who))
        .iter()
        .map(|record| {
            let field = |name| records::field(record, name).unwrap_or_default();
            let mut line = who.to_owned();
            let repository = field("repository");
            if !repository.is_empty() {
                put!(line, " {repository}");
            }
            put!(line, ": index {}, {}", field("index"), field("state"));
            let named = fs::read_to_string(list(record)).unwrap_or_default();
            let named: Vec<&str> = named.lines().filter(|l| !l.trim().is_empty()).collect();
            if !named.is_empty() {
                put!(line, ", {}", named.join(", "));
            }
            line
        })
        .collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_preparation_that_leaves_a_server_running_is_over_when_it_returns() {
        let mut command = process::owner_command_merged("sleep 30 & echo $! ready");
        command.current_dir(std::env::temp_dir());
        let began = std::time::Instant::now();
        let (code, said) = ran(command).expect("it runs");
        assert!(began.elapsed() < Duration::from_secs(20), "it waited");
        let (server, word) = said.split_once(' ').expect("what it said");
        assert_eq!((code, word), (0, "ready"));
        let pid = server.parse().expect("its process");
        assert!(
            process::signal(pid, process::Signal::Term),
            "the server runs"
        );
    }
}
