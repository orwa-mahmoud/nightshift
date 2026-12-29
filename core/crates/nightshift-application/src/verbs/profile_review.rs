//! `ns profile-review`: what a changed profile would do to the plans and shifts already made from
//! it, and applying it where the owner ticks. A running shift takes the change only at the owner's
//! request, as `ns set-rule` does.

use std::path::PathBuf;

use nightshift_domain::owner_request::{self as domain, Change, Proposal};

use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::rules::owner_request;
use crate::rules::profile_review::{self, Kind, Tick};

const USAGE: &str = include_str!("../../usage/profile-review.txt");
const PREFIX: &str = "profile-review";

fn fail(message: &str) -> u8 {
    eprintln!("{PREFIX}: {message}");
    1
}

#[derive(Debug, Default)]
struct Args {
    profile: String,
    project: Option<PathBuf>,
    person: bool,
    json: bool,
    apply: Vec<Tick>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--json" => a.json = true,
            "--for" => {
                let value = rest.next().ok_or("--for needs a value")?;
                match value.as_str() {
                    "me" => a.person = true,
                    "team" => a.person = false,
                    other => return Err(format!("--for is team or me, not {other}")),
                }
            }
            flag @ ("--profile" | "--project") => {
                let value = rest.next().ok_or_else(|| format!("{flag} needs a value"))?;
                match flag {
                    "--profile" => value.trim().clone_into(&mut a.profile),
                    _ => a.project = Some(value.into()),
                }
            }
            "--apply" => {
                let value = rest.next().ok_or("--apply needs plan:KEY or shift:NAME")?;
                a.apply.push(tick_of(value)?);
            }
            flag if flag.starts_with("--") => return Err(format!("unknown argument: {flag}")),
            word if a.profile.is_empty() => word.clone_into(&mut a.profile),
            extra => return Err(format!("unknown argument: {extra}")),
        }
    }
    if a.profile.is_empty() {
        return Err("name the profile with --profile KEY".to_owned());
    }
    Ok(a)
}

fn tick_of(value: &str) -> Result<Tick, String> {
    let (kind, id) = value
        .split_once(':')
        .ok_or_else(|| format!("--apply is plan:KEY or shift:NAME, not {value}"))?;
    let kind = Kind::named(kind)
        .ok_or_else(|| format!("--apply is plan:KEY or shift:NAME, not {value}"))?;
    if id.is_empty() {
        return Err(format!("--apply is plan:KEY or shift:NAME, not {value}"));
    }
    Ok(Tick {
        project: None,
        kind,
        id: id.to_owned(),
    })
}

fn stamped(mut a: Args) -> Args {
    if let Some(project) = a.project.clone() {
        for tick in &mut a.apply {
            tick.project = Some(project.clone());
        }
    }
    a
}

/// The change `args` ask for, when a running shift is ticked; `None` when nothing armed is reached.
pub(super) fn asked(
    args: &[String],
    workspace: &std::path::Path,
) -> Result<Option<Proposal>, String> {
    let a = stamped(parse(args)?);
    if a.apply.is_empty() {
        return Ok(None);
    }
    let project = a.project.clone().unwrap_or_else(|| workspace.to_path_buf());
    let running = profile_review::running_ticks(&a.profile, &a.apply, Some(&project), a.person)?;
    let Some(first) = running.first() else {
        return Ok(None);
    };
    Ok(Some(Proposal {
        change: Change::Profile {
            profile: a.profile.clone(),
            shift: first.id.clone(),
        },
        from: first
            .changes
            .first()
            .map_or_else(|| first.id.clone(), |c| c.now.clone()),
        to: a.profile,
        settled: false,
    }))
}

/// Whether `args` apply only to waiting plans.
pub(super) fn of_a_plan(args: &[String]) -> bool {
    parse(args).is_ok_and(|a| !a.apply.is_empty() && a.apply.iter().all(|t| t.kind == Kind::Plan))
}

fn work(args: &[String]) -> Result<String, String> {
    let a = stamped(parse(args)?);
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace = workspace_root(&project).map_err(|e| e.to_string())?;
    if a.apply.is_empty() {
        let review = profile_review::review(&a.profile, Some(&workspace), a.person)?;
        return Ok(if a.json {
            format!("{}\n", review.json())
        } else {
            profile_review::spoken(&review)
        });
    }
    if asked(args, &workspace)?.is_some() {
        for target in
            profile_review::running_ticks(&a.profile, &a.apply, Some(&workspace), a.person)?
        {
            let asked = Proposal {
                change: Change::Profile {
                    profile: a.profile.clone(),
                    shift: target.id.clone(),
                },
                from: target.id.clone(),
                to: a.profile.clone(),
                settled: false,
            };
            let site =
                Site::open(&target.project, Some(target.id.clone())).map_err(|e| e.to_string())?;
            owner_request::proven(&site, &asked, &domain::call(domain::PROFILE_REVIEW, args))?;
        }
    }
    let review = profile_review::apply(&a.profile, &a.apply, Some(&workspace), a.person)?;
    Ok(if a.json {
        format!("{}\n", review.json())
    } else {
        profile_review::spoken(&review)
    })
}

/// `ns profile-review --profile KEY [--project DIR] [--for me] [--json] [--apply plan:KEY|shift:NAME]...`
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", super::help(USAGE));
        return 1;
    }
    match work(args) {
        Ok(out) => super::printed(&out),
        Err(message) => fail(&message),
    }
}
