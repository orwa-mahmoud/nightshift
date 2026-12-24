//! `ns start-agent`: start an item's Builder, its Reviewer, or a Builder or Judge of its competition.
//! One verdict per line; a refusal is followed by its repair. Exit 0 started, 1 refused, 2 usage.

mod prompts;
mod reader;
mod seat;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use nightshift_domain::agent_line;
use nightshift_domain::commit_policy::Commits;
use nightshift_domain::layout::AGENT_RECORD;
use nightshift_domain::leaving::Why;
use nightshift_domain::plan_records::HostSeat;
use nightshift_domain::punch::{items, no_open_item, ItemState};
use nightshift_domain::reading::Read;
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_domain::team::Team;
use nightshift_domain::worker_choice::launch_choice;
use nightshift_infra::lock::PidLock;
use nightshift_infra::prompt::Prompt;
use nightshift_infra::site::Site;
use nightshift_infra::work_target::Worktree;
use nightshift_infra::{
    agents, allowance, cast, checkouts, control, gate_usage, hosts, own_work, receipts, recovery,
    resources, review_steps, shift_log, shift_records, subagent_work, usage, work_target, worker,
    workspace, worktree_release,
};

use super::quoted;

const USAGE: &str = include_str!("../../usage/start-agent.txt");

/// How many times the site lock is tried, 0.2 seconds apart, before a start is refused.
const LOCK_TRIES: u32 = 150;

/// The role of an agent that builds one item, as its name carries it.
const AGENT_ROLE: &str = nightshift_domain::shift_records::BUILDER;

#[derive(Default)]
struct Opts {
    project: PathBuf,
    item: String,
    host: String,
    parent: String,
    review: bool,
    /// The candidate of the item's competition this agent builds, from 1; 0 for none.
    candidate: u32,
    /// Which Judge of the item's competition this agent is, from 1; 0 for none.
    judge: u32,
    model: String,
    effort: String,
    /// The name of a custom agent, from `agents.custom`.
    custom: String,
    /// The agent id of a subagent of the coordinator's own session that works the item.
    subagent: String,
    /// What a Builder that goes on is asked to do now.
    follow_up: String,
    extra: Vec<String>,
}

/// Removes the worktree at `wt` that this start just made and no agent worked in, through the
/// checkout `co` when it is there.
fn remove_worktree(co: &Path, wt: &Path) {
    if co.as_os_str().is_empty() || !co.is_dir() {
        remove(wt);
        return;
    }
    git(
        co,
        &["worktree", "remove", "--force", &wt.display().to_string()],
    );
    if wt.exists() {
        remove(wt);
        // The folder is gone, so this only drops Git's record of it, and of no other.
        git(co, &["worktree", "remove", &wt.display().to_string()]);
    }
}

