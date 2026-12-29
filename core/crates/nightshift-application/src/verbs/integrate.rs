//! `ns integrate`: merge a Builder's finished work into the shift's own worktrees, repository by
//! repository, once nobody writes or reads it and the review that was asked for read what is there.

mod merging;
mod own;
mod reviews;

use std::cell::Cell;
use std::path::{Path, PathBuf};

use crate::checkout::git;
use crate::checkout::repositories;
use crate::checkout::worktree_cleanup::{sweep, Swept, When, BUSY};
use crate::checkout::worktree_release;
use crate::crew::cast;
use crate::crew::competition;
use crate::crew::integration;
use crate::crew::integration::Part;
use crate::crew::reading;
use crate::crew::resources;
use crate::crew::review_steps;
use crate::crew::review_steps::{Said, Steps};
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::receipt::commit_credit;
use crate::receipt::receipts;
use crate::shift::punch_file;
use crate::shift::shift_log;
use nightshift_domain::punch::ItemState;
use nightshift_domain::review_step::Step;
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_domain::{agent_line, fits, gates, punch};

const USAGE: &str = include_str!("../../usage/integrate.txt");

#[derive(Default)]
struct Opts {
    project: Option<PathBuf>,
    shift: String,
    item: String,
    candidate: u32,
    repositories: Vec<String>,
    /// Why the review the plan asks for was not made.
    unreviewed: String,
    /// The other item that the commits made since this one's review belong to.
    commits_of: String,
    /// The check that failed on the merged work, when that is what is recorded.
    check_failed: String,
}

fn usage_error(message: &str) -> u8 {
    eprintln!("integrate: {message}");
    2
}

fn parse(args: &[String]) -> Result<Opts, u8> {
    let mut o = Opts::default();
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        if matches!(flag.as_str(), "-h" | "--help") {
            print!("{USAGE}");
            return Err(2);
        }
        let known = [
            "--project",
            "--shift",
            "--item",
            "--candidate",
            "--repository",
            "--without-review",
            "--commits-of",
            "--check-failed",
        ];
        if !known.contains(&flag.as_str()) {
            return Err(usage_error(&format!("unknown argument: {flag}")));
        }
        let value = rest
            .next()
            .cloned()
            .ok_or_else(|| usage_error(&format!("{flag} needs a value")))?;
        match flag.as_str() {
            "--project" => o.project = Some(value.into()),
            "--shift" => o.shift = value,
            "--item" => o.item = value,
            "--repository" => o.repositories.push(value),
            "--without-review" => value.trim().clone_into(&mut o.unreviewed),
            "--commits-of" => value.trim().clone_into(&mut o.commits_of),
            "--check-failed" => value.trim().clone_into(&mut o.check_failed),
            _ => {
                o.candidate = value
                    .parse()
                    .ok()
                    .filter(|n| (1..=999).contains(n))
                    .ok_or_else(|| usage_error("--candidate counts from 1"))?;
            }
        }
    }
    if o.item.is_empty() {
        return Err(usage_error("--item is required"));
    }
    Ok(o)
}

fn ok(line: &str) {
    println!("ok {line}");
}

/// The item whose work is merged, in the shift that owns it.
struct Work<'a> {
    o: &'a Opts,
    site: Site,
    shift: String,
    /// Whether the item's box is ticked, so nobody can be started on it.
    ticked: bool,
    receipt: PathBuf,
    /// The Builder, or the candidate's; `None` when the Coordinator built the item itself.
    agent: Option<String>,
    /// How many rounds of review the item had, when it goes on although the last one left it
    /// unsettled.
    spent_after: Cell<Option<u32>>,
}

