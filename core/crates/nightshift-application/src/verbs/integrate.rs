//! `ns integrate`: merge a Builder's finished work into the shift's own worktrees, repository by
//! repository, once nobody writes or reads it and the review that was asked for read what is there.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_domain::agent_line;
use nightshift_domain::fits;
use nightshift_domain::gates;
use nightshift_domain::made_again::is_secret;
use nightshift_domain::punch::{self, ItemState};
use nightshift_domain::put;
use nightshift_domain::review_step::Step;
use nightshift_domain::shift_records::{agent_name, AgentRole};
use nightshift_domain::worktree_keep::named;
use nightshift_infra::checkouts::Checkout;
use nightshift_infra::integration::{self, Part, Reviewed, Since};
use nightshift_infra::review_steps::{self, Said, Steps};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::worktree_cleanup::{sweep, Swept, When, BUSY};
use nightshift_infra::{
    cast, checkouts, commit_credit, competition, git, own_work, process, punch_file, reading,
    receipts, records, repositories, resources, shift_log, work_target, worktree_release,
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

    /// Whether the plan asks for a review that nobody said could not be made.
    fn wants_review(&self) -> bool {
        integration::needs_review(&self.site, &self.o.item) && self.o.unreviewed.is_empty()
    }

    fn steps(&self) -> Steps<'_> {
        Steps {
            site: &self.site,
            item: &self.o.item,
        }
    }

    /// How a new review of the item is asked for.
    fn review_again(&self) -> String {
        let start = format!(
            "`ns start-agent --item {} --review --shift {}`",
            self.o.item, self.shift
        );
        if self.ticked {
            format!(
                "open the box of item {} again, then start one with {start}",
                self.o.item
            )
        } else {
            format!("start one with {start}")
        }
    }

    /// Say what else is in the worktree of `p`, this command's own line left out: it may have been
    /// typed there. A merge reads the branch and leaves that folder alone, so nothing waits for it.
    fn say_occupied(p: &Part) {
        if p.unreachable.is_some() || !p.path.is_dir() {
            return;
        }
        // One that cannot be told keeps the folder later, with the reason.
        let own = process::line();
        let inside: Vec<String> = process::inside(&p.path)
            .unwrap_or_default()
            .iter()
            .filter(|one| !own.contains(&one.pid))
            .map(ToString::to_string)
            .collect();
        if !inside.is_empty() {
            ok(&format!(
                "{} its folder stays while {} is in {}; the merge does not wait for that",
                p.name(),
                named(&inside),
                p.path.display()
            ));
        }
    }

    /// Say which files of `p` Git ignores and a merge leaves behind, and how one that belongs to the
    /// work comes along. A file that holds a secret is never the one to add.
    fn say_private(p: &Part) {
        if p.private.is_empty() {
            return;
        }
        let (secret, plain): (Vec<String>, Vec<String>) =
            p.private.iter().cloned().partition(|f| is_secret(f));
        let mut said = format!(
            "{} keeps files Git ignores in {}, which no merge brings along: {}",
            p.name(),
            p.path.display(),
            named(&[plain.clone(), secret].concat())
        );
        if let Some(first) = plain.first() {
            put!(
                said,
                "; add each one that belongs to the work, as with `git -C \"{}\" add -f \"{first}\"`, commit it and run this again",
                p.path.display()
            );
        }
        println!("warn {said}");
    }

    /// The agents at work in `paths`, each as what keeps the work from being merged.
    fn at_work(&self, agent: &str, paths: &[&Path]) -> Vec<(String, String)> {
        integration::using(&self.site, &self.shift, agent, paths)
            .into_iter()
            .map(|who| {
                (
                    format!("work {} is still at work on it", agent_line::words(&who)),
                    super::once_it_ended(&self.shift, "run this again"),
                )
            })
            .collect()
    }

    /// The findings on the work of `owner` that nobody settled, each with how it is settled.
    fn findings(&self, owner: &str) -> Vec<(String, String)> {
        let item = &self.o.item;
        integration::open_findings(&self.site, (&self.shift, owner, item))
            .into_iter()
            .map(|open| {
                let (review, f) = (open.review, open.finding);
                (
                    format!(
                        "finding {} of review {review} is open, {}: {}",
                        f.number,
                        f.weight(),
                        f.what
                    ),
                    format!(
                        "have it fixed and the fix reviewed: {}; or set it aside with `ns review set-aside --item {item} --review {review} --finding {} --why \"<reason>\" --shift {}`",
                        self.review_again(),
                        f.number,
                        self.shift
                    ),
                )
            })
            .chain(self.unread(owner))
            .collect()
    }

    /// The lines under the findings of the reviews of `owner`'s work that nobody can read as one.
    fn unread(&self, owner: &str) -> Vec<(String, String)> {
        integration::unread_findings(&self.site, (&self.shift, owner, &self.o.item))
            .into_iter()
            .map(|(review, page, line)| {
                (
                    format!("finding review {review} holds a line that cannot be read as one: {line:?}"),
                    format!(
                        "in {}, write it as - [ ] <number>. serious · <what is wrong>, with minor for a small one, or move it above the findings when it is none; then run this again",
                        page.display()
                    ),
                )
            })
            .collect()
    }

    /// What `reviewed` lacks of the review the plan asks for on `name`, now at `now`; `since` are
    /// the commits made after it, where they are known.
    fn unreviewed(
        &self,
        name: &str,
        reviewed: Reviewed,
        now: &str,
        since: &Since,
    ) -> Option<(String, String)> {
        let (item, shift) = (&self.o.item, &self.shift);
        let again = format!(
            "{}, or, when it cannot be made, say why with `ns integrate --item {item} --without-review \"<reason>\" --shift {shift}`",
            self.review_again()
        );
        match reviewed {
            Reviewed::As(_) => None,
            Reviewed::No => Some((format!("{name} was not reviewed yet"), again)),
            Reviewed::NoVerdict(reader) => Some((
                format!("{name} was read by {}, whose review ended without a verdict", agent_line::words(&reader)),
                format!("{again}; when its page holds what it found in words, record that with `ns review finding --item {item} --what \"<problem>\" --shift {shift}` and `ns review finish --item {item} --shift {shift}`"),
            )),
            Reviewed::Changed(reader, at) => {
                let mut what = since.changed.clone();
                if !since.edits.is_empty() {
                    what.push(format!(
                        "edits that are not committed: {}",
                        since.edits.join(", ")
                    ));
                }
                let made = if what.is_empty() {
                    String::new()
                } else {
                    format!(", since then {}", what.join("; "))
                };
                let theirs = |id: &str| {
                    format!("go on with `ns integrate --item {item} --commits-of {id} --shift {shift}`")
                };
                let repair = match &since.item {
                    _ if since.changed.is_empty() => again,
                    Some(other) => format!(
                        "what changed was built for item {other}: {}; or {again}",
                        theirs(other)
                    ),
                    None => format!(
                        "{again}; when those commits are another item's, {}, with that item's id in place of ID",
                        theirs("ID")
                    ),
                };
                Some((
                    format!(
                        "{name} changed since {} read it: {} then, {now} now{made}",
                        agent_line::words(&reader),
                        at.short()
                    ),
                    repair,
                ))
            }
        }
    }

    /// What keeps the branch of `p` from holding the work its Builder left.
    fn unsettled(p: &Part) -> Vec<(String, String)> {
        let name = p.name();
        if let Some(why) = &p.unreachable {
            return vec![(
                format!("{name} the worktree of its Builder cannot be reached, so what it holds is not known: {why}"),
                format!(
                    "bring the disk or the folder back, then run this again; only when it was deleted for good, `git -C \"{}\" worktree remove \"{}\"` drops Git's record of it",
                    p.history.display(),
                    p.path.display()
                ),
            )];
        }
        if let Some(command) = p.unfinished {
            return vec![(
                format!("{name} git {command} is not finished in {}", p.path.display()),
                format!(
                    "finish it there, or give it up, as `git -C \"{}\" status` says, then run this again",
                    p.path.display()
                ),
            )];
        }
        let own = work_target::Worktree::read(&p.record).ok().flatten();
        let mut out: Vec<(String, String)> = p
            .stray()
            .map(|side| {
                let back = own
                    .as_ref()
                    .map_or_default(|w| own_work::bring_back(w, side));
                (
                    format!(
                        "{name} commit {} is {}, not on {}",
                        side.short(),
                        side.place(),
                        p.branch
                    ),
                    format!("put it there with `{back}`, then run this again"),
                )
            })
            .collect();
        if p.dirty {
            out.push((
                format!("{name} holds edits that are not committed in {}", p.path.display()),
                format!("commit the reviewed edits there, new files included, on {}, then run this again", p.branch),
            ));
        } else if p.elsewhere && out.is_empty() {
            out.push((
                format!("{name} is not on {} in {}", p.branch, p.path.display()),
                format!(
                    "go back to it with `git -C \"{}\" checkout {}`, then run this again",
                    p.path.display(),
                    p.branch
                ),
            ));
        }
        out
    }

    /// Whether the commit `p` stands on was said to go on without its review.
    fn waived(p: &Part) -> bool {
        records::field(&p.record, integration::UNREVIEWED).as_ref() == Some(&p.now.commit)
    }

    /// What keeps the work of `parts` from counting as the item's, each with what to do about it:
    /// what is not settled in those that wait to be merged, and what any of them lacks of its
    /// review, however it came into the shift.
    fn unready(&self, agent: &str, parts: &[&Part]) -> Vec<(String, String)> {
        let work: Vec<&&Part> = parts
            .iter()
            .filter(|p| p.waits() || p.holds_work())
            .collect();
        if work.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<(String, String)> = work
            .iter()
            .filter(|p| p.waits())
            .flat_map(|p| Self::unsettled(p))
            .collect();
        let asked = integration::needs_review(&self.site, &self.o.item);
        let mut lacking = self.findings(agent);
        let mut unread = Vec::new();
        for p in work.iter().filter(|p| !Self::waived(p)) {
            let reviewed = integration::reviewed(&self.site, (&self.shift, agent, &self.o.item), p);
            if asked || p.waits() && reviewed != Reviewed::No {
                let now = p.now.short();
                unread.extend(self.unreviewed(p.name(), reviewed, &now, &Since::default()));
            }
        }
        if self.wants_review() {
            out.append(&mut unread);
        }
        // A finding is settled or set aside by name; saying why no review was made settles none.
        if asked {
            out.append(&mut lacking);
        }
        for (why, _) in unread.iter().chain(&lacking) {
            println!("warn {why}");
        }
        out
    }

    /// The candidates the verdict did not take whose work is in the shift all the same, and that no
    /// review of the shift has read there.
    fn not_taken(&self, agent: &str) -> Result<Vec<(String, Part)>, u8> {
        let mut out = Vec::new();
        for other in competition::agents(&self.site, &self.shift, &self.o.item, false) {
            if other.agent == agent {
                continue;
            }
            let all = integration::parts(&self.site, &other.agent).map_err(|why| {
                super::refuse(
                    &format!("work of {} {why}", agent_line::words(&other.agent)),
                    Some("settle what it names, then run this again"),
                )
            })?;
            let of = (&*self.shift, &*other.agent, &*self.o.item);
            out.extend(
                all.into_iter()
                    .filter(|p| p.merged && !p.built.is_empty() && !Self::waived(p))
                    .filter(|p| {
                        !matches!(integration::reviewed(&self.site, of, p), Reviewed::As(_))
                    })
                    .map(|p| (other.agent.clone(), p)),
            );
        }
        Ok(out)
    }

    /// Whether only what the item's verdict took counts as integrated: work of another candidate
    /// that came into the shift has to be reviewed there too.
    fn only_the_taken(&self, agent: &str) -> Result<(), u8> {
        let mut wrong = Vec::new();
        for (other, p) in self.not_taken(agent)? {
            let why = format!(
                "{} {} was not taken, and its work is in {}",
                p.name(),
                agent_line::words(&other),
                p.into_branch
            );
            if self.wants_review() {
                wrong.push((why, format!(
                    "take out what is not meant to stay, commit, and have the shift as it is then reviewed: {}",
                    self.review_again()
                )));
            } else {
                println!("warn {why}");
                self.waive_part(&p)?;
            }
        }
        if Self::refused(&wrong) {
            Ok(())
        } else {
            Err(1)
        }
    }

    /// Keep with the worktree of `p` that its commit goes on without a review, when that was said.
    fn waive_part(&self, p: &Part) -> Result<(), u8> {
        if self.o.unreviewed.is_empty() {
            return Ok(());
        }
        records::set(&p.record, integration::UNREVIEWED, &p.now.commit).map_err(|e| {
            super::refuse(
                &format!("{} its record was not written: {e}", p.name()),
                Some(&super::write_again(&self.site)),
            )
        })
    }

    /// Merge one repository's work; what stands in the way stays in the shift's worktree.
    fn merge(&self, p: &Part) -> Result<(), (String, String)> {
        let (name, into) = (p.name(), p.into.display());
        let conflicts = || {
            git::read(&p.into, &["diff", "--name-only", "--diff-filter=U"], 16_384)
                .map_or_default(|(text, _)| text.lines().collect::<Vec<_>>().join(", "))
        };
        let settle = format!("settle it in {into} and commit, then run this again");
        if let Ok(Some(command)) = git::unfinished(&p.into) {
            return Err((
                format!(
                    "{name} a {command} is still open in {into}: {}",
                    conflicts()
                ),
                settle,
            ));
        }
        let note = |field: &str, value: &str| {
            records::set(&p.record, field, value).map_err(|e| {
                (
                    format!("{name} its record was not written: {e}"),
                    super::write_again(&self.site),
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
            return Err((
                format!(
                    "{name} git could not merge {} in {into}: {}",
                    p.branch,
                    in_the_way(&said)
                ),
                "settle what Git named, then run this again".to_owned(),
            ));
        }
        Err((
            format!("{name} conflicts with the shift in {files}"),
            settle,
        ))
    }

    /// Refuses each of `wrong`. Answers whether there was nothing.
    fn refused(wrong: &[(String, String)]) -> bool {
        for (why, repair) in wrong {
            super::refuse(why, Some(repair));
        }
        wrong.is_empty()
    }

    /// Say in the shift log why the work of `who` goes on without its review.
    fn waive(&self, who: &str) {
        if self.o.unreviewed.is_empty() {
            return;
        }
        shift_log::note(
            &self.site,
            &format!("merging {who} without its review: {}", self.o.unreviewed),
        );
    }

    /// Say what of the part is merged already, and what of its Builder's work stays out.
    fn say_standing(p: &Part) {
        if !p.waits() && p.holds_work() {
            ok(&format!(
                "{} already merged into {}",
                p.name(),
                p.into_branch
            ));
        } else if !p.waits() {
            ok(&format!("{} nothing to merge", p.name()));
        }
        if let (Some(why), false) = (&p.unreachable, p.waits()) {
            println!(
                "warn {} the worktree of its Builder cannot be reached: {why}",
                p.name()
            );
        }
        Self::say_private(p);
        for side in p.sides.iter().filter(|s| s.taken_back) {
            println!(
                "warn {} its Builder took commit {} back; only {} still names it",
                p.name(),
                side.short(),
                p.path.display()
            );
        }
    }

    /// Merge what waits. Answers whether everything asked for is in, and `None` when nothing was
    /// touched because something stands in the way.
    fn merge_all(&self, agent: &str, parts: &[Part]) -> Option<bool> {
        let chosen: Vec<&Part> = parts.iter().filter(|p| self.chosen(p)).collect();
        let mut waiting = Vec::new();
        let mut paths: Vec<&Path> = Vec::new();
        for p in &chosen {
            // Its resources go with the merge, so nobody may still need them either.
            paths.push(&p.path);
            if p.waits() {
                waiting.push(*p);
                paths.push(&p.into);
            }
        }
        if !Self::refused(&self.at_work(agent, &paths)) {
            return None;
        }
        for p in &waiting {
            Self::say_occupied(p);
        }
        for p in &chosen {
            Self::say_standing(p);
        }
        if !Self::refused(&self.unready(agent, &chosen)) {
            return None;
        }
        let merged = |p: &&&Part| !p.waits() && p.holds_work() && !Self::waived(p);
        let mut named = !waiting.is_empty();
        for p in chosen.iter().filter(merged) {
            self.waive_part(p).ok()?;
            named = true;
        }
        if named {
            self.waive(&format!("the work of {}", agent_line::words(agent)));
        }
        let mut good = true;
        for p in &waiting {
            match self.merge(p) {
                Ok(()) => ok(&format!(
                    "{} merged {} into {}, {} commit(s)",
                    p.name(),
                    p.branch,
                    p.into_branch,
                    p.built.len()
                )),
                Err((why, repair)) => {
                    good = false;
                    super::refuse(&why, Some(&repair));
                }
            }
        }
        if !good {
            self.steps().tell_once(Step::MergeFailed, Said::default());
        }
        Some(good)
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

    /// What is still to be read of what the Coordinator built in the checkout `c`, with how to
    /// settle it.
    fn own_reading(&self, c: &Checkout) -> Result<Option<(String, String)>, u8> {
        let (mut reviewed, since) =
            integration::own_reviewed(&self.site, (&self.shift, &self.o.item), c)
                .map_err(|why| unread(&why))?;
        let name = if c.repository.is_empty() {
            "the work"
        } else {
            &c.repository
        };
        let now = git::head(&c.worktree.path).unwrap_or_default();
        let now: String = now.chars().take(7).collect();
        if !self.o.commits_of.is_empty() && !since.changed.is_empty() && since.edits.is_empty() {
            if let Reviewed::Changed(reader, _) = reviewed {
                shift_log::note(
                    &self.site,
                    &format!(
                        "item {} stands as {} read it; what changed its files since belongs to item {}: {}",
                        self.o.item,
                        agent_line::words(&reader),
                        self.o.commits_of,
                        since.changed.join("; ")
                    ),
                );
                reviewed = Reviewed::As(reader);
            }
        }
        if matches!(reviewed, Reviewed::As(_)) && !since.beside.is_empty() {
            println!(
                "warn {name} has commits since its review, in files it did not read: {}; have them reviewed too if they belong to item {}",
                since.beside.join("; "),
                self.o.item
            );
        }
        Ok(self.unreviewed(name, reviewed, &now, &since))
    }

    /// Whether what the Coordinator built itself may count as integrated: in the shift already, it
    /// passes the same review as a Builder's work does.
    fn own_work(&self) -> Result<(), u8> {
        let scope = repositories::scope_of(&self.site, &self.o.item).map_err(|why| unread(&why))?;
        let places: Vec<Checkout> = checkouts::worked(&self.site)
            .map_err(|why| unread(&why))?
            .into_iter()
            .filter(|c| c.repository.is_empty() || scope.iter().any(|r| r.name == c.repository))
            .filter(|c| {
                self.o.repositories.is_empty() || self.o.repositories.contains(&c.repository)
            })
            .collect();
        let asked = integration::needs_review(&self.site, &self.o.item);
        let mut wrong = Vec::new();
        if asked {
            wrong.extend(self.reading_now(&places));
        }
        if self.wants_review() && wrong.is_empty() {
            for c in &places {
                wrong.extend(self.own_reading(c)?);
            }
        }
        let open = self.findings(&self.shift);
        if asked {
            wrong.extend(open);
        } else {
            for (why, _) in open {
                println!("warn {why}");
            }
        }
        if !Self::refused(&wrong) {
            return Err(1);
        }
        self.waive("the Coordinator's own work");
        ok(&format!(
            "item {} has no Builder's work to merge; what the Coordinator built is in the shift already",
            self.o.item
        ));
        if asked {
            self.integrated(
                places
                    .iter()
                    .map(|c| (c.repository.as_str(), c.worktree.path.as_path())),
            );
        }
        Ok(())
    }

    /// The Reviewers of this item that read `places` now.
    fn reading_now(&self, places: &[Checkout]) -> Vec<(String, String)> {
        let paths: Vec<&Path> = places.iter().map(|c| c.worktree.path.as_path()).collect();
        let mine: Vec<String> = reading::reviews(&self.site, &self.shift, &self.o.item)
            .into_iter()
            .map(|n| agent_name(&self.shift, AgentRole::Review(n), &self.o.item))
            .collect();
        reading::readers(&self.site, &self.shift, &paths)
            .into_iter()
            .filter(|who| mine.contains(who))
            .map(|who| {
                (
                    format!("work {} is still reading it", agent_line::words(&who)),
                    super::once_it_ended(&self.shift, "run this again"),
                )
            })
            .collect()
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

/// What Git `said` stops a merge: its sentence about the files in the way with each of them, which it
/// lists behind a tab, or its last line when it names none.
fn in_the_way(said: &str) -> String {
    let lines: Vec<&str> = said.trim_end().lines().collect();
    let files: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.strip_prefix('\t'))
        .collect();
    let sentence = lines
        .iter()
        .position(|line| line.starts_with('\t'))
        .and_then(|first| lines.get(first.checked_sub(1)?));
    sentence.map_or_else(
        || (*lines.last().unwrap_or(&"git failed")).to_owned(),
        |sentence| format!("{sentence} {}", files.join(", ")),
    )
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
    let busy = |agent: &String| nightshift_infra::agents::busy(&work.site, agent);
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

#[cfg(test)]
mod tests {
    use super::in_the_way;

    #[test]
    fn a_merge_that_edits_stand_in_the_way_of_names_the_files() {
        let said = "Updating 1a2b3c4..5d6e7f8\nerror: Your local changes to the following files would be overwritten by merge:\n\tsrc/a.rs\n\tsrc/b.rs\nPlease commit your changes or stash them before you merge.\nAborting\nMerge with strategy ort failed.\n";
        assert_eq!(
            in_the_way(said),
            "error: Your local changes to the following files would be overwritten by merge: src/a.rs, src/b.rs"
        );
        assert_eq!(
            in_the_way("fatal: refusing to merge\n"),
            "fatal: refusing to merge"
        );
    }
}
