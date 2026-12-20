//! `ns integrate`: merge a Builder's finished work into the shift's own worktrees, repository by
//! repository, once nobody writes or reads it and the review that was asked for read what is there.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::agent_line;
use nightshift_domain::gates;
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_infra::integration::{self, Part, Reviewed};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::worktree_cleanup::{sweep, When};
use nightshift_infra::{
    commit_credit, git, punch_file, reading, receipts, records, repositories, resources, shift_log,
};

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
            "--without-review" => o.unreviewed = value.trim().to_owned(),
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
    receipt: PathBuf,
    /// The Builder, or the candidate's; `None` when the Coordinator built the item itself.
    agent: Option<String>,
}

fn open(o: &Opts) -> Result<Work<'_>, u8> {
    let project = o.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|_| {
        super::refuse(
            &format!("workspace no workspace at {}", project.display()),
            Some("run Setup in the project first"),
        )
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
    let text = punch_file::text(&site);
    let label = nightshift_domain::punch::items(&text)
        .into_iter()
        .find(|i| i.id == o.item)
        .map(|i| i.label)
        .ok_or_else(|| {
            super::refuse(
                &format!("item no item {} in shift {shift}", o.item),
                Some("name the item by the id on its line"),
            )
        })?;
    let base = receipts::base(&site, &label, Some(&o.item));
    let agent = if o.candidate > 0 {
        let name = agent_name(&shift, AgentRole::Candidate(o.candidate), &o.item);
        if site.layout().agent_field(&name, "item").is_none() {
            return Err(super::refuse(
                &format!("candidate item {} has no candidate {}", o.item, o.candidate),
                Some("list them with ns competition show"),
            ));
        }
        Some(name)
    } else {
        reading::builder_of(&site, &shift, &o.item, &base)
    };
    Ok(Work {
        o,
        receipt: receipts::dir(&site).join(format!("{base}.md")),
        site,
        shift,
        agent,
    })
}

