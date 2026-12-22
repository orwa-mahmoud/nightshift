//! `ns set-rule`: set one rule of the rules file, for one shift, for one waiting plan or for the
//! project.
//!
//! While a shift it reaches is armed, the change needs the owner's request: what counts as one,
//! and what it cannot prove, is [`nightshift_infra::owner_request`]'s. With no shift armed the
//! command writes the rule as an edit of the file would. A plan that waits reaches no shift. Exit 0
//! set, 1 usage or refused.

use std::path::{Path, PathBuf};

use nightshift_domain::owner_request::{self as domain, Change, Proposal};
use nightshift_infra::owner_request;
use nightshift_infra::rule_change::{self, shown, Changed, Scope};
use nightshift_infra::settings_view::{self, Place};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/set-rule.txt");
/// What the log says of a change made while nothing it reaches was armed.
const NOT_ARMED: &str = "no shift was armed";
const ALREADY: &str = "it was set so already; nothing was changed";

fn fail(message: &str) -> u8 {
    eprintln!("{}: {message}", domain::SET_RULE);
    1
}

/// Where a change holds, as `--scope` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// For a shift or the project.
    Now(Scope),
    /// For the shift a waiting plan starts.
    Plan,
}

#[derive(Debug, Default)]
struct Args {
    project: Option<PathBuf>,
    shift: String,
    plan: String,
    rule: Option<String>,
    value: Option<String>,
    unset: bool,
    scope: Option<Holds>,
}

impl Args {
    /// The rule named, once it has a value or is to be taken out, and not both.
    fn rule(&self) -> Result<String, String> {
        let rule = self
            .rule
            .clone()
            .ok_or("name the rule, such as elevation.daemons.policy")?;
        if self.value.is_some() == self.unset {
            return Err(format!(
                "give {rule} a value, or --unset to take its value out"
            ));
        }
        Ok(rule)
    }
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--unset" => a.unset = true,
            flag @ ("--project" | "--shift" | "--plan" | "--scope") => {
                let value = rest.next().ok_or_else(|| format!("{flag} needs a value"))?;
                match flag {
                    "--project" => a.project = Some(value.into()),
                    "--shift" => value.clone_into(&mut a.shift),
                    "--plan" => value.trim().clone_into(&mut a.plan),
                    _ => {
                        a.scope = Some(match value.as_str() {
                            "shift" => Holds::Now(Scope::Shift),
                            "project" => Holds::Now(Scope::Project),
                            "plan" => Holds::Plan,
                            _ => return Err("--scope is shift, plan or project".to_owned()),
                        });
                    }
                }
            }
            flag if flag.starts_with("--") => return Err(format!("unknown argument: {flag}")),
            word if a.rule.is_none() => a.rule = Some(word.to_owned()),
            word if a.value.is_none() => a.value = Some(word.to_owned()),
            extra => {
                return Err(format!(
                    "one rule takes one value, and {extra} is a second; quote a value that holds blanks"
                ))
            }
        }
    }
    let of_a_plan = a.scope == Some(Holds::Plan);
    if of_a_plan && a.plan.is_empty() {
        return Err("name the waiting plan it holds for with --plan NAME".to_owned());
    }
    if !of_a_plan && !a.plan.is_empty() {
        return Err("--plan names the waiting plan of --scope plan".to_owned());
    }
    if of_a_plan && !a.shift.is_empty() {
        return Err("name a plan or a shift, not both".to_owned());
    }
    Ok(a)
}

/// One rule's change, read and checked.
struct Read {
    site: Site,
    rule: String,
    value: Option<String>,
    scope: Scope,
    /// A shift the change reaches is armed, so it needs the owner's request.
    armed: bool,
    asked: Proposal,
    /// The value in force is this one already, stated elsewhere than the change would put it.
    holds: bool,
}