/// The last commit of `branch` in the checkout `co`; empty when it has no such branch.
fn tip(co: &Path, branch: &str) -> String {
    git(
        co,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .unwrap_or_default()
}

/// Deletes the agent's `branch` in the checkout `co` when it has no commit past `base` and is
/// not checked out.
fn drop_branch(co: &Path, branch: &str, base: &str) {
    if tip(co, branch) == base && nightshift_infra::git::branch(co).as_deref() != Some(branch) {
        git(co, &["branch", "-D", branch]);
    }
}

impl Opts {
    /// Keeps the value of a valued flag in the option it names.
    fn set(&mut self, flag: &str, v: String) {
        match flag {
            "--project" => self.project = PathBuf::from(v),
            "--item" => self.item = v,
            "--host" => self.host = v,
            "--shift" => self.parent = v,
            "--model" => self.model = v,
            "--effort" => self.effort = v,
            "--subagent" => self.subagent = v,
            "--follow-up" => v.trim().clone_into(&mut self.follow_up),
            _ => self.custom = v,
        }
    }

    /// The role this agent runs as; which review of its item a Reviewer makes is read later.
    fn role(&self) -> AgentRole {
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
    fn reads_only(&self) -> bool {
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

fn usage_error(message: &str) -> u8 {
    eprintln!("start-agent: {message}");
    2
}

fn parse(args: &[String]) -> Result<Opts, u8> {
    let o = parse_flags(args)?;
    if o.item.is_empty()
        || !o
            .item
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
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
        project: super::host_project(),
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
fn take_named(site: &Site, o: &mut Opts) -> Result<(), u8> {
    if o.host.is_empty() || hosts::known(&o.host) {
        return Ok(());
    }
    if let Some(why) = cast::no_agent(site, &o.host) {
        return Err(usage_error(&why));
    }
    o.custom = std::mem::take(&mut o.host);
    check_custom(o)
}

/// Checks what goes with a custom agent, which takes no host, model, effort or extra arguments.
fn check_custom(o: &Opts) -> Result<(), u8> {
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

fn ok(line: &str) {
    println!("ok {line}");
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn remove(path: &Path) {
    let gone = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(e) = gone {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("start-agent: {} was not removed: {e}", path.display());
        }
    }
}

/// Removes the folder `dir` when nothing is left in it.
fn remove_empty(dir: &Path) {
    if fs::read_dir(dir).is_ok_and(|mut e| e.next().is_none()) {
        remove(dir);
    }
}

/// The agent being started, and what it takes back when a step fails.
struct Agent<'a> {
    o: &'a Opts,
    role: AgentRole,
    /// The checkouts a Reviewer or a Judge reads; none for a Builder.
    reads: Vec<Read>,
    /// The name of its item's receipt.
    receipt: String,
    /// Who commits its work, as the plan says.
    commits: Commits,
    /// A Builder's own number, which its worktrees' resources go by; `None` for a reader.
    index: Option<u32>,
    parent: Site,
    site: Site,
    name: String,
    /// The item's line in the punch list, which names its receipt.
    label: String,
    dir: PathBuf,
    resume: bool,
    /// For one that is resumed: its records as they stood, which a start that comes to nothing
    /// puts back.
    before: Vec<worker::Before>,
    model: String,
    effort: String,
    /// The character it acts as and its skills, as its record names them; empty for neither.
    acts: String,
    /// The plan's words its place came from.
    place: String,
    /// When this start began: a worktree that was there before is no work of its own.
    began: SystemTime,
}

/// Whether the worktree at `wt` was made after `began`, by the link file Git writes with it.
fn made_since(wt: &Path, began: SystemTime) -> bool {
    fs::symlink_metadata(wt.join(nightshift_infra::git::GIT_FOLDER))
        .and_then(|m| m.modified())
        .is_ok_and(|made| made >= began)
}

impl Agent<'_> {
    /// The agent as a sentence names it: `the Builder of item ab12`.
    fn words(&self) -> String {
        agent_line::words(&self.name)
    }

    /// Who the agent is, as its instructions open.
    fn you(&self) -> String {
        format!(
            "Nightshift: you are {} in the shift {}. Your records are called {}",
            self.words(),
            self.shift(),
            self.name
        )
    }

    /// The shift that hands the item out.
    fn shift(&self) -> String {
        self.parent.selected_shift().unwrap_or_default()
    }

    /// The index its worker runs with: a Builder's own, and for a reader that of the one whose
    /// work it reads, whose prepared resources are there; `None` when it reads several.
    fn serves(&self) -> Option<u32> {
        let first = self.reads.first().map(|r| r.owner.as_str());
        let Some(owner) = first else {
            return self.index;
        };
        self.reads
            .iter()
            .all(|r| r.owner == owner)
            .then(|| resources::index(&self.parent.for_shift(owner)))?
    }

    /// The worktrees its records name, one for each repository.
    fn own(&self) -> Vec<Worktree> {
        checkouts::recorded(&self.site)
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.worktree)
            .collect()
    }

    /// Remove the worktrees this start made, and each branch that has no commit of its own.
    fn take_back_worktrees(&self) {
        for w in self.own() {
            let co = w.checkout.as_path();
            if w.path != self.site.workspace() && w.path != co && w.path.exists() {
                if !made_since(&w.path, self.began) {
                    // It was found, not made, and nobody looked at what it holds.
                    continue;
                }
                remove_worktree(co, &w.path);
            }
            if co.is_dir() && !w.base.is_empty() {
                drop_branch(co, &w.branch, &w.base);
            }
        }
    }

    /// Take back the agent's folder, its worktrees, and each branch that has no commit of its own. A
    /// resumed agent keeps everything, its records as they stood, but its resources, which it gets
    /// again when it goes on. A reader has nothing of its own but its records.
    fn undo(&self) {
        // Nobody works in its worktrees now, so what was prepared for it goes first. What cannot
        // be torn down stays on record with the worktrees it belongs to.
        let held = resources::release(&self.site);
        if let Err(why) = &held {
            eprintln!("start-agent: {why}");
        }
        if self.resume || held.is_err() {
            if let Some(armed) = self.site.path("armed") {
                remove(&armed);
            }
            self.before.iter().for_each(worker::Before::put_back);
            return;
        }
        let folder = checkouts::folder(&self.site);
        self.take_back_worktrees();
        if let Some(folder) = folder.filter(|dir| dir.is_dir()) {
            checkouts::clear_folder(&folder);
        }
        self.drop_page();
        remove(&self.dir);
        if let Some(up) = self.dir.parent() {
            remove_empty(up);
        }
    }

    /// Take back an agent whose worker never ran, and say what is left of it.
    fn withdraw(&self, work: &Path) -> String {
        review_steps::over(&self.site, true);
        self.undo();
        if self.resume {
            format!("its work in {} is left as it is", work.display())
        } else {
            "nothing is left of this start".to_owned()
        }
    }

    /// Record in the item's review that it is asked for, or that a fix of it begins.
    fn tell_review(&self) {
        let steps = review_steps::Steps {
            site: &self.parent,
            item: &self.o.item,
        };
        match self.role {
            AgentRole::Review(number) => steps.asked(&self.name, number, &self.reads),
            AgentRole::Builder | AgentRole::Candidate(_) => steps.taken_up(&self.name),
            AgentRole::Judge(_) => {}
        }
    }

    /// Whether the agent's record already names the subagent it is declared with.
    fn same_subagent(&self) -> bool {
        !self.o.subagent.is_empty()
            && agents::subagent(&self.parent, &self.name).as_ref() == Some(&self.o.subagent)
    }

    /// Whether the agent already there ended and left no work. A reader leaves what it found, and a
    /// subagent that goes on keeps the count of what it did before.
    fn spent(&self) -> bool {
        !self.role.reads_only()
            && !self.same_subagent()
            && nightshift_infra::state_dir::is_plain_folder(&self.dir)
            && !self.site.is_live()
            && !self.own().iter().any(own_work::any)
    }

    /// Take away the worktrees of an agent that ended with no work, each looked at once more. Answers
    /// why one stays; what it holds is then gone on from.
    fn clear_spent(&self) -> Result<(), String> {
        for w in self.own().iter().filter(|w| w.path.exists()) {
            if w.path != self.site.workspace() && w.path != w.checkout {
                worktree_release::clear_spent(w)?;
            }
        }
        Ok(())
    }

    /// The worktree Git still lists whose folder cannot be reached, and why: what it holds is not
    /// known, and starting again would make another in its place.
    fn unreachable(&self) -> Option<(Worktree, String)> {
        self.own()
            .into_iter()
            .find_map(|w| worktree_release::unreachable(&w).map(|why| (w, why)))
    }

    /// What its worktrees hold, told apart from what they hold later: each commit they stood on and
    /// each file that is changed, new or Git's to ignore.
    fn holds(&self) -> Vec<Option<String>> {
        self.own()
            .iter()
            .flat_map(|w| {
                // The link back to the workspace is written there as the worker starts.
                let link = format!(":(exclude){}", workspace::LINK_FILE);
                let status = [
                    "status",
                    "--porcelain",
                    "--ignored",
                    "--untracked-files=all",
                    "--",
                    ".",
                    &link,
                ];
                let log = ["reflog", "show", "--format=%H", "HEAD"];
                let head = ["rev-parse", "HEAD"];
                [
                    git(&w.path, &status),
                    git(&w.path, &log),
                    git(&w.path, &head),
                ]
            })
            .collect()
    }

    /// The worktree that does not stand on its own branch and holds a commit, with the command that
    /// puts it there: going on in it would leave that commit behind.
    fn astray(&self) -> Option<(String, String)> {
        self.own().iter().find_map(|w| {
            let head = nightshift_infra::git::head(&w.path)?;
            let side = own_work::sides(w, None).ok()?.into_iter().find(|s| {
                s.commit == head
                    && nightshift_infra::git::branch(&w.path).as_ref() != Some(&w.branch)
            })?;
            Some((
                format!(
                    "commit {} in {} is {}, not on {}",
                    side.short(),
                    w.path.display(),
                    side.place(),
                    w.branch
                ),
                own_work::bring_back(w, &side),
            ))
        })
    }

    /// The agent, model and effort it runs on, as a `Builder:` line writes them.
    fn seat_words(&self) -> String {
        nightshift_domain::worker_seats::render(&nightshift_domain::worker_seats::Seat::Host {
            host: self.o.host.clone(),
            model: self.model.clone(),
            effort: self.effort.clone(),
        })
    }

    /// Who it is: the custom agent, or the host with its model and effort.
    fn who(&self) -> String {
        if self.o.custom.is_empty() {
            self.seat_words()
        } else {
            self.o.custom.clone()
        }
    }

    /// Who it is, with the character and the skills it works with, as the shift log says it.
    fn who_acts(&self) -> String {
        let who = self.who();
        if self.acts.is_empty() {
            who
        } else {
            format!("{who} {}", self.acts)
        }
    }

    /// What it does in the folder it works from, as the shift log says it.
    fn at(&self) -> &'static str {
        if self.role.reads_only() {
            "reading"
        } else {
            "worktree"
        }
    }

    fn log(&self, line: &str) {
        if let Err(e) = shift_log::append(&self.parent, line) {
            eprintln!("start-agent: the shift log was not written: {e}");
        }
    }

    /// The command that makes this start again, ending in the `--` more of its host's options follow.
    fn retry(&self) -> String {
        retry(self.o, &self.model, &self.effort)
    }
}

/// The command that starts the agent `o` asks for again, on `model` at `effort`.
fn retry(o: &Opts, model: &str, effort: &str) -> String {
    let mut cmd = if o.custom.is_empty() {
        format!(
            "ns start-agent --item {} --host {}",
            quoted(&o.item),
            quoted(&o.host)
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

/// The parent shift, checked: a live shift in a project that keeps several, not an agent, with no stop
/// order.
fn parent_site(o: &Opts) -> Result<Site, u8> {
    let ws = workspace::workspace_root(&o.project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        super::refuse(&what, Some(&repair))
    })?;
    let ns = workspace::records_folder(&ws);
    if !nightshift_infra::state_dir::is_plain_folder(&ns) {
        return Err(super::refuse(
            &format!("workspace {}", workspace::no_records(&ws)),
            Some("run Setup in the project first"),
        ));
    }
    let named = (!o.parent.is_empty()).then(|| o.parent.clone());
    let probe = Site::open(&ws, None).map_err(|_| {
        super::refuse(
            &format!("workspace {}", workspace::no_records(&ws)),
            Some("run Setup in the project first"),
        )
    })?;
    if !probe.keeps_shifts() {
        return Err(super::refuse("layout this workspace keeps one shift at a time", Some("preview the move to the current layout with ns migrate-state, make it with --apply, then run this again")));
    }
    let site = Site::choose(&ws, named).map_err(|e| {
        super::refuse(
            &format!("shift {e}"),
            Some("name the shift that hands the item out with --shift or NIGHTSHIFT_SHIFT"),
        )
    })?;
    let parent = site.selected_shift().unwrap_or_default();
    if site.layout().agent_field(&parent, "parent").is_some() {
        return Err(super::refuse(
            &format!(
                "shift {parent} is {}, which hands out no items",
                agent_line::words(&parent)
            ),
            Some("name the shift it works for with --shift"),
        ));
    }
    if !site.is_live() {
        return Err(super::refuse(
            &format!("shift {parent} is not running"),
            Some("start the shift first; an agent works an item of a running shift"),
        ));
    }
    worktree_release::ours(&site).map_err(|(why, repair)| super::refuse(&why, Some(&repair)))?;
    if site.path("stop").is_some_and(|s| s.exists()) {
        return Err(super::refuse(
            &format!("stop shift {parent} has a stop-work order, so it starts no agent"),
            Some("start the shift again first"),
        ));
    }
    Ok(site)
}

/// What to do about a model or an effort the host does not take.
pub(super) const CHOICE_REPAIR: &str = "change the model or the effort, then run this again";

/// Refuses a model and an effort the agent's host cannot take together.
fn check_choice(o: &Opts) -> Result<(), u8> {
    if !o.custom.is_empty() || o.model.is_empty() && o.effort.is_empty() {
        return Ok(());
    }
    launch_choice(&hosts::spelling(&o.host), &o.model, &o.effort, &o.extra)
        .map(drop)
        .map_err(|e| super::refuse(&format!("worker {e}"), Some(CHOICE_REPAIR)))
}

/// An ended agent with work is resumed in place: its ending and stop order lifted, armed again.
fn resume(h: &mut Agent, running: &str) -> Result<(), u8> {
    if h.site.is_live() {
        return Err(super::refuse(
            &format!("agent {} has already started", h.words()),
            Some(running),
        ));
    }
    let Some(rel) = nightshift_domain::layout::shift_dir(h.site.state(), &h.name) else {
        return Err(super::refuse(
            &format!("agent {} has already started", h.words()),
            Some(running),
        ));
    };
    h.resume = true;
    let lock_dir = h
        .site
        .state()
        .root()
        .join(rel)
        .join(nightshift_domain::layout::RUNTIME_FOLDER)
        .join(".resume-lock");
    let Some(held) = PidLock::acquire(&lock_dir, 20) else {
        h.resume = false;
        return Err(super::refuse(
            &format!("agent {} is being started by another command", h.words()),
            Some("check its status and try again"),
        ));
    };
    if h.site.is_live() {
        drop(held);
        h.resume = false;
        return Err(super::refuse(
            &format!("agent {} has already started", h.words()),
            Some(running),
        ));
    }
    h.before = ["ended", "stop", AGENT_RECORD, "follow-ups"]
        .iter()
        .filter_map(|key| h.site.path(key))
        .map(|file| worker::Before::of(&file))
        .collect();
    for key in ["ended", "stop"] {
        if let Some(p) = h.site.path(key) {
            remove(&p);
        }
    }
    let armed = h.site.path("armed").unwrap_or_default();
    if fs::write(&armed, "").is_err() {
        drop(held);
        h.before.iter().for_each(worker::Before::put_back);
        h.resume = false;
        return Err(super::refuse(
            &format!("armed could not write {}", armed.display()),
            Some(&super::write_again(&h.site)),
        ));
    }
    drop(held);
    Ok(())
}

/// Ends the work of the agent `name` when its worker crashed, which ended nothing, so its item can
/// go on.
fn close_abandoned(h: &Agent, name: &str) -> Result<(), u8> {
    if !agents::abandoned(&h.parent, name) {
        return Ok(());
    }
    let site = h.parent.for_shift(name);
    agents::left(&site, Why::Crashed, None);
    h.log(&agent_line::line(
        name,
        "ended without clocking out; the item is handed out again",
    ));
    if nightshift_infra::shift_end::end(&site, "its process ended early") {
        return Ok(());
    }
    Err(super::refuse(
        &format!(
            "agent {} ended early and could not be closed",
            agent_line::words(name)
        ),
        Some("run ns doctor, then run this again"),
    ))
}

/// Write the agent's record, or take back everything when it cannot be.
fn write_record(h: &Agent) -> Result<(), u8> {
    let record = h.site.path(AGENT_RECORD).unwrap_or_default();
    let text = record_text(h);
    let written = record
        .parent()
        .is_some_and(|d| fs::create_dir_all(d).is_ok())
        && nightshift_infra::write::replace(&record, &text).is_ok();
    if !written {
        h.undo();
        return Err(super::refuse(
            &format!(
                "agent its record {} could not be written",
                h.site.name(AGENT_RECORD)
            ),
            Some(&super::write_again(&h.site)),
        ));
    }
    Ok(())
}

/// The agent's folder, made or resumed, and its record written.
fn claim(h: &mut Agent, legacy: &Path) -> Result<(), u8> {
    let running = "look at it with ns status; an agent still at work is left as it is";
    close_abandoned(h, &h.name)?;
    if let Some(before) = h.review().filter(|n| *n > 1) {
        // A review that crashed while the work changed is over; this one starts fresh.
        let earlier = agent_name(&h.shift(), AgentRole::Review(before - 1), &h.o.item);
        close_abandoned(h, &earlier)?;
    }
    if let Some((w, why)) = h.unreachable() {
        return Err(super::refuse(
            &format!("worktree of {} cannot be reached, so what it holds is not known: {why}", h.words()),
            Some(&format!(
                "bring the disk or the folder back, then run this again; only when it was deleted for good, `git -C \"{}\" worktree remove \"{}\"` drops Git's record of it",
                w.checkout.display(),
                w.path.display()
            )),
        ));
    }
    let mut before = None;
    if h.spent() {
        match h.clear_spent() {
            Ok(()) => {
                before = Some(allowance::keep(&h.site));
                h.undo();
                ok(&format!(
                    "agent {} already done - it had ended with no work; its folder was cleared to start again",
                    h.words()
                ));
            }
            Err(why) => println!("warn worktree of {} is gone on with: {why}", h.words()),
        }
    }
    if let Some((what, back)) = h.astray() {
        return Err(super::refuse(
            &format!("worktree {what}"),
            Some(&format!("put it there with `{back}`, then run this again")),
        ));
    }
    let exists = |p: &Path| fs::symlink_metadata(p).is_ok();
    if exists(&h.dir) || exists(legacy) {
        resume(h, running)?;
    }
    if !h.resume {
        if !h.o.follow_up.is_empty() {
            return Err(super::refuse(
                &format!("agent {} has no work yet to follow up on", h.words()),
                Some("start it on the item without --follow-up first"),
            ));
        }
        make_agent_dir(h, running)?;
        if let Some(Err(e)) = before.map(|kept| allowance::put_back(&h.site, &kept)) {
            eprintln!(
                "start-agent: what {} had read of its allowance was not kept: {e}",
                h.words()
            );
        }
    }
    if h.keep_follow_up().is_err() {
        h.undo();
        return Err(super::refuse(
            "agent the instruction could not be kept with its records",
            Some(&super::write_again(&h.site)),
        ));
    }
    write_record(h)
}

/// Makes the agent's new folder; one another start made first is refused as `running`.
fn make_agent_dir(h: &Agent, running: &str) -> Result<(), u8> {
    if let Some(up) = h.dir.parent() {
        if fs::create_dir_all(up).is_err() {
            return Err(super::refuse(
                &format!("agent its folder {} could not be made", up.display()),
                Some(&super::write_again(&h.site)),
            ));
        }
    }
    let Err(e) = fs::create_dir(&h.dir) else {
        return Ok(());
    };
    if fs::symlink_metadata(&h.dir).is_ok() {
        return Err(super::refuse(
            &format!("agent {} has already started", h.words()),
            Some(running),
        ));
    }
    Err(super::refuse(
        &format!(
            "agent its folder {} could not be made: {e}",
            h.dir.display()
        ),
        Some(&super::write_again(&h.site)),
    ))
}

/// The agent's record: its shift and item, its role when it is not the item's only Builder, the
/// seat it takes in a competition, its custom agent, and what it was given: the agent it runs on,
/// its character and skills, and the plan's words they came from.
fn record_text(h: &Agent) -> String {
    let mut text = format!(
        "parent={}\nitem={}\n",
        h.parent.selected_shift().unwrap_or_default(),
        h.o.item
    );
    let role = h.role.word();
    if role != AGENT_ROLE {
        text.push_str("role=");
        text.push_str(&role);
        text.push('\n');
    }
    if h.o.candidate > 0 || h.o.judge > 0 {
        // Who takes the seat, for the record of the item's competition.
        text.push_str("seat=");
        text.push_str(&h.who());
        text.push('\n');
    }
    if !h.o.custom.is_empty() {
        text.push_str("worker=");
        text.push_str(&h.o.custom);
        text.push('\n');
    }
    let runs_on = if h.o.custom.is_empty() {
        &h.o.host
    } else {
        &h.o.custom
    };
    for (field, value) in [
        (cast::HOST_FIELD, runs_on),
        (cast::MODEL_FIELD, &h.model),
        (cast::EFFORT_FIELD, &h.effort),
        (cast::ACTS_FIELD, &h.acts),
        (cast::PLACE_FIELD, &h.place),
    ] {
        if !value.is_empty() {
            nightshift_domain::put!(text, "{field}={value}\n");
        }
    }
    if let Some(index) = h.index {
        nightshift_domain::put!(text, "{}={index}\n", resources::INDEX_FIELD);
    }
    text.push_str(&agents::starter_lines());
    text
}

/// The agent's worktree, made by the Start worktree phase from the parent's current commit.
fn worktree(h: &Agent) -> Result<PathBuf, u8> {
    let exe = std::env::current_exe().unwrap_or_default();
    let out = Command::new(exe)
        .args(["start-preflight", "--project"])
        .arg(h.site.workspace())
        .args(["--phase", "worktree"])
        .env("NIGHTSHIFT_SHIFT", &h.name)
        .stdin(Stdio::null())
        .output();
    let (good, text) = match out {
        Ok(o) => (
            o.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        ),
        Err(e) => (false, e.to_string()),
    };
    for line in text.lines() {
        if ["warn ", "refuse ", "explain ", "repair ", "ok worktree "]
            .iter()
            .any(|p| line.starts_with(p))
        {
            println!("{line}");
        }
    }
    if !good {
        h.undo();
        return Err(super::refuse(
            "worktree the agent has no worktree",
            Some("fix what the worktree step named, then run this again"),
        ));
    }
    let Ok(work) = work_target::work_target(&h.site) else {
        h.undo();
        return Err(super::refuse(
            "worktree the folder the agent would work in cannot be found",
            Some("run ns doctor, then run this again"),
        ));
    };
    if work_target::work_target(&h.parent).ok().as_ref() == Some(&work) {
        h.undo();
        let parent = h.parent.selected_shift().unwrap_or_default();
        return Err(super::refuse(
            &format!("worktree shift {parent} works without a worktree of its own, so an agent would write the same files"),
            Some("set shift.isolation to worktree in the shift's rules file and start the shift again, or work the item in the shift itself"),
        ));
    }
    Ok(work)
}

/// Start the agent's worker: a custom one from the rules, or the host's headless CLI.
fn launch(
    h: &Agent,
    custom: Option<&worker::Custom>,
    work: &Path,
    scope: &str,
    program: &str,
) -> Result<u32, u8> {
    let o = h.o;
    let exe = std::env::current_exe().unwrap_or_default();
    let parent = h.parent.selected_shift().unwrap_or_default();
    let prompt = cast::prompt(&h.site, h.prompt()).map_err(|why| {
        let left = h.withdraw(work);
        super::refuse(
            &format!("character {why}"),
            Some(&format!("run this again; {left}")),
        )
    })?;
    let env: Vec<(String, String)> = h
        .serves()
        .map(|index| (resources::INDEX.to_owned(), index.to_string()))
        .into_iter()
        .collect();
    // The log keeps why, since nothing else is left of an agent that never ran.
    let refused = |why: &str, repair: &str| {
        h.log(&agent_line::line(
            &h.name,
            &format!("could not be started: {why}"),
        ));
        let left = h.withdraw(work);
        super::refuse(&format!("worker {why}"), Some(&format!("{repair}; {left}")))
    };
    if let Some(c) = custom {
        let pid =
            worker::custom_launch(&h.site, &exe, c, work, &prompt, &parent, &env).map_err(|e| {
                refused(
                    &format!("the custom agent {} could not be started: {e}", c.name),
                    &format!("check that {} is on PATH and can run", c.bin),
                )
            })?;
        tell_held_back(&prompt, &c.name);
        return Ok(pid);
    }
    let project_env = hosts::field(&o.host, "PROJECT_ENV").unwrap_or_default();
    let project_env = project_env.split_whitespace().next().unwrap_or("");
    let out = h.site.path("worker-output").unwrap_or_default();
    let spec = worker::Spec {
        ns: &exe,
        host: &o.host,
        work,
        project_env,
        output: &out,
        scope,
        prompt: &prompt,
        model: &h.model,
        effort: &h.effort,
        extra: &o.extra,
        env: &env,
        connection: "",
    };
    let pid = worker::start_background(&h.site, &spec).map_err(|e| {
        let (why, repair) = e.words(&o.host, program);
        refused(&why, &repair)
    })?;
    if !worker::owner_agent(&h.site).is_empty() {
        tell_held_back(&prompt, program);
    }
    Ok(pid)
}

/// Say what `program`, which takes its prompt as an argument, was not given there.
fn tell_held_back(prompt: &Prompt, program: &str) {
    if let Some(said) = prompt.held_back(program) {
        ok(&format!("private {said}"));
    }
}

/// Close the records of an agent whose worker is gone, its records and worktrees kept.
fn agents_close(h: &Agent) {
    if let Err(e) = control::agent_close(&h.parent, &h.name) {
        eprintln!("start-agent: {} was not closed: {e}", h.words());
    }
}

/// A host CLI that exits at once never worked the item: it is cleared and refused.
fn settle(h: &Agent, pid: u32, before: &[Option<String>]) -> Result<(), u8> {
    if nightshift_infra::worker::stays_up(pid) {
        return Ok(());
    }
    let out = h.site.path("worker-output").unwrap_or_default();
    let msg = worker::cli_text(&out);
    let (why, said) =
        nightshift_infra::agents::leaving(1, &nightshift_infra::agents::last_words(&out));
    nightshift_infra::agents::left(&h.site, why, said);
    h.log(&agent_line::line(
        &h.name,
        &format!("exited at once: {msg}"),
    ));
    let verdict = format!("worker the {} CLI exited at once: {msg}", h.o.host);
    review_steps::over(&h.site, true);
    if !h.resume && h.holds() != before {
        // It worked before it left: the next start goes on from what it made.
        if let Err(why) = resources::release(&h.site) {
            eprintln!("start-agent: {why}");
        }
        agents_close(h);
        return Err(super::refuse(
            &verdict,
            Some(&format!(
                "what it made is kept in its worktree; go on from it with {}",
                h.retry()
            )),
        ));
    }
    if h.resume {
        h.undo();
        return Err(super::refuse(
            &verdict,
            Some(&format!(
                "the worktree and branch were left as they are; {}",
                super::cli_repair(&h.o.host, &msg, &h.retry())
            )),
        ));
    }
    h.undo();
    let punch = h
        .parent
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let retry = super::cli_repair(&h.o.host, &msg, &h.retry());
    let asked = |said: &str| Some(said.to_owned()).filter(|s| !s.is_empty());
    let was = HostSeat {
        host: h.o.host.clone(),
        model: asked(&h.model),
        effort: asked(&h.effort),
    };
    let repair = nightshift_infra::agents::taken_over_by(&punch, &h.o.item, &was)
        .filter(|_| !h.role.reads_only())
        .map_or_else(
            || retry.clone(),
            |fallback| format!("hand the item to its fallback: {fallback}; or {retry}"),
        );
    Err(super::refuse(&verdict, Some(&repair)))
}

/// The host program an agent of the shift `parent` runs, at the launch scope; a custom agent has
/// none.
fn host_program(
    parent: &Site,
    o: &Opts,
    custom: Option<&worker::Custom>,
) -> Result<(String, String), u8> {
    Ok(if custom.is_some() {
        (String::new(), String::new())
    } else {
        let scope = recovery::effective_scope(parent, &o.host);
        let program = match worker::program(parent, &o.host, &scope) {
            Ok(p) => p,
            Err(e) => {
                return Err(super::refuse(
                    &format!("worker {e}"),
                    Some("work the item in the shift itself"),
                ));
            }
        };
        if hosts::on_path(&program).is_none() {
            return Err(super::refuse(
                &format!("worker {program} is not installed or not on PATH"),
                Some(&format!(
                    "install and sign in to the {} CLI, or work the item in the shift itself",
                    o.host
                )),
            ));
        }
        (scope, program)
    })
}

/// Count the agent's work from here: the time since an earlier end of it is nobody's work.
fn arm_usage(h: &Agent) -> std::io::Result<()> {
    if usage::mark_count(&h.site) == 0 {
        gate_usage::mark_arm(&h.site, &[])?;
    } else {
        usage::mark(&h.site, "", "resume", None, None, None)?;
    }
    usage::set_active(&h.site, Some(&h.label))
}

/// A subagent of the coordinator's own session works the item: it is the agent's worker, recorded
/// as one, with nothing launched.
fn declare(h: &Agent, work: &Path) -> Result<(), u8> {
    let o = h.o;
    let declared = subagent_work::Declared {
        id: &o.subagent,
        host: &o.host,
        model: &h.model,
        effort: &h.effort,
    };
    if let Err(why) = subagent_work::declare(&h.site, &h.parent, &h.label, &declared) {
        return Err(super::refuse(
            &format!("subagent {} was not recorded: {why}", o.subagent),
            Some(&super::write_again(&h.site)),
        ));
    }
    let verb = if h.resume {
        agent_line::RESUMED
    } else {
        agent_line::STARTED
    };
    h.log(&agent_line::line(
        &h.name,
        &format!(
            "{verb} (subagent {}, {} {}) · {}",
            o.subagent,
            h.at(),
            work.display(),
            h.who_acts()
        ),
    ));
    ok(&format!(
        "subagent {} is {} in {}",
        o.subagent,
        h.words(),
        work.display()
    ));
    if !h.acts.is_empty() {
        ok(&format!(
            "character it works {}: have the subagent run `{} --shift {}` first and work as that says",
            h.acts,
            cast::command(),
            h.name
        ));
    }
    if let AgentRole::Judge(number) = h.role {
        // It was started before it was declared, so whoever started it passes its orders on.
        ok(&format!(
            "tell subagent {}: {}",
            o.subagent,
            nightshift_infra::judging::orders(&h.parent, &h.shift(), &o.item, number)
        ));
    }
    Ok(())
}

/// A stop order that arrived while the worker started reaches it now; a host CLI that exited at
/// once is refused; a started worker is logged.
fn finish(
    h: &Agent,
    custom: bool,
    pid: u32,
    work: &Path,
    before: &[Option<String>],
) -> Result<(), u8> {
    let stopped = h.parent.path("stop").is_some_and(|s| s.exists())
        || h.site.path("stop").is_some_and(|s| s.exists());
    if stopped {
        if let Err(e) = control::agent_stop(&h.parent, &h.name, "stopped with its shift") {
            eprintln!("start-agent: {e}");
        }
        // The stop may have torn down its shift's resources before these were prepared.
        if let Err(why) = resources::release(&h.site) {
            eprintln!("start-agent: {why}");
        }
        return Err(super::refuse(
            &format!(
                "stop a stop-work order arrived while {} was starting, so it was stopped",
                h.words()
            ),
            Some("start the shift again before handing items out"),
        ));
    }
    let verb = if h.resume {
        agent_line::RESUMED
    } else {
        agent_line::STARTED
    };
    // Written before the worker has settled: one that leaves at once has still held the item.
    h.log(&agent_line::line(
        &h.name,
        &format!(
            "{verb} (pid {pid}, {} {}) · {}",
            h.at(),
            work.display(),
            h.who_acts()
        ),
    ));
    if !custom {
        settle(h, pid, before)?;
    }
    ok(&format!(
        "worker started for {} (pid {pid}) in {}",
        h.words(),
        work.display()
    ));
    if h.resume {
        ok(&format!("resumed {} in its worktree", h.words()));
    }
    Ok(())
}

/// Refuses an agent beyond what the punch list's `Builders:` line allows: more at once than it says,
/// or more of one agent than it names. An agent the line does not name is an item's own choice or
/// its fallback, and counts in the total alone, as does whoever takes an item over from one that
/// dropped out.
fn room_for(h: &Agent, list: &str) -> Result<(), u8> {
    let Some(allowed) = Team::of(list).builders else {
        return Ok(());
    };
    if h.role != AgentRole::Builder {
        return Ok(());
    }
    if allowed.at_once == 0 {
        return Err(super::refuse(
            "builders this shift works without Builders, as its Builders line says",
            Some("work the item in the shift itself"),
        ));
    }
    let parent = h.parent.selected_shift().unwrap_or_default();
    let prefix = format!("{parent}-{AGENT_ROLE}-");
    let working: Vec<String> = agents::of(&h.parent, &parent)
        .into_iter()
        .filter(|name| name.starts_with(&prefix) && *name != h.name)
        .filter(|name| agents::busy(&h.parent, name))
        .collect();
    let full = |words: &str| {
        Err(super::refuse(
            &format!("builders {words}, the most the shift's Builders line allows"),
            Some("keep working; start it when one of them ends, which ns status shows"),
        ))
    };
    let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
    if count(working.len()) >= allowed.at_once {
        return full(&format!(
            "{} of {} are at work",
            working.len(),
            allowed.at_once
        ));
    }
    let log = h
        .parent
        .path("shift-log")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    if agents::dropped_out(&log, &h.name) {
        return Ok(());
    }
    let Some(wanted) = allowed.wanted(&h.o.host, &h.model) else {
        return Ok(());
    };
    let field =
        |name: &str, key: &str| agents::worker_result(&h.parent, name, key).unwrap_or_default();
    let same = working
        .iter()
        .filter(|name| {
            field(name, "host") == h.o.host
                && allowed.same_seat(&h.o.host, &h.model, &field(name, "model"))
        })
        .count();
    if count(same) >= wanted {
        let seat =
            nightshift_domain::worker_seats::render(&nightshift_domain::worker_seats::Seat::Host {
                host: h.o.host.clone(),
                model: h.model.clone(),
                effort: String::new(),
            });
        return full(&format!("{same} of {wanted} on {seat} are at work"));
    }
    Ok(())
}

/// Refuses work that another agent holds: a checkout to read that its Builder still writes in, and
/// one to write in that is being read.
fn refuse_shared_work(parent: &Site, shift: &str, name: &str, reads: &[Read]) -> Result<(), u8> {
    if let Some(writer) = reader::writer(parent, shift, reads) {
        return Err(super::refuse(
            &format!(
                "reading {} is still working in the checkout to read",
                agent_line::words(writer)
            ),
            Some(&super::once_it_ended(shift, "start the review")),
        ));
    }
    let readers = reader::readers_of(parent, shift, name);
    if !readers.is_empty() {
        return Err(super::refuse(
            &format!(
                "worktree the work of {} is being read now, by {}",
                agent_line::words(name),
                readers
                    .iter()
                    .map(|reader| agent_line::words(reader))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Some(&super::once_it_ended(shift, "start it")),
        ));
    }
    Ok(())
}

/// The launch scope and the program of an agent's worker; `None` for a subagent, which runs already.
type Launched = Option<(String, String)>;

/// The agent with its place taken: which review it makes, what it reads, and its folder and
/// record, all decided while the site lock is held. `None` when the subagent it is declared with works
/// it already.
fn hand_out<'a>(
    o: &'a Opts,
    parent: Site,
    label: String,
    settled: &seat::Settled,
    custom: Option<&worker::Custom>,
    list: &str,
) -> Result<Option<(Agent<'a>, Launched)>, u8> {
    let parent_run = parent.selected_shift().unwrap_or_default();
    let receipt = receipts::base(&parent, &label, Some(&o.item));
    // Held from what is read and who is at work to the record that says so, so two starts never
    // take the same work to write and to read.
    let held = parent
        .path("lock")
        .and_then(|l| PidLock::acquire(&l, LOCK_TRIES))
        .ok_or_else(|| {
            super::refuse(
                "lock another change to the records holds the site lock",
                Some("run this again in a moment"),
            )
        })?;
    let (role, reads) = if o.reads_only() {
        reader::plan(&parent, &parent_run, &o.item, &receipt, o.role()).map_err(|why| {
            super::refuse(
                &format!("reading {why}"),
                Some("bring back or commit what it names, then run this again"),
            )
        })?
    } else {
        (o.role(), Vec::new())
    };
    let name = agent_name(&parent_run, role, &o.item);
    if !nightshift_domain::layout::shift_name_ok(&name) {
        return Err(super::refuse(
            &format!("agent {name} cannot name a folder: the shift's name is too long or holds a character a folder cannot"),
            None,
        ));
    }
    let Some(parent_rel) = nightshift_domain::layout::shift_dir(parent.state(), &parent_run) else {
        return Err(super::refuse(
            &format!("shift {parent_run} has no folder"),
            Some("start the shift first; an agent works an item of a running shift"),
        ));
    };
    refuse_shared_work(&parent, &parent_run, &name, &reads)?;
    let ns = parent.state().root().to_path_buf();
    let index = (!role.reads_only()).then(|| {
        resources::index(&parent.for_shift(&name))
            .filter(|n| *n > 0)
            .unwrap_or_else(|| resources::free_index(&parent, &parent_run))
    });
    let mut h = Agent {
        o,
        site: parent.for_shift(&name),
        dir: ns
            .join(&parent_rel)
            .join(nightshift_domain::layout::AGENTS_FOLDER)
            .join(format!("{}-{}", role.word(), o.item)),
        role,
        reads,
        receipt,
        commits: Commits::of(list),
        index,
        parent,
        name,
        label,
        resume: false,
        before: Vec::new(),
        model: o.model.clone(),
        effort: o.effort.clone(),
        acts: settled.acts.clone(),
        place: settled.words.clone(),
        began: SystemTime::now(),
    };
    room_for(&h, list)?;
    // Asked before the agent's records change.
    let launched = if o.subagent.is_empty() {
        Some(host_program(&h.parent, o, custom)?)
    } else {
        None
    };
    let legacy = ns
        .join(nightshift_domain::layout::SHIFTS_FOLDER)
        .join(&h.name);
    if h.same_subagent() && h.site.is_live() {
        ok(&format!(
            "already done: subagent {} is {}",
            o.subagent,
            h.words()
        ));
        return Ok(None);
    }
    claim(&mut h, &legacy)?;
    drop(held);
    Ok(Some((h, launched)))
}

fn start(mut o: Opts) -> Result<(), u8> {
    let parent = parent_site(&o)?;
    take_named(&parent, &mut o)?;
    let list = parent
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let Some(label) = items(&list)
        .into_iter()
        .find(|i| i.state == ItemState::Open && i.id == o.item)
        .map(|i| i.label)
    else {
        return Err(super::refuse(
            &format!("item {}", no_open_item(&list, &o.item)),
            Some("pass the id of an open item"),
        ));
    };
    let names_model = !o.model.is_empty() || !o.effort.is_empty();
    let settled = seat::settle(&parent, &mut o)?;
    if o.custom.is_empty() && !hosts::known(&o.host) {
        return Err(usage_error(&format!(
            "the plan names nobody for this agent. {}",
            super::hosts_to_pass()
        )));
    }
    check_choice(&o)?;
    if names_model {
        super::check_model(&o.host, &o.model, &o.effort)
            .map_err(|why| super::refuse(&format!("worker {why}"), Some(CHOICE_REPAIR)))?;
    }
    let o = &o;
    let custom = if o.custom.is_empty() {
        None
    } else {
        Some(worker::custom_load(&parent, &o.custom).map_err(|e| {
            let why = cast::no_agent(&parent, &o.custom).unwrap_or(e);
            super::refuse(&format!("worker {why}"), Some("name one of them, define it under agents.custom in rules.json, or work the item in the shift itself"))
        })?)
    };
    let given = hand_out(o, parent, label, &settled, custom.as_ref(), &list)?;
    let Some((h, launched)) = given else {
        return Ok(());
    };
    if let Err(why) = settled.keep(&h.parent) {
        h.undo();
        return Err(super::refuse(
            &format!("character {why}"),
            Some("fix what it names, then run this again"),
        ));
    }
    ok(&format!("agent {}: {}", h.name, h.words()));
    if let Some(index) = h.index {
        ok(&format!(
            "index {index} - {} for its own ports, databases and caches",
            resources::INDEX
        ));
    }
    let work = if h.role.reads_only() {
        h.borrow()?
    } else {
        worktree(&h)?
    };
    let armed = h.site.path("armed").unwrap_or_default();
    if fs::write(&armed, "").is_err() {
        h.undo();
        return Err(super::refuse(
            &format!("armed could not write {}", armed.display()),
            Some(&super::write_again(&h.site)),
        ));
    }
    h.tell_review();
    // A subagent's usage is armed when it is declared, at the moment it began.
    if launched.is_some() && shift_records::receipts_enabled(&h.site) && arm_usage(&h).is_err() {
        h.log(&agent_line::line(
            &h.name,
            "works without a usage record, so the item's receipt will not show its time and tokens",
        ));
    }
    let Some((scope, program)) = launched else {
        return declare(&h, &work);
    };
    let before = h.holds();
    let pid = launch(&h, custom.as_ref(), &work, &scope, &program)?;
    finish(&h, custom.is_some(), pid, &work, &before)
}

/// `ns start-agent --project DIR --item ID [--host HOST|--custom NAME] [--shift PARENT] [--review]
/// [--model NAME] [--effort LEVEL] [-- CLI-arg...]`.
pub fn run(args: &[String]) -> u8 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(code) => return code,
    };
    match start(o) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, retry};

    #[test]
    fn a_failed_follow_up_is_tried_again_with_its_instruction() {
        let asked = [
            "--item",
            "aa11",
            "--host",
            "codex",
            "--shift",
            "night",
            "--follow-up",
            "Fix the build.\nIt's red.",
        ]
        .map(str::to_owned);
        let again = parse(&asked).map(|o| retry(&o, "", "high"));
        assert_eq!(
            again.as_deref(),
            Ok("ns start-agent --item aa11 --host codex --shift night --effort high --follow-up 'Fix the build.\nIt'\\''s red.' --")
        );
    }
}
