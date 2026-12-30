//! `ns start-agent`: start an item's Builder, its Reviewer, or a Builder or Judge of its competition.
//! One verdict per line; a refusal is followed by its repair. Exit 0 started, 1 refused, 2 usage.

mod launching;
mod options;
mod prompts;
mod reader;
mod records;
mod seat;
mod worktrees;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::checkout::checkouts;
use crate::checkout::git;
use crate::checkout::work_target::Worktree;
use crate::checkout::worktree_release;
use crate::crew::agents;
use crate::crew::cast;
use crate::crew::own_work;
use crate::crew::resources;
use crate::crew::review_rounds::Next;
use crate::crew::review_steps;
use crate::crew::worker;
use crate::host::hosts;
use crate::project::site::Site;
use crate::project::workspace;
use crate::receipt::receipts;
use crate::rules::policy_write;
use crate::shift::shift_log;
use crate::shift::shift_records;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::agent_line;
use nightshift_domain::commit_policy::Commits;
use nightshift_domain::item_closing;
use nightshift_domain::punch::{self, items, no_open_item, ItemState};
use nightshift_domain::reading::Read;
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_domain::team::Team;

use launching::{arm_usage, declare, finish, host_program, launch};
use options::{check_choice, parse, retry, take_named, usage_error, Opts};
use records::{claim, LOCK_TRIES};
use worktrees::{drop_branch, made_since, remove, remove_empty, remove_worktree, worktree};

pub(super) use options::CHOICE_REPAIR;

/// The role of an agent that builds one item, as its name carries it.
const AGENT_ROLE: &str = nightshift_domain::shift_records::BUILDER;

fn ok(line: &str) {
    println!("ok {line}");
}

