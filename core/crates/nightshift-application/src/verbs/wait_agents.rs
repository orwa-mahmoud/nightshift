//! `ns wait-agents`: wait for the next change of a shift's agents that run as their own processes,
//! as a background command whose end the Coordinator's host reports. It ends with one line: what
//! the agents did, that the shift is over, or that no agent is left to wait for.

use std::path::PathBuf;
use std::time::Duration;

use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{agent_news, agents, clock, deadline, idle};

const USAGE: &str = include_str!("../../usage/wait-agents.txt");
/// How often the agents are looked at.
const LOOK: Duration = Duration::from_secs(2);

fn fail(message: &str) -> u8 {
    eprintln!("wait-agents: {message}");
    1
}

fn parse(args: &[String]) -> Result<Site, String> {
    let (mut project, mut named) = (None, None);
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let slot = match flag.as_str() {
            "--project" => &mut project,
            "--shift" => &mut named,
            other => return Err(format!("unknown argument: {other}")),
        };
        *slot = Some(rest.next().ok_or_else(|| format!("{flag} needs a value"))?);
    }
    let project = project.map_or_else(super::host_project, PathBuf::from);
    let workspace = workspace_root(&project).map_err(|e| e.to_string())?;
    Site::choose(&workspace, named.cloned())
}

/// Why the shift needs nobody to wait any more; `None` while it goes on.
fn over(site: &Site) -> Option<&'static str> {
    if site.path("stop").is_some_and(|p| is_plain_file(&p)) {
        Some("was told to stop")
    } else if !site.is_live() {
        Some("has ended")
    } else if deadline::in_force(site).is_some_and(|at| clock::epoch_now() >= at) {
        Some("is past its deadline")
    } else {
        None
    }
}

/// The process that started this one, where the system says it: its end means nobody is left to
/// hear the answer.
#[cfg(unix)]
fn parent() -> u32 {
    std::os::unix::process::parent_id()
}

#[cfg(not(unix))]
fn parent() -> u32 {
    0
}

/// What ends the wait on this look; `None` while agents still run and none has news.
fn look(site: &Site, shift: &str, asked_by: u32) -> Option<String> {
    if let Some(why) = over(site) {
        return Some(format!("the shift {shift} {why}"));
    }
    if parent() != asked_by {
        return Some("the session that waited is gone".to_owned());
    }
    // Counted first: an agent that ends in between is still told.
    let running = agent_news::running(site);
    let news = agent_news::untold(site);
    if !news.is_empty() {
        for one in &news {
            if let Err(e) = agent_news::tell(site, one) {
                eprintln!("wait-agents: this may be told again: {e}");
            }
        }
        let lines: Vec<&str> = news.iter().map(|n| n.line.as_str()).collect();
        return Some(lines.join("; "));
    }
    if running == 0 {
        return Some(format!("no agent of the shift {shift} is left to wait for"));
    }
    None
}

/// Wait, and answer what ended it.
fn wait(site: &Site) -> String {
    let shift = site.selected_shift().unwrap_or_default();
    let asked_by = parent();
    loop {
        if let Some(answer) = look(site, &shift, asked_by) {
            return answer;
        }
        let from = clock::epoch_now();
        std::thread::sleep(LOOK);
        let to = clock::epoch_now();
        // The agents slept with the computer, and have not been silent all that time.
        if idle::computer_slept(LOOK.as_secs(), from, to) {
            agents::woke(site, to);
        }
    }
}

/// `ns wait-agents [--shift NAME] [--project DIR]`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return 1;
    }
    match parse(args) {
        Ok(site) => {
            println!("{}", wait(&site));
            0
        }
        Err(message) => fail(&message),
    }
}
