//! What a shift's agents that run as their own processes did that their Coordinator has not been
//! told: one finished, failed or was stopped, or went quiet while it still runs. Each is told once
//! for each time an agent was started, kept as a `told=` line in that agent's worker result, which
//! a new start replaces. The Coordinator's own subagents are left out: their host reports them.

use std::fs;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use nightshift_domain::leaving::Left;
use nightshift_domain::run_records::{agent_name_parts, AgentRole};

use crate::agents;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// The field of a worker result that names what was told.
const TOLD: &str = "told";
/// The key of an agent's end, whatever the end was.
const ENDED: &str = "ended";

/// Something an agent did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    agent: String,
    /// What was told once this is.
    key: String,
    /// It in words, the agent named by its role and item.
    pub line: String,
}

/// An agent by its role, its item and, in a competition, its candidate number.
#[must_use]
pub fn title(agent: &str) -> String {
    match agent_name_parts(agent) {
        Some((_, AgentRole::Builder, item)) => format!("the Builder of item {item}"),
        Some((_, AgentRole::Review(_), item)) => format!("the Reviewer of item {item}"),
        Some((_, AgentRole::Candidate(n), item)) => format!("Builder {n} of item {item}"),
        Some((_, AgentRole::Judge(n), item)) => format!("Judge {n} of item {item}"),
        None => format!("the agent {agent}"),
    }
}

fn plain(site: &Site, key: &str) -> bool {
    site.path(key).is_some_and(|p| is_plain_file(&p))
}

/// Why an agent that did not finish ended, in words, from the last thing the shift log says of
/// it, else from its exit status.
fn why(site: &Site, agent: &str, exit: Option<&str>) -> String {
    let log = site
        .path("shift-log")
        .and_then(|log| fs::read_to_string(log).ok())
        .unwrap_or_default();
    if let Some(left) = agents::last_said(&log, agent).and_then(Left::parse) {
        let said = left.said.map_or_default(|s| format!(": {s}"));
        return format!("{}{said}", left.why.words());
    }
    exit.map_or_else(
        || "its process is gone".to_owned(),
        |code| format!("exit {code}"),
    )
}

/// How `agent` ended, in words; `None` while it works or before it was started.
fn end(site: &Site, agent: &str) -> Option<String> {
    let own = site.for_shift(agent);
    let exit = agents::worker_result(site, agent, "exit");
    let failed = || format!("failed ({})", why(site, agent, exit.as_deref()));
    if plain(&own, "ended") {
        return Some(if plain(&own, "stop") {
            format!("was stopped ({})", why(site, agent, exit.as_deref()))
        } else {
            "finished".to_owned()
        });
    }
    match exit.as_deref() {
        Some("0") => Some("finished".to_owned()),
        Some(_) => Some(failed()),
        None => agents::abandoned(site, agent).then(failed),
    }
}

/// What `agent` did that was not told yet.
fn of(site: &Site, agent: &str) -> Option<News> {
    agents::worker_result(site, agent, "started")?;
    let told = agents::worker_result(site, agent, TOLD);
    let news = |key: String, what: &str| {
        (told.as_deref() != Some(key.as_str())).then(|| News {
            agent: agent.to_owned(),
            key,
            line: format!("{} {what}", title(agent)),
        })
    };
    if let Some(how) = end(site, agent) {
        return news(ENDED.to_owned(), &how);
    }
    if !agents::running(site, agent) || agents::at_work(site, agent) {
        return None;
    }
    let wrote = agents::last_wrote(site, agent)?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    news(
        format!("quiet:{wrote}"),
        &format!(
            "still runs and has written nothing for {} minutes: read its output, then wait again or stop it",
            crate::idle::window(site)
        ),
    )
}

/// The agents of the site's shift that run as their own processes.
fn processes(site: &Site) -> Vec<String> {
    let shift = site.selected_shift().unwrap_or_default();
    agents::of(site, &shift)
        .into_iter()
        .filter(|agent| agents::subagent(site, agent).is_none())
        .collect()
}

/// Everything the Coordinator of the site's shift has not been told of its agents.
#[must_use]
pub fn untold(site: &Site) -> Vec<News> {
    processes(site)
        .iter()
        .filter_map(|agent| of(site, agent))
        .collect()
}

/// How many agents of the site's shift still run as processes of their own.
#[must_use]
pub fn running(site: &Site) -> usize {
    processes(site)
        .iter()
        .filter(|agent| agents::running(site, agent))
        .count()
}

/// Keep that `news` was told. The record keeps its date, which shows when the agent last wrote.
///
/// # Errors
/// The agent's worker result could not be written.
pub fn tell(site: &Site, news: &News) -> io::Result<()> {
    let file: PathBuf = site
        .for_shift(&news.agent)
        .path("worker-result")
        .ok_or_else(|| io::Error::other("this layout keeps no worker result"))?;
    let mut out = fs::OpenOptions::new().append(true).open(&file)?;
    let written: SystemTime = out.metadata()?.modified()?;
    writeln!(out, "{TOLD}={}", news.key)?;
    out.set_modified(written)
}
