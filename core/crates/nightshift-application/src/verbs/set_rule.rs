//! `ns set-rule`: set one rule of the rules file, for one shift or for the project.
//!
//! While a shift it reaches is armed, the change needs the owner's request: what counts as one,
//! and what it cannot prove, is [`nightshift_infra::owner_request`]'s. With no shift armed the
//! command writes the rule as an edit of the file would. Exit 0 set, 1 usage or refused.

use std::path::PathBuf;

use nightshift_domain::owner_request as domain;
use nightshift_infra::owner_request;
use nightshift_infra::rule_change::{self, shown, Scope};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/set-rule.txt");
/// What the log says of a change made while nothing it reaches was armed.
const NOT_ARMED: &str = "no shift was armed";

fn fail(message: &str) -> u8 {
    eprintln!("{}: {message}", domain::SET_RULE);
    1
}

#[derive(Debug, Default)]
struct Args {
    project: Option<PathBuf>,
    run: String,
    rule: Option<String>,
    value: Option<String>,
    unset: bool,
    scope: Option<Scope>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--unset" => a.unset = true,
            flag @ ("--project" | "--shift" | "--scope") => {
                let value = rest.next().ok_or_else(|| format!("{flag} needs a value"))?;
                match flag {
                    "--project" => a.project = Some(value.into()),
                    "--shift" => value.clone_into(&mut a.run),
                    _ => {
                        a.scope = Some(match value.as_str() {
                            "shift" => Scope::Shift,
                            "project" => Scope::Project,
                            _ => return Err("--scope is shift or project".to_owned()),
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
    Ok(a)
}

fn work(args: &[String]) -> Result<String, String> {
    let a = parse(args)?;
    let rule = a
        .rule
        .ok_or("name the rule, such as elevation.daemons.policy")?;
    if a.value.is_some() == a.unset {
        return Err(format!(
            "give {rule} a value, or --unset to take its value out"
        ));
    }
    let scope = a.scope.ok_or(
        "say where it holds: --scope shift for this shift only, --scope project for every shift",
    )?;
    let project = a.project.unwrap_or_else(super::host_project);
    let workspace =
        workspace_root(&project).map_err(|_| format!("no workspace at {}", project.display()))?;
    let named = Some(a.run).filter(|n| !n.is_empty());
    let site = match scope {
        Scope::Shift => Site::choose(&workspace, named)?,
        Scope::Project => Site::open(&workspace, named).map_err(|e| e.to_string())?,
    };
    let site = rule_change::of_shift(&site);
    let armed = match scope {
        Scope::Shift => site.is_live(),
        Scope::Project => !rule_change::live_shifts(&site).is_empty(),
    };
    let said = if armed {
        owner_request::proven(&site, &domain::call(domain::SET_RULE, args))?.said
    } else {
        NOT_ARMED.to_owned()
    };
    let done = rule_change::change(&site, &rule, a.value.as_deref(), scope, &said)?;
    let place = match scope {
        Scope::Shift => format!("shift {}", site.selected_shift().unwrap_or_default()),
        Scope::Project => "project".to_owned(),
    };
    let was = if done.same {
        "it was set so already; nothing was changed".to_owned()
    } else {
        format!("was {}", shown(done.old.as_ref()))
    };
    let mut lines = vec![
        format!("{} {} ({place})", done.rule, shown(done.new.as_ref())),
        was,
    ];
    lines.extend(done.notes.iter().map(|note| format!("note {note}")));
    Ok(lines.join("\n") + "\n")
}

/// `ns set-rule RULE VALUE|--unset --scope shift|project [--shift NAME] [--project DIR]`.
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