/// The gates of the punch list `text` that seem to be one repository's and name none of the
/// workspace's.
pub(super) fn gates_wrong(site: &Site, text: &str) -> Vec<String> {
    let names = repository_names(site);
    gates::wrong(text, &names.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Refuses each gate of [`gates_wrong`].
pub(super) fn gates_named(site: &Site, text: &str) -> Result<(), u8> {
    let wrong = gates_wrong(site, text);
    for why in &wrong {
        super::refuse(&format!("gates {why}"), Some(GATES_REPAIR));
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(1)
    }
}

/// What to do about a gate that names no repository.
pub(super) const GATES_REPAIR: &str = "under ## Gates write a repository's check as - <repository>: with the command in backticks on the same line, and a check of the whole shift as the command alone";

fn repository_names(site: &Site) -> Vec<String> {
    repositories::selected(site)
        .unwrap_or_default()
        .into_iter()
        .map(|r| r.name)
        .collect()
}

/// The Builder whose candidate the competition of the item took. Refused while nothing was taken,
/// or when `o` names another candidate.
fn taken(o: &Opts, site: &Site, shift: &str) -> Result<String, u8> {
    let Some(taken) = integration::chosen(site, &o.item) else {
        return Err(super::refuse(
            &format!("candidate the competition of item {} has no verdict yet", o.item),
            Some(&format!(
                "see where it stands with ns competition show --item {}, then record the verdict with ns competition count or ns competition judge",
                o.item
            )),
        ));
    };
    let named = agent_name(shift, AgentRole::Candidate(o.candidate), &o.item);
    if o.candidate == 0 || named == taken {
        return Ok(taken);
    }
    Err(super::refuse(
        &format!(
            "candidate {} was not taken: the verdict is for the work of {}",
            o.candidate,
            agent_line::words(&taken)
        ),
        Some("leave out --candidate to merge the one taken; parts of another are brought over by hand onto it"),
    ))
}

fn open(o: &Opts) -> Result<Work<'_>, u8> {
    let project = o.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|e| {
        let (what, repair) = super::unusable(&e);
        super::refuse(&what, Some(&repair))
    })?;
    let named = Some(o.shift.clone()).filter(|s| !s.is_empty());
    let site = Site::choose(&workspace, named).map_err(|e| {
        super::refuse(
            &format!("shift {e}"),
            Some("name the shift with --shift or NIGHTSHIFT_SHIFT"),
        )
    })?;
    let shift = site.selected_shift().unwrap_or_default();
    if site.layout().agent_field(&shift, "parent").is_some() {
        return Err(super::refuse(
            &format!("shift {shift} is an agent's"),
            Some("the Coordinator merges the work of its Builders"),
        ));
    }
    worktree_release::ours(&site).map_err(|(why, repair)| super::refuse(&why, Some(&repair)))?;
    let text = punch_file::text(&site);
    gates_named(&site, &text)?;
    let items = punch::items(&text);
    let misnamed = if o.commits_of == o.item {
        Some(format!("{} is this item, not another one", o.item))
    } else {
        let there = items.iter().any(|i| i.id == o.commits_of);
        (!there).then(|| punch::no_item(&text, &o.commits_of))
    };
    if let Some(why) = misnamed.filter(|_| !o.commits_of.is_empty()) {
        return Err(super::refuse(
            &format!("commits-of {why}"),
            Some("name the item the later commits belong to by the id on its line"),
        ));
    }
    let (label, ticked) = items
        .into_iter()
        .find(|i| i.id == o.item)
        .map(|i| (i.label, i.state == ItemState::Ticked))
        .ok_or_else(|| {
            super::refuse(
                &format!("item {}", punch::no_item(&text, &o.item)),
                Some("name the item by the id on its line"),
            )
        })?;
    let base = receipts::base(&site, &label, Some(&o.item));
    let competes = nightshift_domain::competition::of_label(&text, &label).is_some();
    if o.candidate > 0 {
        let name = agent_name(&shift, AgentRole::Candidate(o.candidate), &o.item);
        if site.layout().agent_field(&name, "item").is_none() {
            let built = competition::agents(&site, &shift, &o.item, false)
                .into_iter()
                .map(|one| one.number);
            return Err(super::refuse(
                &format!(
                    "candidate {}",
                    fits::CANDIDATE.refusal(&o.candidate.to_string(), built)
                ),
                Some("list them with ns competition show"),
            ));
        }
    }
    let agent = if competes || o.candidate > 0 {
        Some(taken(o, &site, &shift)?)
    } else {
        reading::builder_of(&site, &shift, &o.item, &base)
    };
    Ok(Work {
        o,
        receipt: receipts::dir(&site).join(format!("{base}.md")),
        site,
        shift,
        ticked,
        agent,
        spent_after: Cell::default(),
    })
}

impl Work<'_> {
    fn parts(&self) -> Result<Vec<Part>, u8> {
        let Some(agent) = &self.agent else {
            return Ok(Vec::new());
        };
        let all = integration::parts(&self.site, agent).map_err(|why| unread(&why))?;
        let unknown = self
            .o
            .repositories
            .iter()
            .find(|name| !all.iter().any(|p| p.repository == **name));
        if let Some(name) = unknown {
            let worked = all
                .iter()
                .map(|p| p.repository.as_str())
                .filter(|repository| !repository.is_empty());
            return Err(super::refuse(
                &format!(
                    "repository {}",
                    fits::WORKED_REPOSITORY.refusal(name, worked)
                ),
                Some(&format!(
                    "name a repository {} worked in, or leave out --repository for all of them",
                    agent_line::words(agent)
                )),
            ));
        }
        Ok(all)
    }

    fn chosen(&self, p: &Part) -> bool {
        self.o.repositories.is_empty() || self.o.repositories.contains(&p.repository)
    }

    fn steps(&self) -> Steps<'_> {
        Steps {
            site: &self.site,
            item: &self.o.item,
        }
    }

    /// Refuses each of `wrong`. Answers whether there was nothing.
    fn refused(wrong: &[(String, String)]) -> bool {
        for (why, repair) in wrong {
            super::refuse(why, Some(repair));
        }
        wrong.is_empty()
    }

    /// Record that the item's work is in the shift, at the commits its checkouts stand on.
    fn integrated<'b>(&self, places: impl Iterator<Item = (&'b str, &'b Path)>) {
        let revisions = places
            .filter_map(|(repository, dir)| {
                Some((review_steps::place(&self.site, repository), git::head(dir)?))
            })
            .collect();
        let said = Said {
            revisions,
            ..Said::default()
        };
        self.steps().tell_once(Step::Integrated, said);
    }

    /// Tear down what was prepared for the Builder `agent`, whose work is done.
    fn give_back(&self, agent: &str) {
        if let Err(why) = resources::release(&self.site.for_shift(agent)) {
            println!("warn resources {why}");
        }
    }

    /// The checks the item's changes call for, each with the folder to run it in.
    fn checks(&self, parts: &[Part]) {
        let text = punch_file::text(&self.site);
        let names = repository_names(&self.site);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let touched = match integration::touched(&self.site, parts) {
            Ok(touched) => touched,
            Err(why) => {
                println!("warn checks the changed repositories could not be read, so every check counts: {why}");
                Vec::new()
            }
        };
        let folder = crate::checkout::work_target::work_target(&self.site)
            .unwrap_or_else(|_| self.site.workspace().to_path_buf());
        for gate in gates::of(&text, &names) {
            let Some(name) = gate.repository else {
                ok(&format!(
                    "check shared, in {}: {}",
                    folder.display(),
                    gate.command
                ));
                continue;
            };
            if let Some((_, path)) = touched.iter().find(|(r, _)| *r == name) {
                ok(&format!(
                    "check {name}, in {}: {}",
                    path.display(),
                    gate.command
                ));
            }
        }
    }
}

