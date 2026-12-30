//! What a shift needs to go on in another clone of its project. Git shares the shift's record, so
//! that is where its branch is named and where everyone who goes on with it is written down, with
//! their computer and the time. The code itself comes from the branch that was pushed.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nightshift_domain::gate;
use nightshift_domain::person::Actor;
use nightshift_domain::punch::count_boxes;

use crate::checkout::bases;
use crate::checkout::branches::Branches;
use crate::checkout::checkouts;
use crate::checkout::git;
use crate::filing::archive;
use crate::planning::plan_record::{self, GOES_ON, STARTED, UNKNOWN};
use crate::planning::starting;
use crate::project::person;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::receipt::receipt_ledger;
use crate::shift::punch_file;
use crate::shift::shift_branch;
use crate::system::process;

/// What opens the record's line that names the shift's branch.
const BRANCH: &str = "- branch ";
/// How long bringing a branch from its remote may take before the start goes on with what is there.
const FETCH: Duration = Duration::from_secs(60);
/// More than Git prints for the commands below.
const SAID: usize = 64 * 1024;

/// The record of the site's shift, when Git shares it; an agent of a shift has none of its own.
fn record(site: &Site) -> Option<PathBuf> {
    if site.parent_shift().is_some() || site.selected_shift().is_none() {
        return None;
    }
    site.path("shift-plan-record")
        .filter(|file| archive::shares(site, file))
}

/// Who acts here, as a shared record names them.
fn here(site: &Site) -> Actor {
    person::acting(site, "").unwrap_or_else(|_| Actor::new(UNKNOWN, ""))
}

/// Who works the site's shift from this computer, where its records are shared; `None` elsewhere.
#[must_use]
pub fn worker(site: &Site) -> Option<Actor> {
    let shares = site
        .path("shift-plan-record")
        .is_some_and(|file| archive::shares(site, &file));
    shares.then(|| here(site))
}

/// The labels of the items that were done when the shift last came from another computer: their time,
/// their figures and their evidence are that computer's.
#[must_use]
pub fn done_before(site: &Site) -> BTreeSet<String> {
    site.path("done-before")
        .and_then(|file| fs::read_to_string(file).ok())
        .map_or_default(|text| text.lines().map(str::to_owned).collect())
}

/// Counts the items `open`, which were opened again, as work done here from now on.
///
/// # Errors
/// The list could not be written.
pub fn reopened(site: &Site, open: &[String]) -> std::io::Result<()> {
    let mut done = done_before(site);
    let before = done.len();
    done.retain(|label| !open.contains(label));
    if done.len() == before {
        return Ok(());
    }
    keep_done(site, &done)
}

fn keep_done(site: &Site, done: &BTreeSet<String>) -> std::io::Result<()> {
    let file = site
        .path("done-before")
        .ok_or_else(|| std::io::Error::other("this layout keeps no list of them"))?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = done.iter().fold(String::new(), |out, l| out + l + "\n");
    crate::system::write::replace(&file, &text)
}

/// Takes what others did as the shared records tell it: the items done are theirs, and each receipt
/// says who worked its item, whatever this computer counted before.
fn take_over(site: &Site, list: &str) -> std::io::Result<()> {
    let items = nightshift_domain::punch::items(list);
    for item in &items {
        receipt_ledger::follow_receipt(&crate::receipt::receipts::path(site, &item.label, None))?;
    }
    keep_done(site, &gate::ticked_labels(list).into_iter().collect())
}

/// Who started the shift or went on with it last.
fn last(record: &Path) -> Option<Actor> {
    plan_record::lines(record)
        .into_iter()
        .rev()
        .find(|line| [STARTED, GOES_ON].contains(&line.action.as_str()))
        .map(|line| line.who)
}

/// The branch the record names last.
fn branch_in(record: &Path) -> Option<String> {
    if !is_plain_file(record) {
        return None;
    }
    let text = fs::read_to_string(record).ok()?;
    text.lines()
        .filter_map(|line| line.strip_prefix(BRANCH))
        .map(|name| name.trim().to_owned())
        .rfind(|name| nightshift_domain::branch_name::problem(name).is_none())
}