impl Work<'_> {
    fn parts(&self) -> Result<Vec<Part>, u8> {
        let Some(agent) = &self.agent else {
            return Ok(Vec::new());
        };
        let all = integration::parts(&self.site, agent).map_err(|why| {
            super::refuse(
                &format!("work {why}"),
                Some("settle what it names, then run this again"),
            )
        })?;
        let unknown = self
            .o
            .repositories
            .iter()
            .find(|name| !all.iter().any(|p| p.repository == **name));
        if let Some(name) = unknown {
            return Err(super::refuse(
                &format!(
                    "repository {} has no work in {name}",
                    agent_line::words(agent)
                ),
                Some("see each Builder's repositories with ns status"),
            ));
        }
        Ok(all)
    }

    fn chosen(&self, p: &Part) -> bool {
        self.o.repositories.is_empty() || self.o.repositories.contains(&p.repository)
    }

    /// What keeps `waiting` from being merged now, each with what to do about it.
    fn unready(&self, agent: &str, waiting: &[&Part]) -> Vec<(String, String)> {
        let (site, o) = (&self.site, self.o);
        let paths: Vec<&Path> = waiting
            .iter()
            .flat_map(|p| [p.path.as_path(), p.into.as_path()])
            .collect();
        let using = integration::using(site, &self.shift, agent, &paths);
        let mut out: Vec<(String, String)> = using
            .into_iter()
            .map(|who| {
                (
                    format!("work {who} is still at work on it"),
                    "run this again once it has ended, which ns status shows".to_owned(),
                )
            })
            .collect();
        let needed = integration::needs_review(site, &o.item) && o.unreviewed.is_empty();
        for p in waiting {
            let name = p.name();
            if p.dirty {
                out.push((
                    format!("{name} holds edits that are not committed in {}", p.path.display()),
                    format!("commit the reviewed edits there, new files included, on {}, then run this again", p.branch),
                ));
            }
            let again = format!(
                "start one with ns start-agent --item {} --review, or, when it cannot be made, say why with --without-review",
                o.item
            );
            match integration::reviewed(site, (&self.shift, agent, &o.item), p) {
                Reviewed::Changed(reader, at) if needed => out.push((
                    format!(
                        "{name} changed since {} read it: {} then, {} now",
                        agent_line::words(&reader),
                        at.short(),
                        p.now.short()
                    ),
                    again,
                )),
                Reviewed::Changed(reader, at) => println!(
                    "warn {name} changed since {} read it at {}",
                    agent_line::words(&reader),
                    at.short()
                ),
                Reviewed::No if needed => {
                    out.push((format!("{name} was not reviewed yet"), again));
                }
                Reviewed::No | Reviewed::As(_) => {}
            }
        }
        out
    }

    /// Merge one repository's work; what stands in the way stays in the shift's worktree.
    fn merge(&self, p: &Part) -> Result<(), (String, String)> {
        let (name, into) = (p.name(), p.into.display());
        let conflicts = || {
            git::read(&p.into, &["diff", "--name-only", "--diff-filter=U"], 16_384)
                .map_or_default(|(text, _)| text.lines().collect::<Vec<_>>().join(", "))
        };
        let settle = format!("settle it in {into} and commit, then run this again");
        if git::succeeds(&p.into, &["rev-parse", "--verify", "--quiet", "MERGE_HEAD"]) {
            return Err((
                format!("{name} a merge is still open in {into}: {}", conflicts()),
                settle,
            ));
        }
        let note = |field: &str, value: &str| {
            records::set(&p.record, field, value).map_err(|e| {
                (
                    format!("{name} its record was not written: {e}"),
                    "check that .nightshift/ is writable, then run this again".to_owned(),
                )
            })
        };
        if records::field(&p.record, integration::BEFORE).is_none() {
            note(integration::BEFORE, &git::head(&p.into).unwrap_or_default())?;
        }
        if !self.o.unreviewed.is_empty() {
            note(integration::UNREVIEWED, &p.now.commit)?;
        }
        let out = Command::new("git")
            .arg("-C")
            .arg(&p.into)
            .args(["merge", "--no-ff", "--no-edit", &p.branch])
            .stdin(Stdio::null())
            .output();
        let said = match out {
            Ok(o) if o.status.success() => return Ok(()),
            Ok(o) => format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(e) => e.to_string(),
        };
        let files = conflicts();
        if files.is_empty() {
            let last = said.trim_end().lines().last().unwrap_or("git failed");
            return Err((
                format!("{name} git could not merge {} in {into}: {last}", p.branch),
                "settle what Git named, then run this again".to_owned(),
            ));
        }
        Err((
            format!("{name} conflicts with the shift in {files}"),
            settle,
        ))
    }

    /// Merge what waits. Answers whether everything asked for is in.
    fn merge_all(&self, agent: &str, parts: &[Part]) -> bool {
        let mut waiting = Vec::new();
        for p in parts.iter().filter(|p| self.chosen(p)) {
            if p.waits() {
                waiting.push(p);
            } else if p.holds_work() {
                ok(&format!(
                    "{} already merged into {}",
                    p.name(),
                    p.into_branch
                ));
            } else {
                ok(&format!("{} nothing to merge", p.name()));
            }
        }
        let wrong = if waiting.is_empty() {
            Vec::new()
        } else {
            self.unready(agent, &waiting)
        };
        if !wrong.is_empty() {
            for (why, repair) in wrong {
                super::refuse(&why, Some(&repair));
            }
            return false;
        }
        if !waiting.is_empty() && !self.o.unreviewed.is_empty() {
            shift_log::note(
                &self.site,
                &format!(
                    "merging the work of {} without its review: {}",
                    agent_line::words(agent),
                    self.o.unreviewed
                ),
            );
        }
        let mut good = true;
        for p in waiting {
            match self.merge(p) {
                Ok(()) => ok(&format!(
                    "{} merged {} into {}, {} commit(s)",
                    p.name(),
                    p.branch,
                    p.into_branch,
                    p.commits
                )),
                Err((why, repair)) => {
                    good = false;
                    super::refuse(&why, Some(&repair));
                }
            }
        }
        good
    }

    /// The checks the item's changes call for, each with the folder to run it in.
    fn checks(&self, parts: &[Part]) {
        let text = punch_file::text(&self.site);
        let names: Vec<String> = repositories::selected(&self.site)
            .unwrap_or_default()
            .into_iter()
            .map(|r| r.name)
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let touched = match integration::touched(&self.site, parts) {
            Ok(touched) => touched,
            Err(why) => {
                println!("warn checks the changed repositories could not be read, so every check counts: {why}");
                Vec::new()
            }
        };
        let folder = nightshift_infra::work_target::work_target(&self.site)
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

fn integrate(o: &Opts) -> Result<(), u8> {
    let work = open(o)?;
    let Some(agent) = work.agent.clone() else {
        ok(&format!(
            "item {} has no Builder, so its work is in the shift already",
            o.item
        ));
        work.checks(&[]);
        return Ok(());
    };
    let before = work.parts()?;
    let good = work.merge_all(&agent, &before);
    let after = work.parts()?;
    if let Err(e) = commit_credit::write(&work.site, &work.receipt, Some(&agent)) {
        println!("warn receipt its commits were not written: {e}");
    }
    let missing: Vec<&str> = after.iter().filter(|p| p.waits()).map(Part::name).collect();
    if missing.is_empty() {
        if let Err(why) = resources::release(&work.site.for_shift(&agent)) {
            println!("warn resources {why}");
        }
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
        Ok(all) => {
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