/// Refuse because what stands between the work and its merge could not be read.
fn unread(why: &str) -> u8 {
    super::refuse(
        &format!("work {why}"),
        Some("settle what it names, then run this again"),
    )
}

/// Say which review lines of the plan cannot be read, so ask for no review of `item`.
fn warn_unread_reviews(site: &Site, item: &str) {
    for line in &cast::places(site).1 {
        let names = line.item.as_ref().and_then(|i| i.id.as_deref());
        if line.line == "Review" && names.is_none_or(|id| id == item) {
            println!("warn plan {line}; no review is asked for by that line");
        }
    }
}

fn integrate(o: &Opts) -> Result<(), u8> {
    let work = open(o)?;
    if !o.check_failed.is_empty() {
        shift_log::note(
            &work.site,
            &format!("a check failed on item {}: {}", o.item, o.check_failed),
        );
        work.steps().tell_once(Step::CheckFailed, Said::default());
        ok(&format!(
            "check the failure of {} is on record; have it fixed with ns start-agent --item {} --follow-up \"<what failed>\", or fix it in the shift yourself",
            o.check_failed, o.item
        ));
        return Ok(());
    }
    warn_unread_reviews(&work.site, &o.item);
    let mut before = work.parts()?;
    for part in &mut before {
        if let Err(why) = part.look_through() {
            println!(
                "warn {} its ignored files were not all seen: {why}",
                part.name()
            );
        }
    }
    let built = before
        .iter()
        .any(|p| p.holds_work() || !p.private.is_empty());
    let busy = |agent: &String| crate::crew::agents::busy(&work.site, agent);
    let Some(agent) = work.agent.clone().filter(|a| built || busy(a)) else {
        if let Some(agent) = &work.agent {
            ok(&format!(
                "work {} ended and left nothing to merge",
                agent_line::words(agent)
            ));
            work.give_back(agent);
        }
        work.own_work()?;
        work.checks(&[]);
        release(&work.site);
        return Ok(());
    };
    let Some(good) = work.merge_all(&agent, &before) else {
        return Err(1);
    };
    let after = work.parts()?;
    if let Err(e) = commit_credit::write(&work.site, &work.receipt, Some(&agent)) {
        println!("warn receipt its commits were not written: {e}");
    }
    let missing: Vec<&str> = after.iter().filter(|p| p.waits()).map(Part::name).collect();
    if missing.is_empty() {
        if good {
            work.only_the_taken(&agent)?;
            work.integrated(
                after
                    .iter()
                    .map(|p| (p.repository.as_str(), p.into.as_path())),
            );
        }
        work.give_back(&agent);
        work.checks(&after);
    } else {
        println!("warn still to merge: {}", missing.join(", "));
    }
    release(&work.site);
    if good {
        Ok(())
    } else {
        Err(1)
    }
}

/// Take away the worktrees of ticked items that need nothing more. The merge stands whatever comes
/// of it.
fn release(site: &Site) {
    match sweep(site, When::Working) {
        Ok(Swept::Busy) => ok(BUSY),
        Ok(Swept::Looked(all)) => {
            for one in all {
                if one.needs_attention() {
                    println!("warn {one}");
                } else {
                    ok(&one.to_string());
                }
            }
        }
        Err(why) => println!("warn worktrees {why}"),
    }
}

/// `ns integrate --item ID [--shift NAME] [--candidate N] [--repository NAME ...]
/// [--without-review REASON] [--project DIR]`.
pub fn run(args: &[String]) -> u8 {
    match parse(args).and_then(|o| integrate(&o)) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