/// Whether somebody else, or the same person on another computer, worked the shift last.
#[must_use]
pub fn comes_from_others(site: &Site) -> bool {
    record(site)
        .and_then(|file| last(&file))
        .is_some_and(|who| who != here(site))
}

/// Keeps here the branch the shift works on, as its record names it, when this clone has none yet.
///
/// # Errors
/// The name cannot be kept with the shift.
pub fn take_branch(site: &Site) -> Result<(), String> {
    let is_known = site.path("shift-branch").is_some_and(|f| f.holds_file())
        || !checkouts::recorded(site)?.is_empty();
    match record(site).and_then(|file| branch_in(&file)) {
        Some(name) if !is_known => shift_branch::take(site, &name),
        _ => Ok(()),
    }
}

/// The branch the shift works on here.
fn branch_here(site: &Site) -> Option<String> {
    let own = checkouts::recorded(site).ok()?;
    own.first()
        .map(|c| c.worktree.branch.clone())
        .or_else(|| crate::record::records::first_line(&site.path("shift-branch")?))
        .filter(|name| !name.is_empty())
}

/// What came of bringing a branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Brought {
    /// It is here now, or has the commits that were pushed.
    Done(String),
    /// Something of it is not here; the work goes on all the same.
    Lacking(String),
}

/// Brings the shift's branch to each repository of `tops` as it was pushed, when somebody else
/// worked it last: made here when it is not, moved on when it is only behind.
#[must_use]
pub fn bring(site: &Site, tops: &[PathBuf]) -> Vec<Brought> {
    let Some(branch) = branch_here(site).filter(|_| comes_from_others(site)) else {
        return Vec::new();
    };
    tops.iter().filter_map(|top| one(top, &branch)).collect()
}

/// Fetches `branch` from `remote`; why not, when Git could not.
fn fetch(top: &Path, remote: &str, branch: &str) -> Result<(), String> {
    let refs = format!("+refs/heads/{branch}:refs/remotes/{remote}/{branch}");
    let mut cmd =
        crate::checkout::git::command(top, &["fetch", "--quiet", "--no-tags", remote, &refs]);
    // Nobody may be there to answer.
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    let done = process::run_bounded(cmd, FETCH, SAID).map_err(|e| e.to_string())?;
    if done.timed_out {
        return Err(format!("no answer in {} seconds", FETCH.as_secs()));
    }
    if done.code == Some(0) {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    Err(said.lines().next().unwrap_or("git failed").to_owned())
}

/// What a shift that works in the checkout `top` itself does not find there, when somebody else
/// worked it last: the person's checkout stays as it is, so they are told.
#[must_use]
pub fn lacking_in(site: &Site, top: &Path) -> Option<String> {
    let branch = record(site).and_then(|file| branch_in(&file))?;
    if !comes_from_others(site) {
        return None;
    }
    let at = top.display();
    let now = git::branch(top)?;
    if now != branch {
        return Some(format!(
            "this shift was worked on the branch {branch}, and {at} is on {now}; put it on {branch} to go on from what was committed there"
        ));
    }
    let remote = bases::remote(top).ok()?;
    if let Err(why) = fetch(top, &remote, &branch) {
        return Some(format!(
            "{branch} in {at} could not be compared with its remote: {why}"
        ));
    }
    let pushed = format!("refs/remotes/{remote}/{branch}");
    (git::contains(top, &branch, &pushed) == Ok(false)).then(|| {
        format!("{branch} in {at} is behind what was pushed; run git pull there to go on from it")
    })
}

fn one(top: &Path, branch: &str) -> Option<Brought> {
    let at = top.display();
    let remote = bases::remote(top);
    let fetched = remote
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|remote| fetch(top, remote, branch));
    let commit = |name: String| git::said(top, &["rev-parse", "--verify", "--quiet", &name]);
    let pushed = remote
        .as_ref()
        .ok()
        .and_then(|remote| commit(format!("refs/remotes/{remote}/{branch}^{{commit}}")));
    let all = Branches::of(top);
    let Some(own) = all.find(branch) else {
        let Some(pushed) = pushed else {
            let why = fetched.err().unwrap_or_default();
            return Some(Brought::Lacking(format!(
                "the branch {branch} this shift was worked on is not in {at} and could not be brought from its remote ({why}); what was committed on it is not here, so push it from the computer that has it, or the shift goes on without it"
            )));
        };
        let made = git::exchange(top, &["branch", "--", branch, &pushed], b"", |c| c == 0);
        return Some(match made {
            Ok(_) => Brought::Done(format!("brought {branch} as it was pushed into {at}")),
            Err(why) => Brought::Lacking(format!("{branch} could not be made in {at}: {why}")),
        });
    };
    let Some(pushed) = pushed else {
        // A repository without a remote has only this one, and others may work the shift there too.
        return remote.is_ok().then(|| {
            Brought::Lacking(format!(
                "{branch} in {at} could not be compared with its remote: {}",
                fetched.err().unwrap_or_default()
            ))
        });
    };
    if git::contains(top, own, &pushed) == Ok(true) {
        return None;
    }
    if git::contains(top, &pushed, own) != Ok(true) {
        return Some(Brought::Lacking(format!(
            "{branch} in {at} and its remote each have commits the other lacks; the shift goes on from the one in {at}, so merge the other into it"
        )));
    }
    let moved = match all.held(own, Path::new("")).0 {
        Some(wt) => git::exchange(&wt, &["merge", "--ff-only", "--quiet", &pushed], b"", |c| {
            c == 0
        }),
        None => git::exchange(
            top,
            &["update-ref", &format!("refs/heads/{own}"), &pushed, own],
            b"",
            |c| c == 0,
        ),
    };
    Some(match moved {
        Ok(_) => Brought::Done(format!("brought {branch} in {at} to what was pushed")),
        Err(why) => Brought::Lacking(format!(
            "{branch} in {at} is behind what was pushed and could not be moved on: {why}"
        )),
    })
}