/// The agent being started, and what it takes back when a step fails.
struct Agent<'a> {
    o: &'a Opts,
    role: AgentRole,
    /// The checkouts a Reviewer or a Judge reads; none for a Builder.
    reads: Vec<Read>,
    /// Which review it makes; `None` for any other role.
    next: Option<Next>,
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
            if w.path != self.site.workspace() && w.path != co && w.path.is_there() {
                if !made_since(&w.path, self.began) {
                    // It was found, not made, and nobody looked at what it holds.
                    continue;
                }
                remove_worktree(co, &w.path);
            }
            if co.holds_folder() && !w.base.is_empty() {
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
        if let Some(folder) = folder.filter(|dir| dir.holds_folder()) {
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
            AgentRole::Review(number) => {
                let round = self.next.map_or(number, |next| next.turn.round);
                steps.asked(&self.name, (number, round), &self.reads);
            }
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
            && crate::project::state_dir::is_plain_folder(&self.dir)
            && !self.site.is_live()
            && !self.own().iter().any(own_work::any)
    }

    /// Take away the worktrees of an agent that ended with no work, each looked at once more. Answers
    /// why one stays; what it holds is then gone on from.
    fn clear_spent(&self) -> Result<(), String> {
        for w in self.own().iter().filter(|w| w.path.is_there()) {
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
                    git::said(&w.path, &status),
                    git::said(&w.path, &log),
                    git::said(&w.path, &head),
                ]
            })
            .collect()
    }

    /// The worktree that does not stand on its own branch and holds a commit, with the command that
    /// puts it there: going on in it would leave that commit behind.
    fn astray(&self) -> Option<(String, String)> {
        self.own().iter().find_map(|w| {
            let head = crate::checkout::git::head(&w.path)?;
            let side = own_work::sides(w, None).ok()?.into_iter().find(|s| {
                s.commit == head
                    && crate::checkout::git::branch(&w.path).as_ref() != Some(&w.branch)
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
        seat::named(self.o, &self.model, &self.effort).text()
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

/// The parent shift, checked: a live shift in a project that keeps several, not an agent, with no stop
/// order.
fn parent_site(o: &Opts) -> Result<Site, u8> {
    let ws = workspace::workspace_root(&o.project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        super::refuse(&what, Some(&repair))
    })?;
    let ns = workspace::records_folder(&ws);
    if !crate::project::state_dir::is_plain_folder(&ns) {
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
    if site.path("stop").is_some_and(|s| s.is_there()) {
        return Err(super::refuse(
            &format!("stop shift {parent} has a stop-work order, so it starts no agent"),
            Some("start the shift again first"),
        ));
    }
    Ok(site)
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
    let log = crate::shift::shift_log::text(&h.parent);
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
        let seat = Seat::legacy(&h.o.host, Some(&h.model), None).text();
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
    (label, receipt, reviewer): (String, String, usize),
    settled: &seat::Settled,
    custom: Option<&worker::Custom>,
    list: &str,
) -> Result<Option<(Agent<'a>, Launched)>, u8> {
    let parent_run = parent.selected_shift().unwrap_or_default();
    // Held from what is read and who is at work to the record that says so, so two starts never
    // take the same work to write and to read.
    let held = super::hold_records(&parent, LOCK_TRIES)?;
    let reader::Plan { role, reads, next } = if o.reads_only() {
        reader::plan(
            &parent,
            (&parent_run, &o.item),
            &receipt,
            (o.role(), reviewer),
        )?
    } else {
        reader::Plan {
            role: o.role(),
            reads: Vec::new(),
            next: None,
        }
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
        next,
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
        began: crate::system::clock::now(),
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

/// The punch list of `parent`, each item added since the shift started given an id, as Start gave
/// the others theirs: an agent is started on an item by its id.
fn named_list(parent: &Site) -> Result<String, u8> {
    policy_write::assign_ids(parent).map_err(|e| {
        super::refuse(
            &format!("item an item without an id got none: {e}"),
            Some("see why the punch list cannot be written, then run this again"),
        )
    })?;
    Ok(crate::shift::punch_file::text(parent))
}

/// Work on the connection the agent of `parent` runs on from here on: what its worker's environment
/// gains. A subagent runs where its session does, and an agent that names no connection on its
/// host's default one, as its host finds it.
fn takes_on(parent: &Site, o: &mut Opts) -> Result<Vec<(String, String)>, u8> {
    if !o.custom.is_empty() {
        return Ok(Vec::new());
    }
    if !o.subagent.is_empty() {
        o.connection = shift_records::coordinator_seat(parent)
            .and_then(|seat| seat.connection)
            .unwrap_or_default();
        return Ok(Vec::new());
    }
    super::take_on(&o.host, &mut o.connection).map_err(|why| {
        super::refuse(
            &format!("worker {why}"),
            Some("name another connection with --host, then run this again"),
        )
    })
}

/// The agent the rules define as `name`; `None` when no name is given.
fn defined(parent: &Site, name: &str) -> Result<Option<worker::Custom>, u8> {
    if name.is_empty() {
        return Ok(None);
    }
    worker::custom_load(parent, name).map(Some).map_err(|e| {
        let why = cast::no_agent(parent, name).unwrap_or(e);
        super::refuse(
            &format!("worker {why}"),
            Some("name one of them, define it under agents.custom in rules.json, or work the item in the shift itself"),
        )
    })
}

fn start(mut o: Opts) -> Result<(), u8> {
    let parent = parent_site(&o)?;
    take_named(&parent, &mut o)?;
    let list = named_list(&parent)?;
    let listed = items(&list);
    let named = listed.iter().enumerate().find(|(_, i)| i.id == o.item);
    let label = match named {
        Some((nth, item)) if punch::item_is_open_work(&list, nth, item) => item.label.clone(),
        Some((nth, item)) if item.state == ItemState::Open && punch::item_is_closed(&list, nth) => {
            return Err(super::refuse(
                &item_closing::closed_without_work(&item.label),
                Some(item_closing::LEAVE_CLOSED),
            ));
        }
        _ => {
            return Err(super::refuse(
                &format!("item {}", no_open_item(&list, &o.item)),
                Some("pass the id of an open item"),
            ));
        }
    };
    let names_model = !o.model.is_empty() || !o.effort.is_empty();
    let receipt = receipts::base(&parent, &label, Some(&o.item));
    let reviewer = if o.review {
        reader::turn(&parent, &o.item, &receipt)
    } else {
        1
    };
    let settled = seat::settle(&parent, &mut o, (&receipt, reviewer))?;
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
    let connection = takes_on(&parent, &mut o)?;
    let o = &o;
    let custom = defined(&parent, &o.custom)?;
    let given = hand_out(
        o,
        parent,
        (label, receipt, reviewer),
        &settled,
        custom.as_ref(),
        &list,
    )?;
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
    let pid = launch(&h, custom.as_ref(), &work, (&scope, &program), &connection)?;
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
