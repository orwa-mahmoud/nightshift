//! What `ns start-agent` was asked for: its flags, the agent they name, and the choices it refuses.

use std::fmt::Write as _;
use std::path::PathBuf;

use crate::crew::cast;
use crate::crew::worker;
use crate::host::hosts;
use crate::project::site::Site;
use nightshift_domain::shift_records::AgentRole;
use nightshift_domain::worker_choice::launch_choice;

use crate::verbs::quoted;

const USAGE: &str = include_str!("../../../usage/start-agent.txt");

#[derive(Default)]
pub(super) struct Opts {
    pub(super) project: PathBuf,
    pub(super) item: String,
    pub(super) host: String,
    /// The provider connection of that host; empty for its default one.
    pub(super) connection: String,
    pub(super) parent: String,
    pub(super) review: bool,
    /// The candidate of the item's competition this agent builds, from 1; 0 for none.
    pub(super) candidate: u32,
    /// Which Judge of the item's competition this agent is, from 1; 0 for none.
    pub(super) judge: u32,
    pub(super) model: String,
    pub(super) effort: String,
    /// The name of a custom agent, from `agents.custom`.
    pub(super) custom: String,
    /// The agent id of a subagent of the coordinator's own session that works the item.
    pub(super) subagent: String,
    /// What a Builder that goes on is asked to do now.
    pub(super) follow_up: String,
    pub(super) extra: Vec<String>,
}

impl Opts {
    /// Keeps the value of a valued flag in the option it names.
    fn set(&mut self, flag: &str, v: String) {
        match flag {
            "--project" => self.project = PathBuf::from(v),
            "--item" => self.item = v,
            "--host" => crate::verbs::take_place(&v, &mut self.host, &mut self.connection),
            "--shift" => self.parent = v,
            "--model" => self.model = v,
            "--effort" => self.effort = v,
            "--subagent" => self.subagent = v,
            "--follow-up" => v.trim().clone_into(&mut self.follow_up),
            _ => self.custom = v,
        }
    }

    /// The role this agent runs as; which review of its item a Reviewer makes is read later.
    pub(super) fn role(&self) -> AgentRole {
        if self.review {
            AgentRole::Review(1)
        } else if self.candidate > 0 {
            AgentRole::Candidate(self.candidate)
        } else if self.judge > 0 {
            AgentRole::Judge(self.judge)
        } else {
            AgentRole::Builder
        }
    }

    /// Whether the role reads and reports without changing the work: a reviewer or a judge.
    pub(super) fn reads_only(&self) -> bool {
        self.review || self.judge > 0
    }

    /// The flag that names the role again on a retry.
    fn role_flag(&self) -> String {
        if self.review {
            " --review".to_owned()
        } else if self.candidate > 0 {
            format!(" --candidate {}", self.candidate)
        } else if self.judge > 0 {
            format!(" --judge {}", self.judge)
        } else {
            String::new()
        }
    }
}

pub(super) fn usage_error(message: &str) -> u8 {
    eprintln!("start-agent: {message}");
    2
}

pub(super) fn parse(args: &[String]) -> Result<Opts, u8> {
    let o = parse_flags(args)?;
    if o.item.is_empty() {
        return Err(usage_error(
            "--item needs the item id, the letters and digits of its <!-- id: --> comment",
        ));
    }
    if u8::from(o.review) + u8::from(o.candidate > 0) + u8::from(o.judge > 0) > 1 {
        return Err(usage_error(
            "--review, --candidate and --judge name three different roles; pass one",
        ));
    }
    if !o.follow_up.is_empty() && o.reads_only() {
        return Err(usage_error(
            "--follow-up is for a Builder; start a new review instead",
        ));
    }
    check_custom(&o)?;
    if !o.subagent.is_empty() {
        let followed: Vec<&str> = hosts::names()
            .into_iter()
            .filter(|h| hosts::field(h, "SUBAGENTS").as_deref() == Some("1"))
            .collect();
        if !followed.contains(&o.host.as_str()) {
            return Err(usage_error(&format!(
                "--subagent names a subagent whose work Nightshift can follow; pass --host {}",
                followed.join(" or ")
            )));
        }
        if !o.extra.is_empty() {
            return Err(usage_error(
                "a subagent is already running; arguments after -- are not used",
            ));
        }
        if !o
            .subagent
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(usage_error(
                "--subagent needs the agent id the Agent tool returned",
            ));
        }
    }
    Ok(o)
}

