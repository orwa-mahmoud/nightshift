//! What a shift's agents that run as their own processes did that their Coordinator has not been
//! told: one finished, failed or was stopped, or went quiet while it still runs. Each is told once
//! for each time an agent was started, kept as a `told=` line in that agent's worker result, which
//! a new start replaces. The Coordinator's own subagents are left out: their host reports them.

use std::io;
use std::time::UNIX_EPOCH;

use nightshift_domain::agent_line;
use nightshift_domain::leaving::Left;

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
    /// When it was, in epoch seconds; `None` for a process that went without a word.
    at: Option<i64>,
    /// It in words, the agent named by its role and item.
    pub line: String,
}

fn plain(site: &Site, key: &str) -> bool {
    site.path(key).is_some_and(|p| is_plain_file(&p))
}

/// Why an agent that did not finish ended, in words, from the last thing the shift log says of
/// it, else from its exit status.
fn why(site: &Site, agent: &str, exit: Option<&str>) -> String {
    let log = crate::shift_log::text(site);
    if let Some(left) = agents::last_said(&log, agent).and_then(|line| Left::of_line(&line)) {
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

/// When `agent`, which ended, did so by its record; `None` when it left none.
fn ended_at(site: &Site, agent: &str) -> Option<i64> {
    let own = site.for_shift(agent);
    let record = if plain(&own, "ended") {
        own.path("ended")
    } else {
        agents::worker_result(site, agent, "exit").and_then(|_| own.path("worker-result"))
    };
    let written = record?.metadata().ok()?.modified().ok()?;
    let at = written.duration_since(UNIX_EPOCH).ok()?.as_secs();
    i64::try_from(at).ok()
}

/// The last thing `agent` did that its Coordinator is to hear of.
fn of(site: &Site, agent: &str) -> Option<News> {
    agents::worker_result(site, agent, "started")?;
    let news = |key: String, at: Option<i64>, what: &str| {
        Some(News {
            agent: agent.to_owned(),
            key,
            at,
            line: format!("{} {what}", agent_line::words(agent)),
        })
    };
    if let Some(how) = end(site, agent) {
        return news(ENDED.to_owned(), ended_at(site, agent), &how);
    }
    if !agents::running(site, agent) {
        return None;
    }
    // One that ended since it was asked whether it runs is told by the next look.
    let wrote = agents::quiet_since(site, agent)?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    let quiet = i64::try_from(wrote).ok()? + crate::idle::window(site) * 60;
    news(
        format!("quiet:{wrote}"),
        Some(quiet),
        &format!(
            "still runs and has written nothing for {} minutes: read its output, then wait again or stop it",
            crate::idle::window(site)
        ),
    )
}

/// Whether `news` was told, to whoever asked.
fn is_told(site: &Site, news: &News) -> bool {
    agents::worker_result(site, &news.agent, TOLD).as_deref() == Some(news.key.as_str())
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
        .filter(|news| !is_told(site, news))
        .collect()
}

/// What the agents did that a conversation silent since `at`, in epoch seconds, cannot have heard,
/// though `ns wait-agents` may have told it: a host that does not go on when a command of its ends
/// leaves the answer unread.
#[must_use]
pub fn unheard_since(site: &Site, at: i64) -> Vec<News> {
    processes(site)
        .iter()
        .filter_map(|agent| of(site, agent))
        .filter(|news| match news.at {
            Some(then) => then >= at,
            None => !is_told(site, news),
        })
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

/// Keep that `news` was told.
///
/// # Errors
/// The agent's worker result could not be written.
pub fn tell(site: &Site, news: &News) -> io::Result<()> {
    agents::add_to_result(site, &news.agent, TOLD, &news.key)
}