/// Writes down, in the record Git shares, who works the shift from this computer when that is
/// somebody new, and its branch when that changed. Answers what is new, for the start to say.
///
/// # Errors
/// The record could not be written.
pub fn keep(site: &Site) -> std::io::Result<Option<String>> {
    let Some(file) = record(site) else {
        return Ok(None);
    };
    keep_branch(site)?;
    let was = last(&file);
    let who = here(site);
    // The Start that makes a shift writes that line itself, once all of it went well.
    let is_told = was.as_ref() == Some(&who)
        || (was.is_none() && crate::system::env::var_os(starting::HELD_BY).is_some());
    if is_told {
        return Ok(None);
    }
    let name = site.selected_shift().unwrap_or_default();
    let list = punch_file::text(site);
    let action = if was.is_none() && count_boxes(&list, 'x') == 0 {
        STARTED
    } else {
        GOES_ON
    };
    if action == GOES_ON {
        take_over(site, &list)?;
    }
    let extras = [plan_record::shift_field(&name)];
    plan_record::append(&file, &list, action, &who, &extras)?;
    Ok(Some(match was {
        Some(before) => format!("{who} goes on with this shift after {before}"),
        None => format!("{action} by {who}"),
    }))
}

/// Writes the shift's branch in the record Git shares, unless its last line of one names it.
///
/// # Errors
/// The record could not be written.
pub fn keep_branch(site: &Site) -> std::io::Result<()> {
    let Some(file) = record(site) else {
        return Ok(());
    };
    // A shift without a worktree works on the branch its checkout is on.
    let now = branch_here(site)
        .or_else(|| git::branch(&crate::checkout::work_target::owner_work_target(site).ok()?));
    let Some(branch) = now.filter(|b| branch_in(&file).as_ref() != Some(b)) else {
        return Ok(());
    };
    plan_record::add_line(&file, &punch_file::text(site), &format!("{BRANCH}{branch}"))
}