/// The options the arguments set, as given; the exit status when they ask for the usage or are
/// not ones the verb takes.
fn parse_flags(args: &[String]) -> Result<Opts, u8> {
    let mut o = Opts {
        project: crate::verbs::host_project(),
        ..Opts::default()
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--candidate" | "--judge" => {
                let number = args
                    .get(i + 1)
                    .and_then(|v| v.parse::<u32>().ok())
                    .filter(|n| (1..=999).contains(n));
                let Some(number) = number else {
                    return Err(usage_error(&format!("{a} needs its number, from 1")));
                };
                if a == "--candidate" {
                    o.candidate = number;
                } else {
                    o.judge = number;
                }
                i += 2;
            }
            "--project" | "--item" | "--host" | "--shift" | "--model" | "--effort" | "--custom"
            | "--subagent" | "--follow-up" => {
                let Some(v) = args.get(i + 1).cloned() else {
                    return Err(usage_error(&format!("{a} needs a value")));
                };
                o.set(a, v);
                i += 2;
            }
            "--review" => {
                o.review = true;
                i += 1;
            }
            "--" => {
                o.extra = args[i + 1..].to_vec();
                break;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            _ => return Err(usage_error(&format!("unknown argument: {a}"))),
        }
    }
    Ok(o)
}

/// Takes the agent `--host` names in the project of `site`: a host as it is, and an agent the
/// project added as `--custom` names it. With neither, the plan says who it is.
pub(super) fn take_named(site: &Site, o: &mut Opts) -> Result<(), u8> {
    if o.host.is_empty() || hosts::known(&o.host) {
        return Ok(());
    }
    if let Some(why) = cast::no_agent(site, &o.host) {
        return Err(usage_error(&why));
    }
    if !o.connection.is_empty() {
        return Err(usage_error(&format!(
            "{} is an agent of the project's own, which has no connections",
            o.host
        )));
    }
    o.custom = std::mem::take(&mut o.host);
    check_custom(o)
}

/// Checks what goes with a custom agent, which takes no host, model, effort or extra arguments.
pub(super) fn check_custom(o: &Opts) -> Result<(), u8> {
    if o.custom.is_empty() {
        return Ok(());
    }
    if !o.host.is_empty() {
        return Err(usage_error("--custom and --host cannot both be set"));
    }
    if !worker::custom_name_ok(&o.custom) {
        return Err(usage_error("--custom needs the name from agents.custom"));
    }
    if !o.model.is_empty() || !o.effort.is_empty() || !o.extra.is_empty() {
        return Err(usage_error("a custom agent runs the command in rules.json; --model, --effort and extra arguments are not added"));
    }
    Ok(())
}

/// The command that starts the agent `o` asks for again, on `model` at `effort`.
pub(super) fn retry(o: &Opts, model: &str, effort: &str) -> String {
    let mut cmd = if o.custom.is_empty() {
        format!(
            "ns start-agent --item {} --host {}",
            quoted(&o.item),
            quoted(&crate::verbs::place(&o.host, &o.connection))
        )
    } else {
        format!(
            "ns start-agent --item {} --custom {}",
            quoted(&o.item),
            quoted(&o.custom)
        )
    };
    cmd.push_str(&o.role_flag());
    for (flag, v) in [
        ("--shift", o.parent.as_str()),
        ("--model", model),
        ("--effort", effort),
        ("--follow-up", &o.follow_up),
    ] {
        if !v.is_empty() {
            nightshift_domain::put!(cmd, " {flag} {}", quoted(v));
        }
    }
    cmd.push_str(" --");
    for a in &o.extra {
        nightshift_domain::put!(cmd, " {}", quoted(a));
    }
    cmd
}

/// What to do about a model or an effort the host does not take.
pub(in crate::verbs) const CHOICE_REPAIR: &str =
    "change the model or the effort, then run this again";

/// Refuses a model and an effort the agent's host cannot take together.
pub(super) fn check_choice(o: &Opts) -> Result<(), u8> {
    if !o.custom.is_empty() || o.model.is_empty() && o.effort.is_empty() {
        return Ok(());
    }
    launch_choice(&hosts::spelling(&o.host), &o.model, &o.effort, &o.extra)
        .map(drop)
        .map_err(|e| crate::verbs::refuse(&format!("worker {e}"), Some(CHOICE_REPAIR)))
}
