//! `ns name-branch`: the Coordinator gives the shift's branch its name, before the first commit.
//! And what keeps a name from being a shift's branch, asked before anything starts.

use crate::system::process::{Run as _, Stdio};
use std::path::{Path, PathBuf};

use crate::checkout::branches::Branches;
use crate::checkout::checkouts;
use crate::checkout::checkouts::Checkout;
use crate::checkout::work_target;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::shift::shift_branch;
use crate::shift::shift_branch::NamedBy;
use crate::shift::shift_log;
use nightshift_domain::branch_name::{problem, Problem};

const USAGE: &str = include_str!("../../usage/name-branch.txt");

/// What is wrong with `name` as a branch name, whatever repository it is for. Git has the last word.
///
/// # Errors
/// Git could not be asked.
pub(crate) fn name_problem(name: &str) -> Result<Option<Problem>, String> {
    if let Some(wrong) = problem(name) {
        return Ok(Some(wrong));
    }
    crate::checkout::git::command(Path::new("."), &["check-ref-format", "--branch", name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|said| (!said.success()).then_some(Problem::Refused))
        .map_err(|e| format!("Git could not be run to check the branch name: {e}"))
}

/// What keeps a shift of the project `project` from starting on the branch `name`.
///
/// # Errors
/// Git could not be asked.
pub(crate) fn start_problem(project: &Path, name: &str) -> Result<Option<Problem>, String> {
    if let Some(wrong) = name_problem(name)? {
        return Ok(Some(wrong));
    }
    // Which of a workspace's repositories a shift works in is its plan's to say, so Start looks there.
    let top = Site::open(project, None)
        .ok()
        .filter(|site| {
            work_target::work_mode(site) == Some(crate::project::work_mode::WorkMode::Repository)
        })
        .and_then(|site| work_target::owner_work_target(&site).ok());
    Ok(top.and_then(|top| Branches::of(&top).unusable(name)))
}

/// Why the branch of the worktrees `own` cannot be called `name`: a repository of theirs has that
/// branch, or one that cannot stand beside it.
pub(crate) fn taken(own: &[Checkout], name: &str) -> Option<String> {
    own.iter().find_map(|c| {
        let top = &c.worktree.checkout;
        let all = Branches::of(top);
        match all.find(name) {
            Some(there) => Some(format!("{there} is already a branch of {}", top.display())),
            None => all.unusable(name).map(|wrong| wrong.of_name(name)),
        }
    })
}

struct Opts {
    project: PathBuf,
    shift: Option<String>,
    name: String,
}

fn usage_error(message: &str) -> u8 {
    eprintln!("name-branch: {message}");
    2
}

fn parse(args: &[String]) -> Result<Opts, u8> {
    let mut o = Opts {
        project: super::host_project(),
        shift: None,
        name: String::new(),
    };
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        if matches!(flag.as_str(), "-h" | "--help") {
            print!("{USAGE}");
            return Err(2);
        }
        if !["--project", "--shift", "--name"].contains(&flag.as_str()) {
            return Err(usage_error(&format!("unknown argument: {flag}")));
        }
        let value = rest
            .next()
            .cloned()
            .ok_or_else(|| usage_error(&format!("{flag} needs a value")))?;
        match flag.as_str() {
            "--project" => o.project = value.into(),
            "--shift" => o.shift = Some(value),
            _ => o.name = value,
        }
    }
    if o.name.is_empty() {
        return Err(usage_error("--name is required"));
    }
    Ok(o)
}

fn name(o: &Opts) -> Result<(), u8> {
    let failed = |why: String| {
        eprintln!("name-branch: {why}");
        1
    };
    let site = workspace_root(&o.project)
        .map_err(|e| e.to_string())
        .and_then(|workspace| Site::choose(&workspace, o.shift.clone()))
        .map_err(failed)?;
    let own = checkouts::recorded(&site).map_err(failed)?;
    if shift_branch::is_on(&own, &o.name) {
        shift_branch::record(&site, &own, &o.name).map_err(failed)?;
        println!("ok branch {} already done", o.name);
        return Ok(());
    }
    if let Some(why) = shift_branch::settled(&site) {
        return Err(super::refuse(
            &format!("branch it keeps its name: {why}"),
            Some("go on with the branch as it is"),
        ));
    }
    let another = Some("choose another name, then run this again");
    if let Some(wrong) = name_problem(&o.name).map_err(failed)? {
        return Err(super::refuse(
            &format!("branch {}", wrong.of_name(&o.name)),
            another,
        ));
    }
    if let Some(why) = taken(&own, &o.name) {
        return Err(super::refuse(&format!("branch {why}"), another));
    }
    shift_branch::rename(&site, &o.name, NamedBy::Coordinator).map_err(|why| {
        super::refuse(
            &format!("branch {why}"),
            Some("go on with the branch as it is"),
        )
    })?;
    if let Err(e) = shift_log::append(
        &site,
        &format!("branch named {} by the Coordinator", o.name),
    ) {
        eprintln!("name-branch: the shift log was not written: {e}");
    }
    println!("ok branch {}", o.name);
    Ok(())
}

/// `ns name-branch [--project DIR] [--shift NAME] --name NAME`.
pub fn run(args: &[String]) -> u8 {
    match parse(args).and_then(|o| name(&o)) {
        Ok(()) => 0,
        Err(code) => code,
    }
}