fn read(a: Args, workspace: &Path) -> Result<Read, String> {
    let rule = a.rule()?;
    let Some(Holds::Now(scope)) = a.scope else {
        return Err(
            "say where it holds: --scope shift for this shift only, --scope plan with --plan NAME for a plan that waits, --scope project for every shift"
                .to_owned(),
        );
    };
    let named = Some(a.shift).filter(|n| !n.is_empty());
    let site = match scope {
        Scope::Shift => Site::choose(workspace, named)?,
        Scope::Project => Site::open(workspace, named).map_err(|e| e.to_string())?,
    };
    let site = rule_change::of_shift(&site);
    let armed = match scope {
        Scope::Shift => site.is_live(),
        Scope::Project => !rule_change::live_shifts(&site).is_empty(),
    };
    let plan = rule_change::preview(&site, &rule, a.value.as_deref(), scope)?;
    let shift = matches!(scope, Scope::Shift).then(|| site.selected_shift().unwrap_or_default());
    let asked = Proposal {
        from: shown(plan.old.as_ref()),
        to: shown(plan.then.as_ref()),
        change: Change::Rule {
            rule: rule.clone(),
            value: a.value.clone(),
            shift,
        },
        settled: plan.same || plan.holds,
    };
    Ok(Read {
        site,
        rule,
        value: a.value,
        scope,
        armed,
        asked,
        holds: plan.holds && !plan.same,
    })
}

/// Whether `args` change the rules of a plan that waits, which no shift works by yet.
pub(super) fn of_a_plan(args: &[String]) -> bool {
    parse(args).is_ok_and(|a| a.scope == Some(Holds::Plan))
}

/// The change `args` ask for in `workspace`, for the owner's request to be checked against;
/// `None` when nothing it reaches is armed, and it is made directly.
pub(super) fn asked(args: &[String], workspace: &Path) -> Result<Option<Proposal>, String> {
    let a = parse(args)?;
    if a.scope == Some(Holds::Plan) {
        return Ok(None);
    }
    read(a, workspace).map(|r| r.armed.then_some(r.asked))
}

/// What a change came to, in words; `place` is where it holds.
fn told(done: &Changed, place: &str) -> String {
    let was = if done.same {
        ALREADY.to_owned()
    } else {
        format!("was {}", shown(done.old.as_ref()))
    };
    let mut lines = vec![
        format!("{} {} ({place})", done.rule, shown(done.new.as_ref())),
        was,
    ];
    lines.extend(done.notes.iter().map(|note| format!("note {note}")));
    lines.join("\n") + "\n"
}

/// Make the change `a` asks for in the rules a waiting plan keeps; what it did, in words.
fn for_a_plan(a: &Args, workspace: &Path) -> Result<String, String> {
    let rule = a.rule()?;
    let site = Site::open(workspace, None).map_err(|e| e.to_string())?;
    let place = Place::Plan(a.plan.clone());
    let done = settings_view::set(&site, &place, &rule, a.value.as_deref(), NOT_ARMED)?;
    Ok(told(&done, &format!("plan {}", a.plan)))
}

/// Make the change `args` ask for, with the owner's request when an armed shift is reached; what it
/// did, in words.
pub(super) fn work(args: &[String]) -> Result<String, String> {
    let a = parse(args)?;
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace =
        workspace_root(&project).map_err(|_| format!("no workspace at {}", project.display()))?;
    if a.scope == Some(Holds::Plan) {
        return for_a_plan(&a, &workspace);
    }
    let Read {
        site,
        rule,
        value,
        scope,
        armed,
        asked,
        holds,
    } = read(a, &workspace)?;
    let place = match scope {
        Scope::Shift => format!("shift {}", site.selected_shift().unwrap_or_default()),
        Scope::Project => "project".to_owned(),
    };
    if armed && holds {
        return Ok(format!("{rule} {} ({place})\n{ALREADY}\n", asked.to));
    }
    let request = armed
        .then(|| owner_request::proven(&site, &asked, &domain::call(domain::SET_RULE, args)))
        .transpose()?;
    let said = request.as_ref().map_or(NOT_ARMED, |r| r.said.as_str());
    let done =
        rule_change::change(&site, &rule, value.as_deref(), scope, said).inspect_err(|_| {
            if let Some(request) = &request {
                owner_request::give_back(&site, &asked, request);
            }
        })?;
    Ok(told(&done, &place))
}

/// `ns set-rule RULE VALUE|--unset --scope shift|plan|project [--shift NAME] [--plan NAME]
/// [--project DIR]`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return 1;
    }
    match work(args) {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(message) => fail(&message),
    }
}
